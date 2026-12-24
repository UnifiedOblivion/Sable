//! One line of text, many times over: the rows of a long list. A page that
//! is scrolled has hundreds of new ones every frame, and laying each out
//! takes most of that frame.
//!
//! Plain letters are put side by side from a table instead: the shape and the
//! width of each, and how far the font moves two of them together. The table
//! is filled from the font's own layout, so a line looks the same either way,
//! to the pixel. Anything else, from an accent to Arabic to a beaver, is laid
//! out by Windows and kept while it is in view.
use super::*;
use std::{ffi::c_void, mem::ManuallyDrop, ops::Range};
use windows::core::{implement, IUnknown, Ref};

/// Where a line that is too long gives way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cut {
    End,
    /// So that the ending of a file's name stays in view.
    Middle,
}
#[derive(Clone, Copy)]
pub struct Line<'a> {
    pub text: &'a str,
    pub x: f32,
    /// The middle of the line, as for every other text.
    pub y: f32,
    pub w: f32,
    pub size: f32,
    pub weight: u8,
    pub ink: u32,
    pub cut: Cut,
    /// It ends at `x + w` instead of beginning at `x`.
    pub right: bool,
}
/// Room for a longer line than any row can show.
const LONG: usize = 512;
/// How many layouts are kept: as many as a large window full of small
/// pictures has lines, with some to spare.
const KEPT: usize = 1536;
const FIRST: u8 = 0x20;
const LETTERS: usize = 0x5f;
/// A pair nobody has asked about, and one the font draws as a single shape.
const UNKNOWN: i16 = i16::MIN;
const JOINED: i16 = i16::MAX;

struct Letters {
    face: IDWriteFontFace,
    glyph: [u16; LETTERS],
    width: [f32; LETTERS],
    /// How far two letters are moved together, as the font counts, and how
    /// long one of its steps is at this size. In parts of our own the error
    /// of a whole line would show.
    pairs: Box<[i16]>,
    step: f32,
    dots: (u16, f32),
    /// From the middle of a line down to where letters stand.
    base: f32,
}
struct Kept {
    layout: IDWriteTextLayout,
    width: f32,
    used: u32,
}
#[derive(Default)]
pub(crate) struct Lines {
    letters: HashMap<(u32, u8), Letters>,
    kept: HashMap<u64, Kept>,
    /// How much of a line fits into some room, for those Windows lays out.
    fits: HashMap<u64, usize>,
    now: u32,
    glyphs: Vec<u16>,
    widths: Vec<f32>,
}

/// What one line of a layout is drawn with.
#[derive(Default)]
struct Shaped {
    y: f32,
    glyphs: Vec<u16>,
    widths: Vec<f32>,
}
/// Takes the shapes out of a layout, line by line.
#[implement(IDWriteTextRenderer)]
struct Shapes(RefCell<Vec<Shaped>>, RefCell<Option<IDWriteFontFace>>);
impl IDWritePixelSnapping_Impl for Shapes_Impl {
    fn IsPixelSnappingDisabled(&self, _: *const c_void) -> Result<BOOL> {
        Ok(true.into())
    }
    fn GetCurrentTransform(&self, _: *const c_void, out: *mut DWRITE_MATRIX) -> Result<()> {
        unsafe {
            *out = DWRITE_MATRIX {
                m11: 1.,
                m22: 1.,
                ..Default::default()
            }
        }
        Ok(())
    }
    fn GetPixelsPerDip(&self, _: *const c_void) -> Result<f32> {
        Ok(1.)
    }
}
impl IDWriteTextRenderer_Impl for Shapes_Impl {
    fn DrawGlyphRun(
        &self,
        _: *const c_void,
        _: f32,
        y: f32,
        _: DWRITE_MEASURING_MODE,
        run: *const DWRITE_GLYPH_RUN,
        _: *const DWRITE_GLYPH_RUN_DESCRIPTION,
        _: Ref<IUnknown>,
    ) -> Result<()> {
        unsafe {
            let run = &*run;
            let n = run.glyphCount as usize;
            // The end of a line is a run of its own, with nothing in it.
            if n == 0 {
                return Ok(());
            }
            let lines = &mut *self.0.borrow_mut();
            if lines.last().is_none_or(|l| l.y != y) {
                lines.push(Shaped {
                    y,
                    ..Default::default()
                })
            }
            if let Some(line) = lines.last_mut() {
                line.glyphs
                    .extend_from_slice(std::slice::from_raw_parts(run.glyphIndices, n));
                line.widths
                    .extend_from_slice(std::slice::from_raw_parts(run.glyphAdvances, n))
            }
            *self.1.borrow_mut() = (*run.fontFace).clone()
        }
        Ok(())
    }
    fn DrawUnderline(
        &self,
        _: *const c_void,
        _: f32,
        _: f32,
        _: *const DWRITE_UNDERLINE,
        _: Ref<IUnknown>,
    ) -> Result<()> {
        Ok(())
    }
    fn DrawStrikethrough(
        &self,
        _: *const c_void,
        _: f32,
        _: f32,
        _: *const DWRITE_STRIKETHROUGH,
        _: Ref<IUnknown>,
    ) -> Result<()> {
        Ok(())
    }
    fn DrawInlineObject(
        &self,
        _: *const c_void,
        _: f32,
        _: f32,
        _: Ref<IDWriteInlineObject>,
        _: BOOL,
        _: BOOL,
        _: Ref<IUnknown>,
    ) -> Result<()> {
        Ok(())
    }
}

impl Renderer {
    /// A layout of its own, neither kept nor cut.
    fn lay(&self, text: &str, w: f32, size: f32, weight: u8) -> Option<IDWriteTextLayout> {
        let format = self.format(size, weight).ok()?;
        with_utf16(text, |wide| unsafe {
            let l = self
                .write
                .CreateTextLayout(wide, &format, w, size * 1.8)
                .ok()?;
            if weight & TABULAR != 0 {
                let even = self.write.CreateTypography().ok()?;
                even.AddFontFeature(DWRITE_FONT_FEATURE {
                    nameTag: DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES,
                    parameter: 1,
                })
                .ok()?;
                let all = DWRITE_TEXT_RANGE {
                    startPosition: 0,
                    length: wide.len() as u32,
                };
                l.SetTypography(&even, all).ok()?
            }
            Some(l)
        })
    }
    /// The shapes of a few lines, one below the other.
    fn shapes(&self, text: &str, size: f32, weight: u8) -> Option<(Vec<Shaped>, IDWriteFontFace)> {
        let layout = self.lay(text, 8192., size, weight)?;
        // Lines below the height of a layout are left out.
        unsafe { layout.SetMaxHeight(1e6) }.ok()?;
        let shapes = windows::core::ComObject::new(Shapes(Default::default(), Default::default()));
        let to: IDWriteTextRenderer = shapes.to_interface();
        unsafe { layout.Draw(None, &to, 0., 0.) }.ok()?;
        let runs = shapes.0.take();
        let face = shapes.1.take()?;
        Some((runs, face))
    }
    fn letters(&self, size: f32, weight: u8) -> Option<Letters> {
        let mut text = String::with_capacity(LETTERS * 2 + 8);
        for c in 0..LETTERS as u8 {
            text.push((FIRST + c) as char);
            text.push('\n')
        }
        text.push('…');
        let (runs, face) = self.shapes(&text, size, weight)?;
        // Every letter by itself, and the dots at the end.
        (runs.len() == LETTERS + 1).then_some(())?;
        let one = |i: usize| {
            let line: &Shaped = &runs[i];
            (line.glyphs.len() == 1).then(|| (line.glyphs[0], line.widths[0]))
        };
        let (mut glyph, mut width) = ([0; LETTERS], [0.; LETTERS]);
        for i in 0..LETTERS {
            (glyph[i], width[i]) = one(i)?
        }
        let dots = one(LETTERS)?;
        let mut line = [DWRITE_LINE_METRICS::default()];
        let probe = self.lay("x", 4096., size, weight)?;
        unsafe { probe.GetLineMetrics(Some(&mut line), &mut 0) }.ok()?;
        let mut font = DWRITE_FONT_METRICS::default();
        unsafe { face.GetMetrics(&mut font) };
        Some(Letters {
            step: size / font.designUnitsPerEm.max(1) as f32,
            face,
            glyph,
            width,
            pairs: vec![UNKNOWN; LETTERS * LETTERS].into(),
            dots,
            base: line[0].baseline - line[0].height / 2.,
        })
    }
    /// Learn how the font sets the pairs of a line that are new to it.
    fn learn(&self, l: &mut Letters, text: &[u8], size: f32, weight: u8) {
        let at = |a: u8, b: u8| (a - FIRST) as usize * LETTERS + (b - FIRST) as usize;
        let mut new: Vec<(u8, u8)> = text
            .windows(2)
            .map(|p| (p[0], p[1]))
            .filter(|(a, b)| l.pairs[at(*a, *b)] == UNKNOWN)
            .collect();
        if new.is_empty() {
            return;
        }
        new.sort_unstable();
        new.dedup();
        let mut lines = String::with_capacity(new.len() * 5);
        for (a, b) in &new {
            // Between two others, so a space is measured as in a line.
            lines.extend(['n', *a as char, *b as char, 'n', '\n'])
        }
        let runs = self.shapes(&lines, size, weight);
        for (i, (a, b)) in new.iter().enumerate() {
            let run = runs.as_ref().and_then(|(runs, _)| runs.get(i));
            let set = |c: u8| l.glyph[(c - FIRST) as usize];
            l.pairs[at(*a, *b)] = match run {
                // As many shapes as letters, and each its own.
                Some(s) if s.glyphs[..] == [set(b'n'), set(*a), set(*b), set(b'n')] => {
                    let moved = s.widths[1] - l.width[(*a - FIRST) as usize];
                    (moved / l.step).round().clamp(-30_000., 30_000.) as i16
                }
                _ => JOINED,
            }
        }
    }
    /// Fill `lines` with the shapes of plain text, cut to its room. The width
    /// of what stands there now, or none where Windows has to lay it out.
    fn set(&self, lines: &mut Lines, l: &Line) -> Option<f32> {
        let text = l.text.as_bytes();
        let plain = |b: &u8| (FIRST..FIRST + LETTERS as u8).contains(b);
        if text.is_empty() || text.len() > LONG || !text.iter().all(plain) {
            return None;
        }
        let key = (l.size.to_bits(), l.weight);
        let Lines {
            letters,
            glyphs,
            widths,
            ..
        } = lines;
        let table = match letters.entry(key) {
            std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
            std::collections::hash_map::Entry::Vacant(e) => {
                e.insert(self.letters(l.size, l.weight)?)
            }
        };
        self.learn(table, text, l.size, l.weight);
        let index = |b: u8| (b - FIRST) as usize;
        glyphs.clear();
        widths.clear();
        let mut width = 0.;
        for (i, b) in text.iter().enumerate() {
            let mut w = table.width[index(*b)];
            if let Some(next) = text.get(i + 1) {
                match table.pairs[index(*b) * LETTERS + index(*next)] {
                    JOINED | UNKNOWN => return None,
                    moved => w += moved as f32 * table.step,
                }
            }
            glyphs.push(table.glyph[index(*b)]);
            widths.push(w);
            width += w
        }
        if width <= l.w + 0.01 {
            return Some(width);
        }
        let (dots, dot) = table.dots;
        let room = l.w - dot;
        let (head, tail) = cut(widths, room, tail_of(l), l.cut);
        glyphs.splice(head..tail, [dots]);
        widths.splice(head..tail, [dot]);
        Some(widths.iter().sum())
    }
    /// A layout of a line, cut to its room, and its width.
    fn laid(&self, lines: &mut Lines, l: &Line) -> Option<(IDWriteTextLayout, f32)> {
        lines.now = lines.now.wrapping_add(1);
        let key = key_of(l);
        if let Some(kept) = lines.kept.get_mut(&key) {
            kept.used = lines.now;
            return Some((kept.layout.clone(), kept.width));
        }
        let wide = |layout: &IDWriteTextLayout| {
            let mut m = DWRITE_TEXT_METRICS::default();
            unsafe { layout.GetMetrics(&mut m) }.ok()?;
            Some(m.widthIncludingTrailingWhitespace)
        };
        let mut layout = self.lay(l.text, 8192., l.size, l.weight)?;
        let mut width = wide(&layout)?;
        if width > l.w + 0.01 {
            let mut clusters = vec![DWRITE_CLUSTER_METRICS::default(); l.text.len() + 1];
            let mut n = 0;
            unsafe { layout.GetClusterMetrics(Some(&mut clusters), &mut n) }.ok()?;
            clusters.truncate(n as usize);
            let widths: Vec<f32> = clusters.iter().map(|c| c.width).collect();
            let room = l.w - l.size * 0.8;
            let ends: Vec<usize> = clusters
                .iter()
                .scan(0, |at, c| {
                    *at += c.length as usize;
                    Some(*at)
                })
                .collect();
            // The part to keep is counted in letters, and cut in clusters.
            let units: Vec<u16> = l.text.encode_utf16().collect();
            let keep = tail_of(l);
            let tail = ends
                .iter()
                .rev()
                .take_while(|e| units.len() - **e < keep)
                .count();
            let (head, tail) = cut(&widths, room, tail, l.cut);
            let to = head.checked_sub(1).map_or(0, |i| ends[i]);
            let from = tail.checked_sub(1).map_or(0, |i| ends[i]);
            let short = format!(
                "{}…{}",
                String::from_utf16_lossy(&units[..to]),
                String::from_utf16_lossy(&units[from..])
            );
            layout = self.lay(&short, 8192., l.size, l.weight)?;
            width = wide(&layout)?
        }
        if lines.kept.len() >= KEPT {
            let now = lines.now;
            let mut ages: Vec<u32> = lines
                .kept
                .values()
                .map(|k| now.wrapping_sub(k.used))
                .collect();
            let middle = ages.len() / 2;
            let old = *ages.select_nth_unstable(middle).1;
            lines.kept.retain(|_, k| now.wrapping_sub(k.used) < old)
        }
        lines.kept.insert(
            key,
            Kept {
                layout: layout.clone(),
                width,
                used: lines.now,
            },
        );
        Some((layout, width))
    }
    /// Where the edge before a letter lies in a line, for a caret. `at`
    /// counts bytes.
    pub fn edge(&self, text: &str, at: usize, size: f32, weight: u8) -> f32 {
        let Some(layout) = self.lay(text, 8192., size, weight) else {
            return 0.;
        };
        let unit = text[..at].encode_utf16().count() as u32;
        let mut x = 0.;
        unsafe {
            let _ =
                layout.HitTestTextPosition(unit, false, &mut x, &mut 0., &mut Default::default());
        }
        x
    }
    /// Where a part of a line lies: its left edge and its width. Where the
    /// line goes both ways, one part may lie in several places.
    pub fn spans(&self, text: &str, part: Range<usize>, size: f32, weight: u8) -> Vec<(f32, f32)> {
        let Some(layout) = self.lay(text, 8192., size, weight) else {
            return vec![];
        };
        let units = |text: &str| text.encode_utf16().count() as u32;
        let (from, long) = (units(&text[..part.start]), units(&text[part]));
        let mut found = [DWRITE_HIT_TEST_METRICS::default(); 16];
        let mut n = 0;
        unsafe {
            let _ = layout.HitTestTextRange(from, long, 0., 0., Some(&mut found), &mut n);
        }
        let found = &found[..(n as usize).min(found.len())];
        found.iter().map(|m| (m.left, m.width)).collect()
    }
    /// The letter edge nearest to a place in a line, in bytes.
    pub fn nearest(&self, text: &str, x: f32, size: f32, weight: u8) -> usize {
        let Some(layout) = self.lay(text, 8192., size, weight) else {
            return 0;
        };
        let mut hit = DWRITE_HIT_TEST_METRICS::default();
        let mut trailing = BOOL(0);
        unsafe {
            let _ = layout.HitTestPoint(x, size * 0.9, &mut trailing, &mut BOOL(0), &mut hit);
        }
        let unit = hit.textPosition + if trailing.as_bool() { hit.length } else { 0 };
        let mut units = 0;
        text.char_indices()
            .find(|(_, c)| {
                let here = units >= unit;
                units += c.len_utf16() as u32;
                here
            })
            .map_or(text.len(), |(i, _)| i)
    }
}
/// A line and the room it has, as one number.
fn key_of(l: &Line) -> u64 {
    let marks = [
        l.w.to_bits(),
        l.size.to_bits(),
        l.weight as u32,
        l.cut as u32,
    ];
    let bytes = marks.iter().flat_map(|m| m.to_le_bytes());
    bytes
        .chain(l.text.bytes())
        .fold(0xcbf29ce484222325u64, |h, b| {
            (h ^ b as u64).wrapping_mul(0x100000001b3)
        })
}
/// How many letters at the end of a name should stay: its ending, and a few
/// before it.
fn tail_of(l: &Line) -> usize {
    let ending = l.text.rfind('.').map_or(0, |i| l.text.len() - i);
    if ending > 12 {
        6
    } else {
        ending + 6
    }
}
/// The range to leave out of letters that are too wide together: from the end
/// of the first part to the begin of the last.
fn cut(widths: &[f32], room: f32, keep: usize, how: Cut) -> (usize, usize) {
    let mut tail = widths.len();
    let mut left = room.max(0.);
    if how == Cut::Middle {
        // The ending may have two fifths of the room.
        let mut most = room * 0.4;
        while tail > 0 && widths.len() - tail < keep && widths[tail - 1] <= most {
            tail -= 1;
            most -= widths[tail];
            left -= widths[tail]
        }
    }
    let mut head = 0;
    while head < tail && widths[head] <= left {
        left -= widths[head];
        head += 1
    }
    (head, tail.max(head))
}
impl Canvas<'_> {
    /// Draw one line of a list, and say how wide it came out.
    pub fn line_of(&self, l: Line) -> f32 {
        if l.w < l.size || l.text.is_empty() {
            return 0.;
        }
        let mut lines = self.r.lines.borrow_mut();
        let lines = &mut *lines;
        if let Some(width) = self.r.set(lines, &l) {
            let table = &lines.letters[&(l.size.to_bits(), l.weight)];
            let x = if l.right { l.x + l.w - width } else { l.x };
            let y = ((l.y + table.base) / self.px).round() * self.px;
            let run = DWRITE_GLYPH_RUN {
                // Lent to the call. It is given back below.
                fontFace: ManuallyDrop::new(Some(table.face.clone())),
                fontEmSize: l.size,
                glyphCount: lines.glyphs.len() as u32,
                glyphIndices: lines.glyphs.as_ptr(),
                glyphAdvances: lines.widths.as_ptr(),
                ..Default::default()
            };
            unsafe {
                self.rt.DrawGlyphRun(
                    pt(x, y),
                    &run,
                    self.words(l.ink),
                    DWRITE_MEASURING_MODE_NATURAL,
                )
            }
            drop(ManuallyDrop::into_inner(run.fontFace));
            return width;
        }
        let Some((layout, width)) = self.r.laid(lines, &l) else {
            return 0.;
        };
        let x = if l.right { l.x + l.w - width } else { l.x };
        // Emoji keep their colours.
        unsafe {
            self.rt.DrawTextLayout(
                pt(x, l.y - l.size * 0.9),
                &layout,
                self.words(l.ink),
                D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
            )
        }
        width
    }
}
impl Renderer {
    /// How wide a line is with all the room it wants.
    pub fn line_width(&self, text: &str, size: f32, weight: u8) -> f32 {
        let l = Line {
            text,
            x: 0.,
            y: 0.,
            w: 8192.,
            size,
            weight,
            ink: 0,
            cut: Cut::End,
            right: false,
        };
        self.width_of(&l)
    }
    /// How wide a line comes out in the room it has.
    pub fn width_of(&self, l: &Line) -> f32 {
        let mut lines = self.lines.borrow_mut();
        self.set(&mut lines, l)
            .or_else(|| self.laid(&mut lines, l).map(|(_, w)| w))
            .unwrap_or(0.)
    }
    /// How much of a line, in bytes, fits into its room. No letter is cut, and
    /// no picture that is made of several.
    pub fn fitting(&self, l: &Line) -> usize {
        let mut lines = self.lines.borrow_mut();
        let lines = &mut *lines;
        let whole = Line { w: 8192., ..*l };
        if self.set(lines, &whole).is_some() {
            return cut(&lines.widths, l.w + 0.01, 0, Cut::End).0;
        }
        let key = key_of(l);
        if let Some(fits) = lines.fits.get(&key) {
            return *fits;
        }
        let fits = self.fitting_laid(l).unwrap_or(l.text.len());
        if lines.fits.len() >= 4 * KEPT {
            lines.fits.clear()
        }
        lines.fits.insert(key, fits);
        fits
    }
    fn fitting_laid(&self, l: &Line) -> Option<usize> {
        let layout = self.lay(l.text, 8192., l.size, l.weight)?;
        let mut clusters = vec![DWRITE_CLUSTER_METRICS::default(); l.text.len() + 1];
        let mut n = 0;
        unsafe { layout.GetClusterMetrics(Some(&mut clusters), &mut n) }.ok()?;
        clusters.truncate(n as usize);
        let widths: Vec<f32> = clusters.iter().map(|c| c.width).collect();
        let (head, _) = cut(&widths, l.w + 0.01, 0, Cut::End);
        let mut units: usize = clusters[..head].iter().map(|c| c.length as usize).sum();
        let mut bytes = 0;
        for c in l.text.chars() {
            if units == 0 {
                break;
            }
            units = units.saturating_sub(c.len_utf16());
            bytes += c.len_utf8()
        }
        Some(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NAMES: [&str; 12] = [
        "A plain name.txt",
        "AVATAR Type (final) v2.0 [draft].docx",
        "WAY To LAY Your.pdf",
        "fi ff ffi fl office.rs",
        "IMG_20261223_194501~2.jpg",
        "Copy of invoice #42 - 1,024.50 & more.xlsx",
        "node_modules",
        "__init__.py",
        "T.o.P. 'quoted' \"twice\".log",
        "11:20 PM, 10/11/2026",
        "x",
        "Ty Wo Yo Ta P, F. r. v- L' \"A",
    ];
    fn line(text: &str, w: f32, size: f32, weight: u8) -> Line<'_> {
        Line {
            text,
            x: 6.3,
            y: 14.,
            w,
            size,
            weight,
            ink: WHITE,
            cut: Cut::Middle,
            right: false,
        }
    }
    #[test]
    fn a_plain_line_looks_as_windows_would_lay_it_out() {
        let (r, _) = headless(8, 8).unwrap();
        let mut by_table = 0;
        for scale in [1., 1.25, 1.5, 2.] {
            for (size, weight) in [(13., 0), (13., 1), (12., TABULAR), (11., 0)] {
                for text in NAMES {
                    let l = line(text, 400., size, weight);
                    let set = r.set(&mut r.lines.borrow_mut(), &l).is_some();
                    by_table += usize::from(set);
                    let own = r.snapshot(420., 28., scale, |c| {
                        c.line_of(l);
                    });
                    let laid = r.snapshot(420., 28., scale, |c| unsafe {
                        let layout = c.r.lay(text, 8192., size, weight).unwrap();
                        c.rt.DrawTextLayout(
                            pt(l.x, l.y - size * 0.9),
                            &layout,
                            c.words(l.ink),
                            D2D1_DRAW_TEXT_OPTIONS_NONE,
                        )
                    });
                    let (own, laid) = (own.unwrap(), laid.unwrap());
                    let most = own
                        .pixels
                        .iter()
                        .zip(&laid.pixels)
                        .map(|(a, b)| a.abs_diff(*b))
                        .max();
                    assert!(
                        most <= Some(2),
                        "{text:?} {size} {weight} at {scale}: {most:?}"
                    )
                }
            }
        }
        // Most names go by the table. Those the font joins may not.
        assert!(by_table * 10 >= NAMES.len() * 16 * 8, "only {by_table}")
    }
    #[test]
    fn a_long_name_keeps_its_ending_and_no_letter_is_cut() {
        let (r, _) = headless(8, 8).unwrap();
        let long = "A report about everything that happened in the last quarter.docx";
        let family = "Reise 👩‍👩‍👧‍👦 nach Köln und zurück mit der ganzen Familie.jpg";
        for w in [90., 140., 200.] {
            for text in [long, family] {
                let l = line(text, w, 13., 0);
                r.snapshot(300., 28., 1., |c| {
                    let width = c.line_of(l);
                    assert!(width > w * 0.6 && width <= w + 1., "{text}: {width} of {w}")
                })
                .unwrap();
            }
        }
        let all: Vec<f32> = vec![7.; 40];
        let (head, tail) = cut(&all, 140., 10, Cut::Middle);
        assert_eq!((head, 40 - tail), (12, 8));
        let (head, tail) = cut(&all, 140., 10, Cut::End);
        assert_eq!((head, tail), (20, 40));
        assert_eq!(cut(&all, 0., 10, Cut::Middle), (0, 40))
    }
    #[test]
    fn what_fits_is_as_much_as_can_be_and_whole_letters() {
        let (r, _) = headless(8, 8).unwrap();
        let family = "Reise 👩‍👩‍👧‍👦 nach Köln.jpg";
        for text in [NAMES[1], family, "ملف طويل جدا.txt", "日本語の長い名前.png"]
        {
            for w in [30., 60., 90., 400.] {
                let l = line(text, w, 12., 0);
                let at = r.fitting(&l);
                assert_eq!(r.fitting(&l), at);
                assert!(r.line_width(&text[..at], 12., 0) <= w + 0.6, "{text} {w}");
                let more = text[at..].chars().next();
                assert_eq!(more.is_none(), w == 400., "{text} {w}");
                // A picture of four people stays one.
                assert!(!text[at..].starts_with('\u{200d}'));
                assert!(!text[..at].ends_with('\u{200d}'))
            }
        }
    }
    #[test]
    fn a_caret_finds_its_place_between_letters_of_any_kind() {
        let (r, _) = headless(8, 8).unwrap();
        for text in ["C:\\Users\\Köln 🦫\\x", "plain", ""] {
            for (at, _) in text.char_indices().chain([(text.len(), ' ')]) {
                let x = r.edge(text, at, 13., 0);
                assert_eq!(r.nearest(text, x + 0.2, 13., 0), at, "{text:?} at {at}")
            }
        }
    }
    #[test]
    fn a_part_of_a_line_lies_where_its_letters_are() {
        let (r, _) = headless(8, 8).unwrap();
        let wide = |spans: &[(f32, f32)]| spans.iter().map(|s| s.1).sum::<f32>();
        for text in ["plain.txt", "Köln 🦫.jpg", "ملف طويل.txt", "a שלום b.txt"] {
            let whole = r.line_width(text, 13., 0);
            let stem = text.rfind('.').unwrap();
            let (all, first) = (
                r.spans(text, 0..text.len(), 13., 0),
                r.spans(text, 0..stem, 13., 0),
            );
            assert!((wide(&all) - whole).abs() < 1., "{text} {all:?}");
            let ending = r.line_width(&text[stem..], 13., 0);
            assert!(
                (wide(&first) + ending - whole).abs() < 1.5,
                "{text} {first:?}"
            )
        }
        assert!(r.spans("abc", 1..1, 13., 0).iter().all(|s| s.1 == 0.))
    }
    /// What a page of new rows costs. Run it by name, in a release build.
    #[test]
    #[ignore]
    fn a_page_of_new_rows() {
        let (r, bounds) = headless(1400, 1400).unwrap();
        let mut cache = None;
        let mut n = 0;
        let mut page = |by_table: bool| {
            let t = std::time::Instant::now();
            r.frame(&mut cache, bounds, 1., |c| {
                for row in 0..50 {
                    for column in 0..4 {
                        n += 1;
                        let text = format!("file number {n} of many.txt");
                        let mut l = line(&text, 300., 13., 0);
                        l.x = column as f32 * 320.;
                        l.y = row as f32 * 28. + 14.;
                        if by_table {
                            c.line_of(l);
                        } else {
                            c.text(l.text, l.x, l.y, l.w, 13., 0, WHITE)
                        }
                    }
                }
            })
            .unwrap();
            t.elapsed().as_secs_f64() * 1e3
        };
        page(true);
        let best = |f: &mut dyn FnMut() -> f64| (0..20).map(|_| f()).fold(f64::MAX, f64::min);
        println!(
            "200 new cells from the table: {:.2} ms",
            best(&mut || page(true))
        );
        println!(
            "200 new cells laid out: {:.2} ms",
            best(&mut || page(false))
        )
    }
}
