//! The sheet everything else on a surface stands on. It is the dearest part
//! of a frame: some twenty lights, each shaded over the whole of it. While
//! words, icons and a caret move on it, it stays the same to the last pixel,
//! so it is kept and put back instead of drawn.
use super::*;
use std::any::Any;
use windows::{core::HRESULT, Win32::Graphics::Direct3D11::*};

/// What the sheet was drawn from, apart from the caller's own values.
#[derive(Clone, Copy, PartialEq)]
struct Light {
    place: Matrix3x2,
    opacity: f32,
    pale: bool,
    theme: Option<ContrastTheme>,
}
/// Where the picture of a surface is, for as long as the surface lives, and
/// its sheet once that is kept.
#[derive(Default)]
enum Page {
    #[default]
    None,
    Memory {
        page: *mut u8,
        len: usize,
        kept: Vec<u8>,
    },
    /// The page of a window that a card draws, or the processor in the place
    /// of one. See `chain`.
    Card {
        now: ID3D11DeviceContext,
        page: ID3D11Texture2D,
        kept: Option<ID3D11Texture2D>,
    },
}
/// A surface's sheet, once two frames in a row have had the same one. One
/// that changes with every frame, as in a morph, is never kept.
#[derive(Default)]
pub(crate) struct Ground {
    page: Page,
    of: Option<(Light, Box<dyn Any>)>,
}
impl Ground {
    pub(crate) fn under(page: *mut u8, len: usize) -> Self {
        let kept = vec![];
        Self {
            page: Page::Memory { page, len, kept },
            of: None,
        }
    }
    pub(crate) fn on_card(now: ID3D11DeviceContext, page: ID3D11Texture2D) -> Self {
        let kept = None;
        Self {
            page: Page::Card { now, page, kept },
            of: None,
        }
    }
    pub(crate) fn drop_picture(&mut self) {
        self.of = None;
        self.let_go()
    }
    fn let_go(&mut self) {
        match &mut self.page {
            Page::None => {}
            Page::Memory { kept, .. } => *kept = vec![],
            Page::Card { kept, .. } => *kept = None,
        }
    }
    pub(crate) fn kept(&self) -> bool {
        match &self.page {
            Page::None => false,
            Page::Memory { kept, .. } => !kept.is_empty(),
            Page::Card { kept, .. } => kept.is_some(),
        }
    }
    /// The page is not emptied for the next picture, because the kept sheet
    /// takes its place anyway. Whoever draws on a card and has kept a sheet
    /// begins with one again.
    pub(crate) fn covers(&self) -> bool {
        matches!(self.page, Page::Card { .. }) && self.kept()
    }
    fn keep(&mut self) {
        match &mut self.page {
            Page::None => {}
            Page::Memory { page, len, kept } => {
                *kept = unsafe { std::slice::from_raw_parts(*page, *len) }.to_vec()
            }
            Page::Card { now, page, kept } => unsafe {
                let (mut desc, mut copy) = (D3D11_TEXTURE2D_DESC::default(), None);
                page.GetDesc(&mut desc);
                // It is only ever copied, so it needs no more than its room.
                desc.Usage = D3D11_USAGE_DEFAULT;
                desc.BindFlags = 0;
                desc.CPUAccessFlags = 0;
                desc.MiscFlags = 0;
                let made = now
                    .GetDevice()
                    .and_then(|d| d.CreateTexture2D(&desc, None, Some(&mut copy)));
                if let (Ok(()), Some(copy)) = (made, copy) {
                    now.CopyResource(&copy, &*page);
                    *kept = Some(copy)
                }
            },
        }
    }
    fn restore(&self) {
        match &self.page {
            Page::None => {}
            Page::Memory { page, len, kept } => unsafe {
                page.copy_from_nonoverlapping(kept.as_ptr(), *len)
            },
            Page::Card { now, page, kept } => {
                if let Some(kept) = kept {
                    unsafe { now.CopyResource(page, kept) }
                }
            }
        }
    }
}
impl Canvas<'_> {
    /// From here on the frame is empty, and `ground` may put its sheet back.
    pub(crate) fn begin(&self) {
        self.bare
            .set(!matches!(self.res.borrow().ground.page, Page::None))
    }
    /// Draw the sheet under all that follows. It comes first in a frame,
    /// outside every clip, and `draw` gets all it depends on in `k`: it is a
    /// plain function so that it cannot reach for more.
    pub fn ground<K: Copy + PartialEq + 'static>(&self, k: K, draw: fn(&Canvas, K)) {
        if !self.bare.take() {
            return draw(self, k);
        }
        let mut place = Matrix3x2::default();
        unsafe { self.rt.GetTransform(&mut place) };
        let light = Light {
            place,
            opacity: self.faded(),
            pale: self.is_pale(),
            theme: self.theme(),
        };
        let ground = || self.res.borrow_mut();
        let same = |of: &(Light, Box<dyn Any>)| of.0 == light && of.1.downcast_ref() == Some(&k);
        let (same, kept) = {
            let own = &ground().ground;
            (own.of.as_ref().is_some_and(same), own.kept())
        };
        if same && kept {
            return self.between(|| ground().ground.restore());
        }
        if !same {
            if ground().ground.covers() {
                unsafe { self.rt.Clear(Some(&color(0, 0.))) }
            }
            let own = &mut ground().ground;
            own.let_go();
            // One that changes with every frame takes no new memory for it.
            match &mut own.of {
                Some((was, of)) if of.is::<K>() => {
                    *was = light;
                    *of.downcast_mut().unwrap() = k
                }
                of => *of = Some((light, Box::new(k))),
            }
        }
        draw(self, k);
        if same {
            self.between(|| ground().ground.keep())
        }
    }
    /// Do something with the picture itself, with all that was drawn so far
    /// on it. A failure here fails the frame.
    fn between(&self, work: impl FnOnce()) {
        unsafe {
            match self.rt.EndDraw(None, None) {
                Ok(()) => work(),
                Err(e) => self.broken.set(e.code()),
            }
            self.rt.BeginDraw()
        }
    }
    /// What became of the frame, once it has ended.
    pub(crate) fn outcome(&self) -> Result<()> {
        let failed = self.broken.get();
        if failed != HRESULT(0) {
            // Nothing drawn on a sheet that is not there may be kept.
            self.res.borrow_mut().ground.drop_picture()
        }
        failed.ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sheet(c: &Canvas, (w, p): (f32, Palette)) {
        c.panel(20., 20., w, 80., 16., p)
    }
    /// Frames on a sheet that is kept, on one that changes and after the
    /// picture was let go, held against surfaces that never kept one.
    #[test]
    fn a_kept_sheet_is_the_sheet() {
        let (r, bounds) = headless(300, 160).unwrap();
        let mut cache = None;
        let solid = Palette::solid(0x202024, 0x101014);
        let glass = Palette {
            glass: true,
            alpha: 0.4,
            smoke: 1.,
            glass_lens: 0.6,
            ..solid
        };
        let mut frame = |w: f32, x: f32, alpha: f32, at: f32, p: Palette| {
            let draw = |c: &Canvas| {
                c.local(at, 0., 1., || {
                    c.fade(alpha, || {
                        c.ground((w, p), sheet);
                        c.fill(x, 40., 30., 30., 8., WHITE, 0.6)
                    })
                })
            };
            r.frame(&mut cache, bounds, 1.25, draw).unwrap();
            let mut fresh = None;
            r.frame(&mut fresh, bounds, 1.25, draw).unwrap();
            let own = cache.as_ref().unwrap();
            assert!(own.pixels() == fresh.unwrap().pixels(), "{w} {x} {alpha}");
            own.has_ground()
        };
        assert!(!frame(180., 30., 1., 0., glass));
        for x in 1..6 {
            assert!(frame(180., 30. + x as f32 * 7.3, 1., 0., glass));
        }
        // Whatever it is drawn from, a change is seen at once.
        assert!(!frame(181., 40., 1., 0., glass));
        assert!(frame(181., 40., 1., 0., glass));
        assert!(!frame(181., 40., 0.7, 0., glass));
        assert!(!frame(181., 40., 0.7, 3., glass));
        assert!(frame(181., 41., 0.7, 3., glass));
        assert!(!frame(181., 41., 0.7, 3., solid));
        assert!(frame(181., 42., 0.7, 3., solid));
        let own = cache.as_ref().unwrap();
        own.trim_resources();
        assert!(!own.has_ground())
    }
}
