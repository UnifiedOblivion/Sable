use super::*;

pub const TOGGLES: [(&str, &str, &str); 9] = [
    ("Wi-Fi", "wifi", "network-wifi"),
    ("Bluetooth", "bt", "bluetooth"),
    ("Dark Mode", "dark", "colors"),
    ("Brightness", "bright", "display"),
    ("Night Light", "night", "nightlight"),
    ("Do Not Disturb", "dnd", "notifications"),
    ("Airplane Mode", "flight", "network-airplanemode"),
    ("Audio Output", "output", "sound-defaultoutputproperties"),
    ("Audio Input", "input", "sound-defaultinputproperties"),
];

const APPS: &str = "Windows Terminal|terminal|wt.exe
Visual Studio Code|code|code.exe
Microsoft Teams|teams|msteams:
File Explorer|files|explorer.exe
Google Chrome|chrome|chrome.exe
Microsoft Edge|edge|msedge.exe
Mozilla Firefox|ff|firefox.exe
Windows PowerShell|ps|powershell.exe
Command Prompt|cmd|cmd.exe
Task Manager|tm|taskmgr.exe
Control Panel|cp|control.exe
Calculator|calc|calc.exe
Notepad|note|notepad.exe
Paint|draw|mspaint.exe
Snipping Tool|snip|ms-screenclip:
Microsoft Word|word|winword.exe
Microsoft Excel|excel|excel.exe
Microsoft Outlook|mail|outlook.exe
Microsoft PowerPoint|ppt|powerpnt.exe
Microsoft OneNote|onenote|onenote.exe
Microsoft Store|store|ms-windows-store:
Windows Settings|prefs|ms-settings:
Windows Media Player|wmp|wmplayer.exe
Remote Desktop Connection|rdp|mstsc.exe
Disk Management|disk|diskmgmt.msc
Device Manager|devmgr|devmgmt.msc
Event Viewer|logs|eventvwr.exe
System Information|sysinfo|msinfo32.exe
Character Map|chars|charmap.exe
Resource Monitor|resmon|resmon.exe
Performance Monitor|perf|perfmon.exe
Windows Sandbox|sandbox|WindowsSandbox.exe
Windows Clock|clock|ms-clock:
Windows Photos|photos|ms-photos:
Spotify|music|spotify:
Discord|chat|discord:
Slack|slack|slack:
Zoom Workplace|zoom|zoommtg:
GitHub Desktop|ghd|github-desktop:
Adobe Photoshop|photoedit|photoshop.exe
Adobe Illustrator|illustrate|illustrator.exe
Adobe Premiere Pro|premiere|Adobe Premiere Pro.exe
Adobe After Effects|ae|AfterFX.exe
Visual Studio|vs|devenv.exe
PowerToys Settings|toys|PowerToys.exe
Docker Desktop|docker|Docker Desktop.exe
VLC Media Player|vlc|vlc.exe
OBS Studio|obs|obs64.exe
Blender|blend|blender.exe
Brave Browser|brave|brave.exe
Steam|games|steam:
Notion|notes|notion:
Figma|fig|figma:
Windows Fax and Scan|scan|WFS.exe
Quick Assist|assist|quickassist.exe
Sound Recorder|recorder|ms-callrecording:
Magnifier Tool|mag|magnify.exe
On-Screen Keyboard|osk|osk.exe
Windows Narrator|read|narrator.exe
Windows Memory Diagnostic|memory|mdsched.exe";

impl CatalogSnapshot {
    pub fn synthetic() -> Self {
        let mut rows = Vec::with_capacity(10000);
        let mut add = |title: &str, kind, alias: &str, target: &str, syn: &str| {
            let id = rows.len() as u32;
            rows.push(Entry::new(id, title, kind, alias, target, syn));
        };
        for line in APPS.lines() {
            let mut p = line.split('|');
            let name = p.next().unwrap();
            add(
                name,
                Kind::App,
                p.next().unwrap(),
                p.next().unwrap(),
                match name {
                    "Windows Terminal" => "shell",
                    "Visual Studio Code" => "editor",
                    "File Explorer" => "fe",
                    "Microsoft Edge" | "Microsoft Excel" => "me",
                    "Snipping Tool" => "st",
                    "Microsoft Outlook" => "mo",
                    "System Information" => "si",
                    "Adobe Photoshop" => "ap",
                    "Adobe Illustrator" => "ai",
                    "Adobe Premiere Pro" => "app",
                    _ => "",
                },
            )
        }
        Self::controls(&mut rows, false);
        let start = rows.len();
        let projects = [
            "Atlas", "Borealis", "Cedar", "Delta", "Ember", "Fjord", "Garden", "Harbor", "Ion",
            "Juniper", "Kinetic", "Lumen", "Meridian", "Nova", "Orchid", "Pine", "Quartz", "Ridge",
            "Solstice", "Tidal", "Unity", "Vale", "West", "Xenon", "Yarrow", "Zenith", "North",
            "Orbit", "Acorn", "Helix", "Iris", "Mosaic",
        ];
        let topics = [
            "Design review",
            "Client feedback",
            "Weekly planning",
            "Meeting notes",
            "Research summary",
            "Team schedule",
            "Sound design",
            "Display calibration",
            "Screen recording",
            "Code review",
            "Launch checklist",
            "Terminal logs",
            "Bluetooth test",
            "Voice samples",
            "Dark theme",
            "Search index",
            "Capture workflow",
            "Release notes",
            "Network audit",
            "Project brief",
            "Production budget",
            "Roadmap",
            "Camera setup",
            "User interviews",
            "Site analytics",
            "Audio export",
            "File transfer",
            "Brand assets",
            "App inventory",
            "Marketing plan",
            "WiFi survey",
            "Invoice",
        ];
        for i in 0..10000 - start {
            let ext = ["pdf", "docx", "md", "xlsx", "pptx"][i % 5];
            let title = format!(
                "{} {} {} Q{}.{}",
                projects[i % 32],
                topics[(i / 32) % 32],
                2024 + i / 4096,
                1 + (i / 1024) % 4,
                ext
            );
            rows.push(Entry::new(
                rows.len() as u32,
                &title,
                Kind::File,
                "",
                "",
                "",
            ))
        }
        Self { rows }
    }

    pub fn live(mut rows: Vec<Entry>) -> Self {
        Self::controls(&mut rows, true);
        Self { rows }
    }
    fn controls(rows: &mut Vec<Entry>, live: bool) {
        let mut add = |title: &str, kind, alias: &str, target: &str, syn: &str| {
            rows.push(Entry::new(
                rows.len() as u32,
                title,
                kind,
                alias,
                target,
                syn,
            ));
        };
        for (name, key, uri) in TOGGLES {
            add(
                name,
                Kind::Toggle,
                key,
                &format!("ms-settings:{uri}"),
                match key {
                    "wifi" => "wireless",
                    "bt" => "pair",
                    "dark" => "dark theme",
                    _ => "",
                },
            )
        }
        if live {
            for (title, target) in [
                ("Dispatch to Agent", "dispatch"),
                ("Dispatch to Claude Code", "dispatch-claude"),
                ("Dispatch to Codex", "dispatch-codex"),
            ] {
                add(title, Kind::Command, target, target, "agent coding task")
            }
            add(
                "Search Web / Research…",
                Kind::Command,
                "web",
                "web",
                "research",
            );
            add(
                "Master Volume",
                Kind::Toggle,
                "volume",
                "ms-settings:sound",
                "sound level",
            );
            add("Mute", Kind::Toggle, "mute", "ms-settings:sound", "silence");
        }
        for line in include_str!("settings.tsv").lines() {
            let (name, uri) = line.split_once('\t').unwrap();
            add(
                name,
                Kind::Settings,
                "",
                uri,
                match name {
                    "Display" => "resolution",
                    "Sound" => "volume",
                    "Taskbar" => "task bar",
                    "Notifications" => "alerts",
                    "Installed apps" => "uninstall",
                    "Windows Update" => "updates",
                    _ => "",
                },
            );
        }
        for (title, key, syn) in [
            ("Voice Dictate", "dictate", "voice"),
            (
                "Edit clipboard",
                "editclip",
                "rewrite polish copied text voice concise",
            ),
            (
                "Circle a reference",
                "circle",
                "circle to ask image screenshot text dictate screen OCR",
            ),
            ("Voice Ask", "ask", "assistant"),
            ("Ask Sable…", "asktyped", "assistant type request question"),
            (
                "Ask history",
                "answers",
                "previous answers replies conversations",
            ),
            (
                "Assistant memory",
                "memories",
                "remember forget recall preferences personalize Ask",
            ),
            ("Voice Web Search", "voiceweb", "web ask"),
            (
                "Sable Files",
                "sablefiles",
                "sable files file manager folders browse explorer open window directory",
            ),
            (
                "Captures",
                "captures",
                "captures screenshots recordings screen capture gallery media videos photos clips",
            ),
            ("Capture Screen", "screen", "screenshot"),
            ("Record Screen", "record", "screen recording video"),
            ("Record Region", "recordregion", "record area clip"),
            ("Capture Region", "capture", "crop"),
            ("Capture Text (OCR)", "ocr", "extract text"),
            ("Island Hub", "hub", "media"),
            ("Generate UUID", "uuid", "guid"),
        ] {
            add(title, Kind::Command, key, key, syn)
        }
    }
}
