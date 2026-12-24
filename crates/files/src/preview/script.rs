//! A text made ready to be shown: its lines broken where the room ends, and
//! where it is code, which parts of it are words of the language, texts,
//! numbers or remarks.
//!
//! It knows a few families of languages by the ending of the file, and none
//! of them well. What it takes for a remark or a text is only drawn quieter
//! or in another ink, so a mistake costs nobody anything.
use platform_win::insides::{Coding, Text};
use std::collections::HashSet;

/// What a part of a line is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ink {
    /// A word the language itself has.
    Word,
    /// A text or a number.
    Value,
    Remark,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Script {
    pub text: String,
    pub coding: Coding,
    /// There is more in the file than here.
    pub cut: bool,
    pub lines: usize,
    /// The lines are counted at the side.
    pub code: bool,
    /// From one byte to another, in their order.
    pub marks: Vec<(u32, u32, Ink)>,
}
/// One line on the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
    pub from: u32,
    pub to: u32,
    /// The number of its line in the file. Nought where a line goes on.
    pub line: u32,
    /// So many columns are left free before it: where a line goes on, it does
    /// so below its own beginning.
    pub indent: u32,
}

struct Family {
    /// What begins a remark that ends with its line.
    line: &'static [&'static str],
    block: Option<(&'static str, &'static str)>,
    quotes: &'static str,
    words: &'static str,
}
const PLAIN: Family = Family {
    line: &[],
    block: None,
    quotes: "",
    words: "",
};
const CURLY: &str = " abstract as async await auto bool boolean break byte case catch char class \
     const constexpr continue crate default defer delete do double dyn else enum export extends \
     extern false final finally float fn for foreach from func function get go goto if impl \
     implements import in inline instanceof int interface internal is let long loop match mod \
     move mut namespace new nil null nullptr operator out override package private protected pub \
     public readonly record ref return sealed self Self set short signed sizeof static struct \
     super switch template this throw throws trait true try type typedef typeof undefined union \
     unsafe unsigned use using val var virtual void volatile where while with yield ";
const HASH: &str = " and as assert async await begin break case class continue def del do done \
     elif else elseif end ensure esac except export false False fi finally for foreach from \
     function global if import in is lambda local match module next nil None nonlocal not or \
     param pass raise require rescue return self set then true True try unless until using when \
     while with yield ";
const QUERY: &str =
    " add all alter and as asc begin between by case commit constraint count create \
     cross default delete desc distinct drop else end exists foreign from full function group \
     having if in index inner insert into is join key left like limit local nil not null on or \
     order outer primary references repeat return right rollback select set table then trigger \
     union unique until update using values view when where while with ";
const BATCH: &str =
    " call cd copy defined del do echo else endlocal errorlevel exist exit for goto \
     if in mkdir move not off on pause rd ren set setlocal shift start ";

fn family(ending: &str) -> Option<(Family, bool)> {
    let curly = Family {
        line: &["//"],
        block: Some(("/*", "*/")),
        quotes: "\"'`",
        words: CURLY,
    };
    let hash = Family {
        line: &["#"],
        block: None,
        quotes: "\"'",
        words: HASH,
    };
    let of = match ending {
        "rs" | "c" | "h" | "cc" | "cpp" | "cxx" | "hpp" | "cs" | "java" | "js" | "mjs" | "cjs"
        | "jsx" | "ts" | "tsx" | "mts" | "go" | "swift" | "kt" | "kts" | "php" | "dart" | "zig"
        | "scala" | "hlsl" | "glsl" | "wgsl" | "gradle" | "proto" | "m" | "mm" => curly,
        "css" | "scss" | "less" => Family {
            line: &[],
            words: "",
            ..curly
        },
        "json" | "jsonc" | "json5" | "webmanifest" => Family {
            words: " true false null ",
            quotes: "\"",
            ..curly
        },
        "py" | "pyw" | "rb" | "sh" | "bash" | "zsh" | "fish" | "pl" | "r" | "cmake" | "mk"
        | "yml" | "yaml" | "tf" | "nix" => hash,
        "ps1" | "psm1" | "psd1" => Family {
            block: Some(("<#", "#>")),
            ..hash
        },
        "toml" | "conf" | "cfg" | "ini" | "inf" | "env" | "properties" | "editorconfig"
        | "gitignore" | "gitattributes" | "lock" => Family {
            line: &["#", ";"],
            words: " true false ",
            ..hash
        },
        "sql" | "lua" => Family {
            line: &["--"],
            words: QUERY,
            ..curly
        },
        "bat" | "cmd" => Family {
            line: &["::", "rem ", "REM ", "@rem ", "@REM "],
            block: None,
            quotes: "\"",
            words: BATCH,
        },
        "html" | "htm" | "xml" | "svg" | "xaml" | "vue" | "svelte" | "astro" | "csproj"
        | "vcxproj" | "props" | "targets" | "plist" | "resx" | "xsl" | "rss" => Family {
            line: &[],
            block: Some(("<!--", "-->")),
            quotes: "\"",
            words: "<",
        },
        "md" | "markdown" => Family {
            block: Some(("<!--", "-->")),
            quotes: "`",
            words: "#",
            ..PLAIN
        },
        "diff" | "patch" | "reg" | "tex" | "asm" | "vbs" => PLAIN,
        _ => return None,
    };
    // A text for people is not counted by its lines.
    Some((of, !matches!(ending, "md" | "markdown")))
}

impl Script {
    /// Made on a thread that may take its time.
    pub fn new(text: Text, ending: &str) -> Self {
        let family = family(ending);
        let marks = match &family {
            Some((f, _)) => marks(&text.text, f, ending),
            None => vec![],
        };
        Self {
            lines: text.text.lines().count(),
            text: text.text,
            coding: text.coding,
            cut: text.cut,
            code: family.is_some_and(|f| f.1),
            marks,
        }
    }
    /// The marks that touch a row.
    pub fn marked(&self, row: Row) -> &[(u32, u32, Ink)] {
        let from = self.marks.partition_point(|m| m.1 <= row.from);
        let to = self.marks.partition_point(|m| m.0 < row.to);
        &self.marks[from..to.max(from)]
    }
}
/// How many columns a letter takes: two for those of East Asia and for
/// pictures, and none for a mark on the letter before.
pub fn wide(c: char) -> usize {
    match c as u32 {
        0..0x300 => 1,
        0x300..0x370 | 0x483..0x48a | 0x591..0x5c0 | 0x610..0x61b | 0x64b..0x660 => 0,
        0x200b..0x2010 | 0x2028..0x202f | 0x2060..0x2070 | 0xfe00..0xfe10 | 0xfe20..0xfe30 => 0,
        0x1100..0x1160
        | 0x2e80..0xa4d0
        | 0xac00..0xd7a4
        | 0xf900..0xfb00
        | 0xfe30..0xfe70
        | 0xff01..0xff61
        | 0xffe0..0xffe7
        | 0x1f300..0x1f650
        | 0x1f680..0x1f700
        | 0x1f900..0x1fb00
        | 0x20000..0x3fffe => 2,
        _ => 1,
    }
}
/// Break the lines of a text where so many columns end: at the last space,
/// or where there is none for long in the middle of a word.
pub fn rows(text: &str, columns: usize) -> Vec<Row> {
    let columns = columns.max(8);
    let mut rows = Vec::with_capacity(text.len() / 32 + 1);
    let mut from = 0;
    for (i, line) in text.split_inclusive('\n').enumerate() {
        let (begin, end) = (from, from + line.trim_end_matches('\n').len());
        from += line.len();
        let mut row = Row {
            from: begin as u32,
            to: end as u32,
            line: i as u32 + 1,
            indent: 0,
        };
        // Almost every line fits, and is plain.
        while end - row.from as usize > columns - row.indent as usize {
            let rest = &text[row.from as usize..end];
            let Some(next) = broken(rest, columns - row.indent as usize) else {
                break;
            };
            let to = row.from + next as u32;
            rows.push(Row { to, ..row });
            if row.line > 0 {
                let free = rest.bytes().take_while(|b| *b == b' ').count();
                row.indent = free.min(columns / 3) as u32
            }
            (row.from, row.line) = (to, 0)
        }
        rows.push(row)
    }
    rows
}
/// Where a line that is too long goes on in the next row.
fn broken(line: &str, columns: usize) -> Option<usize> {
    let (mut used, mut space) = (0, None);
    for (i, c) in line.char_indices() {
        used += wide(c);
        if used > columns {
            // A word of some length is broken, and not carried over whole.
            let near = space.filter(|(_, at)| used - at <= columns / 3);
            return Some(near.map_or(i.max(1), |s| s.0));
        }
        if c == ' ' || wide(c) == 2 {
            space = Some((i + c.len_utf8(), used))
        }
    }
    None
}

fn is_word(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b >= 0x80
}
fn marks(text: &str, f: &Family, ending: &str) -> Vec<(u32, u32, Ink)> {
    let all = text.as_bytes();
    let mut out: Vec<(u32, u32, Ink)> = vec![];
    let mut add = |from: usize, to: usize, ink| out.push((from as u32, to as u32, ink));
    let line_end = |from: usize| {
        let rest = &all[from..];
        from + rest.iter().position(|b| *b == b'\n').unwrap_or(rest.len())
    };
    let known: HashSet<&str> = f.words.split_ascii_whitespace().collect();
    let (tags, heads) = (f.words == "<", f.words == "#");
    let mut i = 0;
    let mut begins = true;
    while i < all.len() {
        let (b, rest) = (all[i], &all[i..]);
        let first = begins;
        begins = b == b'\n' || first && b == b' ';
        // A sign inside of a word begins nothing, as the one in `a#b`.
        let alone = i == 0 || !is_word(all[i - 1]) || b == b'/';
        if let Some((open, close)) = f.block.filter(|b| rest.starts_with(b.0.as_bytes())) {
            let from = i + open.len();
            let end = text[from..].find(close).map(|n| from + n + close.len());
            let end = end.unwrap_or(all.len());
            add(i, end, Ink::Remark);
            i = end;
            continue;
        }
        // An address has two strokes in it that begin no remark.
        let address = b == b'/' && i > 0 && all[i - 1] == b':';
        let remark = f.line.iter().any(|m| {
            let word = m.len() > 2 || *m == "::" || *m == ";";
            rest.starts_with(m.as_bytes()) && (!word || first)
        });
        if remark && alone && !address {
            let end = line_end(i);
            add(i, end, Ink::Remark);
            i = end;
            continue;
        }
        if heads && first && b == b'#' {
            let end = line_end(i);
            add(i, end, Ink::Word);
            i = end;
            continue;
        }
        if f.quotes.as_bytes().contains(&b) && (b != b'\'' || alone) {
            if let Some(end) = quoted(text, i, ending) {
                // What a value is called by, in a file of names and values.
                let named = ending.starts_with("json")
                    && text[end..].trim_start_matches(' ').starts_with(':');
                add(i, end, if named { Ink::Word } else { Ink::Value });
                i = end;
                continue;
            }
        }
        if tags && b == b'<' {
            let from = i + 1 + usize::from(rest.get(1) == Some(&b'/'));
            let n = all[from..]
                .iter()
                .take_while(|b| is_word(**b) || b"-:.!?".contains(b));
            let end = from + n.count();
            if end > from {
                add(i, end, Ink::Word);
                i = end;
                continue;
            }
        }
        if !is_word(b) {
            i += 1;
            continue;
        }
        let end = i + rest.iter().take_while(|b| is_word(**b)).count();
        if b.is_ascii_digit() && !tags && !heads {
            // A point between figures belongs to the number.
            let mut end = end;
            while all.get(end) == Some(&b'.') && all.get(end + 1).is_some_and(u8::is_ascii_digit) {
                end += 1 + all[end + 1..].iter().take_while(|b| is_word(**b)).count()
            }
            add(i, end, Ink::Value);
            i = end;
            continue;
        }
        let word = &text[i..end];
        let known = |word: &str| known.contains(word);
        if known(word) || f.words == QUERY && known(&word.to_ascii_lowercase()) {
            add(i, end, Ink::Word)
        }
        i = end
    }
    out
}
/// Where the text that begins at a quote ends. None where it is no text: one
/// that is still open at the end of its line, or the life of a borrow.
fn quoted(text: &str, from: usize, ending: &str) -> Option<usize> {
    let all = text.as_bytes();
    let quote = all[from];
    // A text of several lines.
    let three = [quote; 3];
    if (quote != b'\'' || ending == "py") && all[from..].starts_with(&three) {
        let of = std::str::from_utf8(&three).ok()?;
        let end = text[from + 3..].find(of).map(|n| from + 3 + n + 3);
        return Some(end.unwrap_or(all.len()));
    }
    let lines = quote == b'`' && !matches!(ending, "md" | "markdown");
    let mut i = from + 1;
    while i < all.len() {
        match all[i] {
            b'\\' if quote != b'`' || lines => i += 1,
            b'\n' if !lines => return None,
            b if b == quote => {
                let letter = text[from + 1..i].chars().count();
                let one = letter == 1 || all[from + 1] == b'\\';
                return (ending != "rs" || quote != b'\'' || one).then_some(i + 1);
            }
            _ => {}
        }
        i += 1
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn script(text: &str, ending: &str) -> Script {
        let text = Text {
            text: text.into(),
            coding: Coding::Utf8,
            cut: false,
        };
        Script::new(text, ending)
    }
    /// Each mark as it reads, with a letter for its ink.
    fn read(text: &str, ending: &str) -> Vec<String> {
        let s = script(text, ending);
        let one = |m: &(u32, u32, Ink)| {
            let ink = match m.2 {
                Ink::Word => 'w',
                Ink::Value => 'v',
                Ink::Remark => 'r',
            };
            format!("{ink}:{}", &s.text[m.0 as usize..m.1 as usize])
        };
        s.marks.iter().map(one).collect()
    }
    #[test]
    #[ignore = "Prints how long a text of a megabyte takes"]
    fn time_of_a_text() {
        let code = include_str!("../mouse.rs").repeat(100);
        let path = std::env::temp_dir().join(format!("sable-text-{}.rs", std::process::id()));
        std::fs::write(&path, code).unwrap();
        for _ in 0..5 {
            let from = std::time::Instant::now();
            let text = platform_win::insides::text(&path, &|| true).unwrap();
            let read = from.elapsed();
            let script = Script::new(text, "rs");
            let marked = from.elapsed();
            let n = rows(&script.text, 100).len();
            let all = from.elapsed();
            println!("read {read:.1?}, marked {marked:.1?}, {n} rows {all:.1?}")
        }
        std::fs::remove_file(&path).unwrap()
    }
    #[test]
    fn code_is_read_well_enough_to_be_looked_at() {
        let rust =
            "fn a<'a>(x: &'a str) -> char { // to\n'x' /* two\nlines */ 1.5e3 \"q\\\"\" 'a' }";
        let want = [
            "w:fn",
            "w:char",
            "r:// to",
            "v:'x'",
            "r:/* two\nlines */",
            "v:1.5e3",
            "v:\"q\\\"\"",
            "v:'a'",
        ];
        assert_eq!(read(rust, "rs"), want);
        let json = r#"{"name": "http://x", "n": 12, "on": true}"#;
        let want = [
            "w:\"name\"",
            "v:\"http://x\"",
            "w:\"n\"",
            "v:12",
            "w:\"on\"",
            "w:true",
        ];
        assert_eq!(read(json, "json"), want);
        let python = "def f():\n    '''two\n lines'''\n    return a#b # no\n";
        let want = ["w:def", "v:'''two\n lines'''", "w:return", "r:# no"];
        assert_eq!(read(python, "py"), want);
        let page = "<!-- x --><a href=\"#1\">it's</a>";
        assert_eq!(
            read(page, "html"),
            ["r:<!-- x -->", "w:<a", "v:\"#1\"", "w:</a"]
        );
        assert_eq!(read("# One\ntwo # `x`", "md"), ["w:# One", "v:`x`"]);
        assert_eq!(
            read("SELECT a FROM b -- c", "sql"),
            ["w:SELECT", "w:FROM", "r:-- c"]
        );
        assert_eq!(read("say it's 12 o'clock", "txt"), [""; 0]);
        assert_eq!(read("see https://a.b/c // d", "js"), ["r:// d"])
    }
    #[test]
    fn a_long_line_goes_on_in_the_next_row() {
        let text = "one two three four\nabcdefghijkl\n\nend";
        let r = rows(text, 10);
        let words: Vec<&str> = r
            .iter()
            .map(|r| &text[r.from as usize..r.to as usize])
            .collect();
        assert_eq!(
            words,
            ["one two ", "three four", "abcdefghij", "kl", "", "end"]
        );
        let lines: Vec<u32> = r.iter().map(|r| r.line).collect();
        assert_eq!(lines, [1, 0, 2, 0, 3, 4]);
        // Two columns for each of these, and none is ever cut in two.
        let text = "日本語のテキスト";
        let r = rows(text, 9);
        assert_eq!(&text[r[0].from as usize..r[0].to as usize], "日本語の");
        // It goes on below its own beginning.
        let r = rows("  one two three", 10);
        assert_eq!((r.len(), r[0].indent, r[1].indent), (2, 0, 2));
        assert_eq!(rows("", 10), []);
        assert_eq!(rows("a\n", 10).len(), 1)
    }
    #[test]
    fn whatever_the_text_is_it_is_marked_and_broken() {
        let bits = [
            "\"", "'", "`", "/*", "*/", "//", "#", "\\", "<", "\n", "é", "日", "a1.", " ",
        ];
        let mut seed = 5u32;
        for n in 0..3000 {
            let mut text = String::new();
            for _ in 0..n % 60 {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                text.push_str(bits[(seed >> 20) as usize % bits.len()])
            }
            for ending in ["rs", "py", "html", "md", "json", "sql", "bat", "css"] {
                let s = script(&text, ending);
                assert!(
                    s.marks.windows(2).all(|m| m[0].1 <= m[1].0),
                    "{text:?} {ending}"
                );
                for row in rows(&s.text, 8 + n % 5) {
                    let _ = &s.text[row.from as usize..row.to as usize];
                    for m in s.marked(row) {
                        let _ = &s.text[m.0 as usize..m.1 as usize];
                        assert!(m.0 < row.to && m.1 > row.from)
                    }
                }
            }
        }
    }
}
