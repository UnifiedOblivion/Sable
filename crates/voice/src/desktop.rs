//! Names as they are compared, and the words people put around a request.
//! What a request asks for is read in `understand`.

pub fn app_key(name: &str) -> String {
    let s: String = name
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect();
    match s.as_str() {
        "vscode" | "visualstudiocode" => "code".into(),
        "microsoftedge" | "edge" => "msedge".into(),
        "googlechrome" | "chrome" => "chrome".into(),
        "firefoxbrowser" | "mozillafirefox" | "firefox" => "firefox".into(),
        "microsoftword" | "word" => "winword".into(),
        "microsoftexcel" | "excel" => "excel".into(),
        "microsoftpowerpoint" | "powerpoint" => "powerpnt".into(),
        "microsoftoutlook" | "outlook" | "olk" => "outlook".into(),
        "microsoftteams" | "teams" | "msteams" => "msteams".into(),
        "windowsterminal" | "terminal" | "wt" => "windowsterminal".into(),
        "obsstudio" | "obs" | "obs64" | "obs32" => "obs64".into(),
        "t3code" | "t3codenightly" => "t3code".into(),
        "fileexplorer" => "explorer".into(),
        "taskmanager" => "taskmgr".into(),
        _ => s,
    }
}
pub fn current_window(name: &str) -> bool {
    matches!(
        app_key(name).as_str(),
        "this"
            | "thiswindow"
            | "thewindow"
            | "currentwindow"
            | "thecurrentwindow"
            | "activewindow"
            | "thisapp"
            | "theapp"
            | "currentapp"
            | "thecurrentapp"
            | "activeapp"
            | "thisapplication"
            | "thisprogram"
    )
}
/// Take the everyday words off the end of a request that has no text of its
/// own to keep.
pub(crate) fn without_manners(mut s: &str) -> &str {
    loop {
        let lower = s.to_ascii_lowercase();
        let Some(words) = [
            " please",
            " for me",
            " right now",
            " now",
            " thanks",
            " thank you",
            " on my pc",
            " on my computer",
            " on this pc",
            " on this computer",
        ]
        .iter()
        .find(|p| lower.ends_with(**p)) else {
            return s;
        };
        s = s[..s.len() - words.len()].trim_end_matches([',', '.', ' ']);
    }
}
/// The request without what people put before it: "Hey Sable, could you…".
pub(crate) fn after_address(mut s: &str) -> &str {
    for _ in 0..6 {
        let lower = s.to_ascii_lowercase();
        let Some(prefix) = [
            "hey sable",
            "hey",
            "okay",
            "ok",
            "sable",
            "please",
            "can you",
            "could you",
            "would you",
            "will you",
            "i want you to",
            "i need you to",
            "i'd like you to",
            "i’d like you to",
            "i would like you to",
            "go ahead and",
            "just",
        ]
        .iter()
        .find(|p| {
            lower
                .strip_prefix(**p)
                .is_some_and(|r| r.starts_with([' ', ',']))
        }) else {
            break;
        };
        s = s[prefix.len()..].trim_start_matches([' ', ',']);
    }
    s
}
