//! Compare command words and spoken punctuation before trying to group
//! options. The model can resolve grouping, but cannot add a symbol.
use super::{CleanupStyle, ScreenContext};

pub(crate) fn active(s: &str, style: CleanupStyle, screen: &ScreenContext) -> bool {
    (style.coding() || !screen.permits_lines()) && line(s)
}
fn line(s: &str) -> bool {
    let mut words = s.split_whitespace();
    let first = words.next().unwrap_or_default().to_ascii_lowercase();
    let next = words.next().unwrap_or_default().to_ascii_lowercase();
    let tool = [
        "git",
        "rm",
        "cp",
        "mv",
        "ls",
        "cd",
        "cat",
        "mkdir",
        "pwd",
        "echo",
        "tar",
        "ssh",
        "curl",
        "wget",
        "npm",
        "npx",
        "yarn",
        "pnpm",
        "node",
        "python",
        "python3",
        "pip",
        "cargo",
        "rustc",
        "dotnet",
        "docker",
        "deno",
        "bun",
        "cmake",
        "java",
        "powershell",
        "pwsh",
        "rg",
        "grep",
        "findstr",
        "uname",
    ]
    .contains(&first.as_str())
        || first == "go"
            && matches!(
                next.as_str(),
                "build" | "run" | "test" | "get" | "mod" | "fmt" | "version"
            )
        || first == "code"
            && (next.starts_with(['-', '.', '/']) || matches!(next.as_str(), "dash" | "dot"))
        || first == "dot" && matches!(next.as_str(), "slash" | "backslash" | "forward" | "back")
        || first.ends_with(".exe")
        || first.starts_with("./")
        || first.starts_with(".\\");
    let verb = first.split('-').next().unwrap_or_default();
    let cmdlet = [
        "get",
        "set",
        "write",
        "read",
        "test",
        "select",
        "measure",
        "new",
        "copy",
        "move",
        "remove",
        "start",
        "stop",
        "invoke",
        "out",
        "sort",
        "where",
        "show",
        "format",
        "add",
        "join",
        "resolve",
        "convertto",
        "convertfrom",
    ]
    .contains(&verb)
        && (matches!(next.as_str(), "dash" | "hyphen") || first.contains('-'));
    !s.contains(['\r', '\n']) && (tool || cmdlet)
}

fn sign(w: &str) -> Option<&'static str> {
    Some(match w {
        "dash" | "hyphen" | "minus" => "-",
        "slash" => "/",
        "backslash" => "\\",
        "dot" | "period" => ".",
        "colon" => ":",
        "equals" | "equal" => "=",
        "underscore" => "_",
        "at" => "@",
        "pipe" | "bar" => "|",
        "tilde" => "~",
        "star" | "asterisk" => "*",
        "dollar" => "$",
        "ampersand" => "&",
        "plus" => "+",
        "percent" => "%",
        "hash" | "pound" => "#",
        "semicolon" => ";",
        "comma" => ",",
        "quote" => "\"",
        _ => return None,
    })
}
fn pair(first: &str, second: &str) -> Option<&'static str> {
    Some(match (first, second) {
        ("double", "dash" | "hyphen" | "minus") => "--",
        ("forward", "slash") => "/",
        ("back", "slash") => "\\",
        ("under", "score") => "_",
        ("double", "dot") => "..",
        ("greater", "than") => ">",
        ("less", "than") => "<",
        ("and", "and") | ("double", "ampersand") => "&&",
        ("vertical", "bar") => "|",
        ("at", "sign") => "@",
        ("dollar", "sign") => "$",
        ("equal" | "equals", "sign") => "=",
        ("double", "quote") => "\"",
        ("single", "quote") => "'",
        _ => return None,
    })
}

// A spoken commit message is prose. Limit stammer repair to that
// argument. A repeated word elsewhere can be syntax, e.g. "and and".
pub(crate) fn spoken(text: String) -> String {
    if let Some(message) = text.strip_prefix("git commit dash m ") {
        if message
            .chars()
            .all(|c| c.is_alphanumeric() || " .,_'’".contains(c))
            && !message
                .split_whitespace()
                .zip(message.split_whitespace().skip(1))
                .any(|(a, b)| pair(a, b).is_some())
        {
            return format!(
                "git commit dash m {}",
                super::tidy_words(message, false, true)
            );
        }
    }
    text
}

// Keep arguments as separate words. Only punctuation ignores surrounding
// spaces. A second reading permits CamelCase cmdlets and grouped short flags.
fn row(text: &str, spoken: bool, camel: bool, grouped: bool) -> Vec<String> {
    let mut out = Vec::new();
    let mut input = text.split_whitespace().peekable();
    while let Some(word) = input.next() {
        let key = word.to_ascii_lowercase();
        if spoken {
            if let Some(mark) = input
                .peek()
                .and_then(|n| pair(&key, &n.to_ascii_lowercase()))
            {
                input.next();
                out.extend(mark.chars().map(|c| c.to_string()));
                continue;
            }
            if let Some(mark) = sign(&key) {
                out.push(mark.to_owned());
                continue;
            }
        }
        if grouped
            && !spoken
            && word.starts_with('-')
            && word.len() > 2
            && word[1..].chars().all(|c| c.is_ascii_alphabetic())
        {
            for c in key[1..].chars() {
                out.push("-".to_owned());
                out.push(c.to_string());
            }
            continue;
        }
        let mut start = 0;
        let mut lower = false;
        for (i, c) in word.char_indices() {
            let symbol = !c.is_alphanumeric();
            if symbol || camel && lower && c.is_uppercase() {
                if start < i {
                    out.push(word[start..i].to_lowercase())
                }
                start = i;
                if symbol {
                    out.push(c.to_string());
                    start += c.len_utf8();
                }
            }
            lower = c.is_lowercase();
        }
        if start < word.len() {
            out.push(word[start..].to_lowercase())
        }
    }
    out
}

pub(crate) fn check(source: &str, answer: &str) -> (String, &'static str, &'static str) {
    let answer = answer.trim();
    if matches(source, &super::spelling::plain_for_check(source, answer)) {
        (answer.into(), "used", "")
    } else {
        (
            source.into(),
            "refused",
            "Keep the exact command and options",
        )
    }
}

fn quotes_wrap_arguments(text: &str, quote: &str) -> bool {
    let mut marks = text.match_indices(quote);
    while let Some((i, _)) = marks.next() {
        let Some((j, _)) = marks.next() else {
            return false;
        };
        if !text[..i].ends_with(|c: char| c.is_whitespace() || c == '=')
            || j == i + 1
            || (j + 1 < text.len() && !text[j + 1..].starts_with(char::is_whitespace))
        {
            return false;
        }
    }
    true
}

fn matches(source: &str, answer: &str) -> bool {
    if answer.is_empty() || answer.contains(['\r', '\n', '\u{85}', '\u{2028}', '\u{2029}']) {
        return false;
    }
    for (camel, grouped) in [(false, false), (true, false), (false, true), (true, true)] {
        let old = row(source, true, camel, false);
        let mut new = row(answer, false, camel, grouped);
        for quote in ["\"", "'"] {
            if !old.iter().any(|w| w == quote) && quotes_wrap_arguments(answer, quote) {
                new.retain(|w| w != quote)
            }
        }
        if old == new {
            return true;
        }
    }
    false
}

/// Local rendering is intentionally conservative. If syntax remains
/// unresolved, return all the spoken words, including the earlier flags.
pub(crate) fn local(s: &str) -> String {
    let words = s.split_whitespace().collect::<Vec<_>>();
    let lower = words
        .iter()
        .map(|w| w.to_ascii_lowercase())
        .collect::<Vec<_>>();
    let mut out = Vec::new();
    let mut i = 0;
    while i < words.len() {
        let current = lower[i].as_str();
        let next = lower.get(i + 1).map_or("", String::as_str);
        let both = pair(current, next);
        if both == Some("--") || sign(current) == Some("-") && sign(next) == Some("-") {
            let Some(name) = words.get(i + 2) else {
                return s.into();
            };
            if !name.starts_with(char::is_alphabetic)
                || !name
                    .chars()
                    .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_'))
                || sign(&lower[i + 2]).is_some()
            {
                return s.into();
            }
            i += 3;
            if lower.get(i).is_some_and(|w| w == "dash")
                && !lower.get(i + 1).is_some_and(|w| w == "dash")
            {
                if *name != "force"
                    || !lower[i..]
                        .iter()
                        .map(String::as_str)
                        .take(4)
                        .eq(["dash", "with", "dash", "lease"])
                {
                    return s.into();
                }
                out.push("--force-with-lease".into());
                i += 4;
            } else {
                out.push(format!("--{name}"))
            }
        } else if sign(current) == Some("-")
            && next.len() == 1
            && next.starts_with(char::is_alphabetic)
        {
            out.push(format!("-{}", words[i + 1]));
            i += 2;
            if words.starts_with(&["git", "commit"]) && next == "m" {
                let message = words[i..].join(" ");
                if message.is_empty()
                    || !message
                        .chars()
                        .all(|c| c.is_alphanumeric() || " .,_'’".contains(c))
                    || lower[i..].iter().any(|w| sign(w).is_some())
                    || lower[i..].windows(2).any(|w| pair(&w[0], &w[1]).is_some())
                {
                    return s.into();
                }
                out.push(format!("\"{message}\""));
                break;
            }
        } else if both.is_some() || sign(current).is_some() {
            return s.into();
        } else {
            out.push(words[i].to_owned());
            i += 1;
        }
    }
    out.join(" ")
}

#[cfg(test)]
mod tests {
    use super::matches;

    #[test]
    fn a_flag_group_preserves_each_spoken_letter() {
        assert!(matches("rm dash r dash f logs", "rm -rf logs"));
        assert!(!matches("rm dash r logs", "rm -rf logs"));
        assert!(matches(
            "git diff dash dash stat dash n 5",
            "git diff --stat-n 5"
        ));
        assert!(matches(
            "git diff dash dash stat dash n 5",
            "git diff --stat -n 5"
        ));
    }
    #[test]
    fn quotes_can_surround_an_argument() {
        assert!(matches("cd project files", "cd \"project files\""));
        for wrong in [
            "cd 'project files",
            "cd project '' files",
            "'cd project files'",
            "cd project\nfiles",
            "cd project files | more",
        ] {
            assert!(!matches("cd project files", wrong));
        }
        assert!(!matches("cd \"project files\"", "cd project files"));
    }
}
