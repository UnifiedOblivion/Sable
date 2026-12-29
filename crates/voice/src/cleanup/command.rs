//! Compare command words and spoken punctuation before trying to group
//! options. The model can resolve grouping, but cannot add a symbol.
use super::{CleanupStyle, ScreenContext};

fn prose(s: &str) -> bool {
    let mut words = s.split_whitespace();
    let first = words.next().unwrap_or_default().to_ascii_lowercase();
    let second = words.next().unwrap_or_default().to_ascii_lowercase();
    matches!(
        second.as_str(),
        "is" | "are" | "was" | "were" | "has" | "can" | "should"
    ) || "i i'm we you the a please why what how can could would when which where if
    explain tell show help summarize describe check review fix find look read write keep add
    change update make use do don't first then list delete run open compare rename build
    generate test give bring send let implement refactor"
        .split_whitespace()
        .any(|w| w == first.trim_end_matches([',', ':']))
        || s.ends_with(['?', '!'])
        || s.contains(". ")
        || s.contains(", ")
        || words.any(|w| {
            matches!(
                w,
                "please"
                    | "the"
                    | "my"
                    | "can"
                    | "should"
                    | "is"
                    | "are"
                    | "what"
                    | "before"
                    | "because"
            )
        })
}

fn terminal(screen: &ScreenContext) -> bool {
    platform_win::insert::line_sensitive(&screen.app)
        || (screen.field_lines == platform_win::insert::FieldLines::Single || screen.single_line)
            && (screen.app.is_empty() || platform_win::insert::embedded_terminal(&screen.app))
}

pub(crate) fn active(s: &str, style: CleanupStyle, screen: &ScreenContext) -> bool {
    if s.is_empty() || s.contains(['\n', '\r']) {
        return false;
    }
    if line(s) {
        return true;
    }
    !prose(s)
        && (terminal(screen)
            || style.coding()
                && s.split_whitespace().skip(1).any(|w| {
                    w.starts_with('-')
                        || matches!(w, "dash" | "hyphen" | "backslash" | "slash" | "pipe")
                }))
}

// A free-form prompt can be polished at a terminal. It cannot turn
// into a command or acquire a new switch, path, wildcard or operator.
pub(crate) fn introduced(source: &str, answer: &str, screen: &ScreenContext) -> bool {
    if !terminal(screen) {
        return false;
    }
    if line(answer) || !prose(answer) && !answer.ends_with('.') {
        return true;
    }
    let syntax = |s: &str| {
        s.split_whitespace()
            .filter(|w| {
                let word = w.trim_end_matches(['.', ',', '!', '?']);
                word.contains([
                    '/', '\\', '@', '=', '*', '&', '|', '~', '>', '<', '$', ';', '%', '^', '#',
                    '+', '_', '.', '\x60',
                ]) || word.starts_with('-')
                    || word.contains(':') && !word.ends_with(':')
            })
            .map(|w| w.trim_end_matches(['.', ',', '!', '?', ':']).to_lowercase())
            .collect::<Vec<_>>()
    };
    let signs = syntax(answer);
    if syntax(source) == signs {
        return false;
    }
    let spoken = row(source, true, false, false);
    let mut rest = spoken.as_slice();
    for word in signs {
        // A dictation may have spoken the punctuation of a path, or
        // named a visible identifier in parts, in a prose request.
        let term = if word.contains('_')
            && word.chars().all(|c| c.is_alphanumeric() || c == '_')
            && screen.terms.iter().any(|s| s.eq_ignore_ascii_case(&word))
            && !source.to_lowercase().contains(&word)
        {
            word.replace('_', " ")
        } else {
            word
        };
        let parts = row(&term, false, false, false);
        if parts.is_empty() {
            return true;
        }
        let Some(pos) = rest.windows(parts.len()).position(|p| p == parts) else {
            return true;
        };
        rest = &rest[pos + parts.len()..];
    }
    false
}
fn line(s: &str) -> bool {
    let mut words = s.split_whitespace();
    let first = words.next().unwrap_or_default().to_ascii_lowercase();
    let next = words.next().unwrap_or_default().to_ascii_lowercase();
    if matches!(
        next.as_str(),
        "is" | "are" | "was" | "were" | "has" | "should"
    ) {
        return false;
    }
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
        "sudo",
        "kubectl",
        "terraform",
        "helm",
        "winget",
        "systemctl",
        "chmod",
        "chown",
        "del",
        "rmdir",
        "scp",
        "netstat",
        "taskkill",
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
    let cmdlet = cmdlet_verb(first.split('-').next().unwrap_or_default())
        && (matches!(next.as_str(), "dash" | "hyphen") || first.contains('-'));
    !s.contains(['\r', '\n']) && (tool || cmdlet)
}

fn cmdlet_verb(verb: &str) -> bool {
    [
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

// Keep the program name and signs. Arguments can be joined, and the
// second reading permits internal hyphens and grouped short flags.
fn row(text: &str, spoken: bool, joined: bool, grouped: bool) -> Vec<String> {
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

        for (i, c) in word.char_indices() {
            let symbol = !c.is_alphanumeric();
            if symbol {
                if start < i {
                    out.push(word[start..i].to_lowercase())
                }
                start = i;
                if !(joined
                    && c == '-'
                    && word[..i].ends_with(char::is_alphanumeric)
                    && word[i + 1..].starts_with(char::is_alphanumeric))
                {
                    out.push(c.to_string());
                }
                start += c.len_utf8();
            }
        }
        if start < word.len() {
            out.push(word[start..].to_lowercase())
        }
    }
    out
}

// Only restore word boundaries after the symbols have matched. A literal
// flag, a quoted argument or text after a shell operator is not a cue.
fn boundaries(source: &str, answer: &str) -> String {
    let lower = source.to_ascii_lowercase();
    let mut spoken = lower.split_whitespace();
    let tool = spoken.next().unwrap_or_default();
    let (first, tail) = answer
        .split_once(char::is_whitespace)
        .unwrap_or((answer, ""));
    if tool.eq_ignore_ascii_case(first) && matches!(spoken.next(), Some("dash" | "hyphen")) {
        if let Some(rest) = tail.trim_start().strip_prefix('-') {
            // A PowerShell verb can also be a command taking Unix options
            // (sort -nr, read -rp). Only join a recognized verb/noun pair.
            let noun = rest.split(char::is_whitespace).next().unwrap_or_default();
            let cmdlet = match (tool, noun.to_ascii_lowercase().as_str()) {
                ("get", "content") => "Get-Content",
                ("get", "childitem") => "Get-ChildItem",
                ("get", "date") => "Get-Date",
                ("get", "location") => "Get-Location",
                ("write", "output") => "Write-Output",
                ("measure", "object") => "Measure-Object",
                _ => return answer.into(),
            };
            return format!("{cmdlet}{}", &rest[noun.len()..]);
        }
    }
    if answer.contains(['\'', '"', '|', '&', ';', '>', '<', '`']) {
        return answer.into();
    }
    if matches!(tool, "cargo" | "npm" | "pnpm" | "yarn")
        && (lower.contains(" dash dash dash dash ") || lower.contains(" double dash double dash "))
        && !lower.contains("----")
    {
        return answer.replace(" ----", " -- --");
    }
    if lower.starts_with("git log ") && lower.contains(" dash n ") {
        if let Some((before, count)) = answer.rsplit_once("-n ") {
            let option = before.split_whitespace().next_back().unwrap_or_default();
            // An option value can itself end in "-n", e.g. --grep=build-n.
            if matches!(option, "--oneline" | "--stat")
                && before.ends_with(option)
                && count
                    .split_whitespace()
                    .next()
                    .is_some_and(|n| n.parse::<u32>().is_ok())
            {
                return format!("{before} -n {count}");
            }
        }
    }
    answer.into()
}

pub(crate) fn check(source: &str, answer: &str) -> (String, &'static str, &'static str) {
    let answer = answer.trim();
    if matches(source, &super::spelling::plain_for_check(source, answer)) {
        (boundaries(source, answer), "used", "")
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
    for (joined, grouped) in [(false, false), (true, false), (false, true), (true, true)] {
        let old = row(source, true, joined, false);
        let mut new = row(answer, false, joined, grouped);
        for quote in ["\"", "'"] {
            if !old.iter().any(|w| w == quote) && quotes_wrap_arguments(answer, quote) {
                new.retain(|w| w != quote)
            }
        }
        if old.first() == new.first() && old.concat() == new.concat() {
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
            if lower
                .get(i + 2)
                .is_some_and(|w| w.len() == 1 && w.starts_with(char::is_alphabetic))
            {
                return s.into();
            }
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
