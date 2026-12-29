pub use crate::accent::{Accent, Ramp};
pub use crate::hotkeys::HotkeyPrefs;
pub use crate::widgets::{DeskWidget, WidgetKind, WidgetSize, DESK_WIDGETS, HUB_WIDGETS};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

macro_rules! choices {
    ($name:ident: $first:ident $(,$other:ident)*) => {
        #[derive(Clone,Copy,Debug,Default,Serialize,Deserialize,PartialEq,Eq)]
        pub enum $name { #[default] $first, $($other),* }
        impl $name { pub const ALL: &'static [Self] = &[Self::$first, $(Self::$other),*]; }
    }
}
choices!(AgentEarPriority: AttentionFirst, AlwaysShow, Off);
// How many sessions a page of the Notch's Agents tab holds: three rows of
// two lines, or five of one.
choices!(AgentRows: Comfortable, Compact);
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum AgentAttentionStyle {
    #[default]
    #[serde(alias = "AccentRail")]
    SoftTint,
    Quiet,
}
impl AgentAttentionStyle {
    pub const ALL: &'static [Self] = &[Self::SoftTint, Self::Quiet];
}
choices!(ConnectorWriteSafety: ConfirmInNotch, ReadOnlyOnly);
choices!(ConnectorAccess: DefaultPolicy, ReadOnly, ConfirmWrites, Disabled);
choices!(ConnectorTransport: StreamableHttp, LocalStdio);
choices!(ConnectorPreset: GitHub, Gmail, Context7, Slack, Discord, Linear, Notion, Calendar);

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct ConnectorToolSummary {
    pub name: String,
    pub description: String,
    pub read_only: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct ConnectorConfig {
    pub id: String,
    pub name: String,
    pub preset: Option<ConnectorPreset>,
    pub enabled: bool,
    pub transport: ConnectorTransport,
    pub url: String,
    pub command: String,
    pub args: Vec<String>,
    pub access: ConnectorAccess,
    pub cached_tools: Vec<ConnectorToolSummary>,
}

#[derive(Serialize)]
pub struct ConnectorInfo {
    pub config: ConnectorConfig,
    pub description: &'static str,
    pub auth: &'static str,
}

impl ConnectorPreset {
    pub fn info(self) -> ConnectorInfo {
        use ConnectorPreset::*;
        let google = "Google Workspace OAuth access token with the required scopes.";
        let (name, url, description, auth) = match self {
            GitHub => (
                "GitHub",
                "https://api.githubcopilot.com/mcp/",
                "Check open pull requests and review comments.",
                "GitHub personal access token with scoped repository access.",
            ),
            Gmail => (
                "Gmail",
                "https://gmailmcp.googleapis.com/mcp/v1",
                "Find a message or prepare a reply.",
                google,
            ),
            Context7 => (
                "Context7",
                "https://mcp.context7.com/mcp",
                "Look up the current documentation for a library.",
                "Use a Context7 API key for authenticated requests.",
            ),
            Slack => (
                "Slack",
                "https://mcp.slack.com/mcp",
                "Read a channel or confirm a post.",
                "OAuth access token from an approved Slack MCP client.",
            ),
            Discord => (
                "Discord",
                "",
                "Read messages and confirm channel replies.",
                "Supply your trusted Discord MCP bridge and its bearer token.",
            ),
            Linear => (
                "Linear",
                "https://mcp.linear.app/mcp",
                "Find engineering issues or file a ticket.",
                "Linear OAuth access token or personal API key.",
            ),
            Notion => (
                "Notion",
                "https://mcp.notion.com/mcp",
                "Look up a decision in project docs or meeting notes.",
                "Notion MCP OAuth access token, not an integration secret.",
            ),
            Calendar => (
                "Google Calendar",
                "https://calendarmcp.googleapis.com/mcp/v1",
                "Check upcoming events and meeting times.",
                google,
            ),
        };
        ConnectorInfo {
            config: ConnectorConfig {
                id: format!("{self:?}").to_ascii_lowercase(),
                name: name.into(),
                url: url.into(),
                preset: Some(self),
                ..Default::default()
            },
            description,
            auth,
        }
    }
}

pub fn connector_id(id: &str) -> bool {
    (1..=48).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-'))
}

/// No userinfo, query credentials, fragments, escapes or relative paths.
pub fn connector_url(url: &str) -> Option<(bool, &str, u16, &str)> {
    let (scheme, rest) = url.split_once("://")?;
    let tls = match scheme {
        "https" => true,
        "http" => false,
        _ => return None,
    };
    let (authority, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
    let (host, port) = match authority.split_once(':') {
        Some((h, p)) if p.bytes().all(|b| b.is_ascii_digit()) => (h, p.parse().ok()?),
        Some(_) => return None,
        None => (authority, if tls { 443 } else { 80 }),
    };
    (url.len() <= 512
        && port != 0
        && host.len() <= 253
        && host.split('.').all(|s| {
            (1..=63).contains(&s.len())
                && !s.starts_with('-')
                && !s.ends_with('-')
                && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
        && !path.contains("..")
        && path
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"/_-.".contains(&b)))
    .then_some((tls, host, port, if path.is_empty() { "/" } else { path }))
}

/// Public connector metadata is serialized into settings and WebView snapshots.
/// Refuse common credential encodings even outside the dedicated token field.
fn public_metadata(value: &str) -> bool {
    let s = value.to_ascii_lowercase();
    ![
        "github_pat_",
        "ghp_",
        "gho_",
        "xoxb-",
        "xoxp-",
        "sk-or-",
        "sk-proj-",
        "bearer ",
        "password=",
        "secret=",
        "token=",
        "api_key=",
        "api-key=",
    ]
    .iter()
    .any(|pattern| s.contains(pattern))
}

impl ConnectorConfig {
    pub fn valid(&self) -> bool {
        let clean = |s: &str| {
            public_metadata(s)
                && !s.chars().any(char::is_control)
                && !s.contains("..")
                && !crate::apart::is_always_named_in(s)
        };
        connector_id(&self.id)
            && public_metadata(&self.id)
            && self
                .cached_tools
                .iter()
                .all(|tool| public_metadata(&tool.name) && public_metadata(&tool.description))
            && !self.name.trim().is_empty()
            && self.name.len() <= 64
            && clean(&self.name)
            && match self.preset {
                Some(p) => {
                    let base = p.info().config;
                    self.id == base.id && self.name == base.name
                }
                None => !ConnectorPreset::ALL
                    .iter()
                    .any(|p| p.info().config.id == self.id),
            }
            && match self.transport {
                ConnectorTransport::StreamableHttp => {
                    connector_url(&self.url).is_some()
                        && public_metadata(&self.url)
                        && self.command.is_empty()
                        && self.args.is_empty()
                }
                ConnectorTransport::LocalStdio => {
                    self.url.is_empty()
                        && clean(&self.command)
                        && crate::files::whole(std::path::Path::new(&self.command))
                        && self.command.to_ascii_lowercase().ends_with(".exe")
                        && self.args.len() <= 32
                        && self.args.iter().all(|arg| {
                            let lower = arg.to_ascii_lowercase();
                            clean(arg)
                                && arg.len() <= 512
                                && !arg.contains(['@', '?'])
                                && ![
                                    "token",
                                    "password",
                                    "secret",
                                    "bearer",
                                    "api-key",
                                    "api_key",
                                    "apikey",
                                    "authorization",
                                    "--auth",
                                    "--key",
                                ]
                                .iter()
                                .any(|s| lower.contains(s))
                        })
                }
            }
    }
}
choices!(AgentHarness: Claude, Codex, OpenCode, Kiro, Cursor);
choices!(AgentHost: T3Code, WindowsTerminal, Orca, DesktopApp);
choices!(ClockFormat: Hour12, Hour24);
choices!(ClockPosition: Right, Left);
choices!(MeasurementSystem: Us, Metric);
choices!(TemperatureUnit: Fahrenheit, Celsius);
choices!(WeatherSky: ClearDay, ClearNight, PartlyCloudy, PartlyCloudyNight, Cloudy, Rain, Storm, Snow, Fog);
choices!(DockShape: Nook,Rectangular,Pill);
choices!(DockWidgetStyle: Integrated, Separate, Compact, Dial);
choices!(DockWidgetHover: Detail, Highlight, Off);
choices!(NotchWeather: Off, Symbol, Temperature);
// The parts of the resting Notch line. Each has its own switch, and they
// stand in the order the list gives.
choices!(NotchPart: Date, Clock, Sky, Temp);
impl NotchPart {
    pub const DEFAULTS: [Self; 4] = [Self::Date, Self::Clock, Self::Sky, Self::Temp];
    /// Every part once: the given order first, then any part it lacks.
    pub fn order(parts: &[Self]) -> [Self; 4] {
        let mut out = Self::DEFAULTS;
        let mut n = 0;
        for &part in parts.iter().chain(&Self::DEFAULTS) {
            if n < out.len() && !out[..n].contains(&part) {
                out[n] = part;
                n += 1
            }
        }
        out
    }
}
/// The entries of a list this build can read. One it does not know is left
/// out, and the rest of the list stands.
fn known<'de, D, T>(d: D) -> Result<Vec<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::de::DeserializeOwned,
{
    let list = serde_json::Value::deserialize(d)?;
    Ok(list
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|part| serde_json::from_value(part.clone()).ok())
        .collect())
}
/// The same for faces, which are listed by the widget that wears them.
fn known_faces<'de, D>(d: D) -> Result<std::collections::BTreeMap<WidgetKind, u8>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let faces = std::collections::BTreeMap::<String, serde_json::Value>::deserialize(d)?;
    Ok(faces
        .into_iter()
        .filter_map(|(kind, face)| {
            let kind = serde_json::from_value(kind.into()).ok()?;
            Some((kind, serde_json::from_value(face).ok()?))
        })
        .collect())
}
fn reads<T: serde::de::DeserializeOwned>(entry: &serde_json::Value) -> bool {
    serde_json::from_value::<T>(entry.clone()).is_ok()
}
type Reads = fn(&serde_json::Value) -> bool;
/// The lists `known` reads, each with what this build can read of it. What
/// it cannot is a newer one's, and goes back into the file: see `carry`.
const LISTS: [(&str, Reads); 9] = [
    ("saved_themes", reads::<SavedTheme>),
    ("app_writing_styles", reads::<AppWritingStyle>),
    ("connectors", reads::<ConnectorConfig>),
    ("hub_items", reads::<HubItem>),
    ("controls", reads::<Placement>),
    ("dock_widgets", reads::<WidgetKind>),
    ("hub_widgets", reads::<WidgetKind>),
    ("desk_widgets", reads::<DeskWidget>),
    ("notch_order", reads::<NotchPart>),
];
/// Whether this build can read all of what a preference is to be changed to.
/// A change comes from this build, so an entry nobody knows is no newer one's
/// but a mistake, and the list is not to lose it without a word.
pub fn reads_all(key: &str, value: &serde_json::Value) -> bool {
    type Faces = std::collections::BTreeMap<WidgetKind, u8>;
    match LISTS.iter().find(|list| list.0 == key) {
        Some((_, reads)) => value.as_array().is_some_and(|all| all.iter().all(reads)),
        None => key != "widget_faces" || reads::<Faces>(value),
    }
}
/// Put what only a newer build can read back into a list this one saves,
/// behind the nearest entry it stood behind.
fn carry(old: &[serde_json::Value], new: &mut Vec<serde_json::Value>, reads: Reads) {
    fn name(entry: &serde_json::Value) -> Option<&str> {
        let names = ["id", "app", "name"];
        names.iter().find_map(|key| entry[*key].as_str())
    }
    let mut at = 0;
    for entry in old {
        // One with a name is the same entry when its choices have changed.
        let same =
            |e: &serde_json::Value| e == entry || name(e).is_some() && name(e) == name(entry);
        if let Some(i) = new.iter().position(same) {
            at = i + 1
        } else if !reads(entry) {
            new.insert(at, entry.clone());
            at += 1
        }
    }
}
choices!(SearchCategory: All, Apps, Files, Actions, Settings, Shelf);
choices!(SearchLayout: Streamlined, Classic);
choices!(PreviewLight: Icon, Accent, Neutral, Off);
choices!(PreviewRows: Tinted, Rules, Plain);
choices!(HubAction: Search, Dictate, Capture, Ask, Circle, ReadText, Settings, Tray, Agents);
impl HubAction {
    pub const DEFAULTS: [Self; 4] = [Self::Search, Self::Dictate, Self::Capture, Self::Ask];

    pub fn label(self) -> &'static str {
        match self {
            Self::Search => "Search",
            Self::Dictate => "Dictate",
            Self::Capture => "Capture",
            Self::Ask => "Ask",
            Self::Circle => "Circle",
            Self::ReadText => "Copy text",
            Self::Settings => "Settings",
            Self::Tray => "Tray",
            Self::Agents => "Agents",
        }
    }

    /// Moving an existing shortcut swaps the two positions.
    pub fn place(self, slots: &mut [Self; 4], at: usize) {
        if at >= slots.len() {
            return;
        }
        if let Some(from) = slots.iter().position(|&other| other == self) {
            slots.swap(from, at);
        } else {
            slots[at] = self;
        }
    }
}
/// One favourite in the Notch Hub: a Sable tool, a Dock item, a quick
/// control or a countdown.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum HubItem {
    Action(HubAction),
    /// An app, a folder or a shortcut on the Dock, by its id there.
    Pin(String),
    Control(ControlId),
    /// A countdown of this many minutes, started with one click.
    Timer(u16),
}
impl HubItem {
    /// The most favourites the Hub holds: two rows of four.
    pub const MOST: usize = 8;
    pub fn action(&self) -> Option<HubAction> {
        match self {
            Self::Action(a) => Some(*a),
            _ => None,
        }
    }
    fn valid(&self) -> bool {
        match self {
            Self::Pin(id) => !id.is_empty() && id.len() <= 520,
            Self::Timer(minutes) => (1..=1440).contains(minutes),
            _ => true,
        }
    }
    /// A favourites list as the Hub can show it: each one once, no more
    /// than fit, and never none.
    pub fn tidy(items: &mut Vec<Self>) {
        let mut seen: Vec<Self> = Vec::new();
        items.retain(|i| {
            let keep = i.valid() && !seen.contains(i);
            if keep {
                seen.push(i.clone())
            }
            keep
        });
        items.truncate(Self::MOST);
        if items.is_empty() {
            *items = HubAction::DEFAULTS.map(Self::Action).into()
        }
    }
}
// The screen edge the Side Notch hangs on, and when it is there: always,
// or only while an agent or a timer is at work.
choices!(SideEdge: Left, Right);
choices!(SideShow: Always, Active);
choices!(SideView: Live, Ask, Notes, Tools);
choices!(ExitSmoothness: Gentle,Balanced,Crisp,UltraGentle,Custom);
choices!(VoiceVisual: Aurora,Halftone,StudioBars,Horizon,Ripple);
impl VoiceVisual {
    /// The nearest one that 0.6.0 and earlier can draw. Those builds put
    /// every preference back to its default at a name they do not know.
    pub fn older(self) -> Self {
        match self {
            Self::Horizon => Self::Aurora,
            Self::Ripple => Self::Halftone,
            known => known,
        }
    }
}
// The mark the Dither style is printed with: round dots, an ordered Bayer
// grid of squares, scan lines, a diagonal weave, typed characters, or cells
// that are hollow until the light fills them.
choices!(DitherPattern: Dots, Bayer, Lines, Weave, Glyphs, Cells);
impl DitherPattern {
    /// The nearest one that 0.7.0 and earlier can print.
    pub fn older(self) -> Self {
        match self {
            Self::Glyphs => Self::Dots,
            Self::Cells => Self::Bayer,
            known => known,
        }
    }
}
// Who keeps the voice views company: the marten, a sphere of points, or the
// state's own sign.
choices!(Companion: Marten, Sphere, Sign);
// How one view gives way to the next: as the interface style has it, as one
// body changing shape, as points that scatter and form again, or as a fade.
choices!(ViewChange: Theme, Morph, Points, Fade);
// When a symbol moves: under the pointer and as its state changes, or only as
// its state changes. `icon_micro_animations` turns both off.
choices!(IconMotion: Lively, Subtle);
// The curve where a Notch meets the edge of the display.
choices!(NotchShoulder: Natural, Tight, Broad);
// The picture on the weather card: whichever suits the interface style, the
// halftone scene, or the optical mark.
choices!(WeatherArt: Theme, Halftone, Optical);
// How large figures are drawn on the clock, the weather card and timers: as
// the interface style has them, in the interface face, or as lit points.
choices!(Numerals: Theme, Standard, Matrix);
// Light that travels the Notch's rim while Sable listens, thinks or speaks.
choices!(EdgeLight: Subtle, Off, Vivid);
// How much of a dictation's speech habits cleanup takes out. Light removes
// fillers and stutters. Balanced also resolves restarts and corrections.
// Thorough also joins repeated points.
choices!(CleanupStrength: Balanced, Light, Thorough);
choices!(SearchScopePreset: Quick,Standard,Deep);
impl SearchScopePreset {
    /// Files directly in a selected folder are at level one. Zero is unlimited.
    pub const fn default_depth(self) -> u8 {
        match self {
            Self::Quick => 6,
            Self::Standard | Self::Deep => 8,
        }
    }
}

choices!(Hue: Violet,Ice,Rose,Amber,Pearl);
choices!(DockIconSize: Standard,Compact,Large);
choices!(DockSpacing: Balanced,Tight,Airy);
choices!(RunningIndicator: LuminousBar,SubtleDot,MinimalLine);
// The light an icon throws on the Dock under the pointer: a soft pool, the
// pool with a bright line along the shelf, or none.
choices!(DockHoverLight: Glow, Line, Off);
// The Dither style's marks on the Dock, under a lit icon and at the foot of
// each instrument: a dithered fade, a row of dots, or none.
choices!(DitherAccent: Fade, Dots, Off);
choices!(NotchStyle: HardwareNotch,FloatingPill,MinimalHairline);
choices!(HoverTint: Balanced,Whisper,Defined);
choices!(IconStyle: Native,SquircleGlass,Monochrome,Porcelain,Carbon);
choices!(LaunchBounce: Lively,Subtle,Off);
choices!(PreviewSize: Standard,Compact,Large);
choices!(PreviewSwitch: Brief,Instant,Full);
choices!(SwitcherLayout: Grid,Strip,List);
choices!(SwitcherScope: All,Display);
impl PreviewSwitch {
    pub fn delay(self, initial_ms: u16) -> f64 {
        let wait = f64::from(initial_ms) / 1000.;
        match self {
            Self::Instant => 0.,
            Self::Brief => (wait * 0.5).clamp(0.09, 0.18),
            Self::Full => wait,
        }
    }
}
choices!(InsertBehavior: Paste,CopyOnly);
choices!(SettingsDensity: Regular, Compact, Spacious);
choices!(PreviewLayout: Automatic, Expanded, Hidden);
choices!(SettingsTheme: Dark, Light, System);
choices!(InterfaceStyle: Sable, Focus, Dither);
choices!(SignalMode: Matrix, Still, Classic);
choices!(SignalColor: Spectrum, Accent, Pearl);
// Which dictations leave a recording on disk: none, the ones that failed
// (so they can be tried again), or every one.
choices!(DictationAudio: Off, Failed, All);
// How long a recording is kept before Sable deletes it.
choices!(KeepFor: Week, TwoWeeks, Month, Forever);
impl KeepFor {
    /// The age, in days, past which a recording is deleted. None keeps it.
    pub fn days(self) -> Option<u64> {
        match self {
            Self::Week => Some(7),
            Self::TwoWeeks => Some(14),
            Self::Month => Some(30),
            Self::Forever => None,
        }
    }
}
// How far a voice light moves for the same speech.
choices!(SignalResponse: Balanced, Calm, Lively);
impl SignalResponse {
    /// What the meter is multiplied by before it fills the light. Speech
    /// into a headset reads between a quarter and a half of the meter.
    pub fn gain(self) -> f32 {
        match self {
            Self::Calm => 1.2,
            Self::Balanced => 1.9,
            Self::Lively => 3.,
        }
    }
}
choices!(FocusTone: Neutral, Slate, Sand);
choices!(FocusEdges: Balanced, Soft, Crisp);
choices!(FocusIcons: Outline, Accent, Color);
choices!(WidgetIcons: Theme, Color, Accent, Outline);
choices!(CornerStyle: Rounded, Subtle, Capsule);
impl CornerStyle {
    /// Corner radius of a control `h` tall: a tab, a button, a chip, a
    /// switch. `Rounded` is a rounded rectangle, `Subtle` is nearly square
    /// and `Capsule` is the full half-height round.
    pub fn radius(self, h: f32) -> f32 {
        match self {
            Self::Rounded => (h * 0.3).clamp(4., 11.).min(h / 2.),
            Self::Subtle => (h * 0.17).clamp(2.5, 6.).min(h / 2.),
            Self::Capsule => h / 2.,
        }
    }
}
choices!(CleanupStyle: Clean,Raw,Concise,Email,Code,ConciseCode,Notes,Formal,Casual);
impl CleanupStyle {
    pub fn coding(self) -> bool {
        matches!(self, Self::Code | Self::ConciseCode)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Clean => "Default",
            Self::Code => "Coding",
            Self::ConciseCode => "Concise coding",
            Self::Email => "Email",
            Self::Casual => "Casual",
            Self::Concise => "Concise",
            Self::Formal => "Formal",
            Self::Notes => "Notes",
            Self::Raw => "Raw",
        }
    }
}
choices!(VoiceMode: Cloud, Local);
// Automatic lets the Ask model hand a question to web search or research
// when it needs current or outside facts. WhenAsked waits for the words.
choices!(WebAccess: Automatic, WhenAsked, Off);
// Asked once, at the first request that needs it.
choices!(Consent: Unasked, Allowed, Refused);
choices!(LocalSttEngine: Whisper, WindowsOffline, LocalServer);
// The models that run on this PC. Parakeet is not a Whisper, but it comes from
// the same download, is chosen from the same list and is used the same way.
choices!(LocalWhisperModel: BaseEn, TinyEn, SmallEn, LargeV3Turbo, ParakeetV3);
choices!(LocalLlmMode: Off, LocalServer);
choices!(ScreenContextMode: AppAndTerms, FullSnippet, Off);

fn stt_url() -> String {
    "http://127.0.0.1:8080/v1".into()
}
fn llm_url() -> String {
    "http://127.0.0.1:11434/v1".into()
}
fn stt_model() -> String {
    "whisper-1".into()
}
fn llm_model() -> String {
    "qwen3.5:4b".into()
}

/// Strict authority and path grammar shared by the settings bridge and WinHTTP.
pub fn loopback(url: &str) -> Option<(bool, &str, u16, &str)> {
    if url.len() > 160 {
        return None;
    }
    loopback_request(url)
}
/// The validated base URL plus a fixed OpenAI endpoint suffix.
pub fn loopback_request(url: &str) -> Option<(bool, &str, u16, &str)> {
    let (scheme, rest) = url.split_once("://")?;
    let tls = match scheme {
        "https" => true,
        "http" => false,
        _ => return None,
    };
    let (authority, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
    let (host, port) = match authority.split_once(':') {
        Some((host, p)) if p.bytes().all(|b| b.is_ascii_digit()) => (host, p.parse::<u16>().ok()?),
        Some(_) => return None,
        None => (authority, if tls { 443 } else { 80 }),
    };
    (matches!(host, "127.0.0.1" | "localhost")
        && port != 0
        && !path.contains("..")
        && path
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"/_-.".contains(&b)))
    .then_some((tls, host, port, path.trim_end_matches('/')))
}
choices!(ControlId: Volume,OutputDevice,MicMute,Brightness,DarkMode,Ethernet,Media,WiFi,Bluetooth,Lock,DisplayOff);

pub use crate::screens::MonitorKey;
/// Which displays a surface is shown on.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum Screens {
    /// Every connected display.
    #[default]
    All,
    /// The display Windows calls the main one.
    Primary,
    /// The display the user is working on: the one holding the focused window.
    Active,
    /// One display the user picked. While it is unplugged, the main one.
    Monitor { key: MonitorKey },
}
impl Screens {
    /// The one display this names, for a surface that is only ever on one.
    /// `keys` lists the connected displays. `All` reads as `Active`.
    pub fn pick(&self, keys: &[MonitorKey], primary: usize, active: usize) -> usize {
        let last = keys.len().saturating_sub(1);
        match self {
            Self::Primary => primary,
            Self::All | Self::Active => active,
            Self::Monitor { key } => key.resolve(keys).unwrap_or(primary),
        }
        .min(last)
    }
    /// For each connected display, whether the surface is shown on it.
    pub fn shows(&self, keys: &[MonitorKey], primary: usize, active: usize) -> Vec<bool> {
        let one = self.pick(keys, primary, active);
        (0..keys.len())
            .map(|i| *self == Self::All || i == one)
            .collect()
    }
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum NotchTrigger {
    #[default]
    HoverAndClick,
    ClickOnly,
}
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum HoverOpenDelay {
    #[default]
    Natural,
    Instant,
    Quick,
    Patient,
    Deliberate,
}
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum NotchScale {
    #[default]
    Balanced,
    Compact,
    Small,
    Large,
    Wide,
    Expansive,
    ExtraLarge,
    Max,
}
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum DefaultNotchTab {
    Controls,
    Shelf,
    Agents,
    Tray,
    #[default]
    Hub,
    RememberLast,
}
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum AnimationSpeed {
    #[default]
    Balanced,
    Snappy,
    Swift,
    Brisk,
    Gentle,
    Relaxed,
    Fluid,
}
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum LauncherDensity {
    #[default]
    Comfortable,
    Compact,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct DockSuiteIcons {
    pub dictate: bool,
    pub capture: bool,
    pub search: bool,
    pub settings: bool,
}
impl DockSuiteIcons {
    pub fn all(on: bool) -> Self {
        Self {
            dictate: on,
            capture: on,
            search: on,
            settings: on,
        }
    }
    pub fn slots(self) -> impl Iterator<Item = usize> {
        [self.dictate, self.capture, self.search, self.settings]
            .into_iter()
            .enumerate()
            .filter_map(|(slot, on)| on.then_some(slot))
    }
    pub fn enabled_slots(self) -> Vec<usize> {
        self.slots().collect()
    }
    pub fn count(self) -> usize {
        self.slots().count()
    }
    pub fn all_on(self) -> bool {
        self.count() == 4
    }
    pub fn any_on(self) -> bool {
        self.count() != 0
    }
}

pub fn format_temp(c: f32, unit: TemperatureUnit) -> String {
    let (value, suffix) = match unit {
        TemperatureUnit::Fahrenheit => (c * 1.8 + 32., "°F"),
        TemperatureUnit::Celsius => (c, "°C"),
    };
    format!("{}{suffix}", value.round() as i32)
}
pub fn format_wind(kmh: f32, sys: MeasurementSystem) -> String {
    match sys {
        MeasurementSystem::Us => format!("{:.0} mph", kmh / 1.609344),
        MeasurementSystem::Metric => format!("{kmh:.0} km/h"),
    }
}
pub fn format_distance(km: f32, sys: MeasurementSystem) -> String {
    match sys {
        MeasurementSystem::Us => format!("{:.0} mi", km / 1.609344),
        MeasurementSystem::Metric => format!("{km:.0} km"),
    }
}
pub fn format_date(
    _year: u16,
    month: u16,
    day: u16,
    weekday: u16,
    sys: MeasurementSystem,
) -> String {
    let name = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"][weekday as usize % 7];
    let month = [
        "", "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ]
    .get(month as usize)
    .unwrap_or(&"");
    match sys {
        MeasurementSystem::Us => format!("{name}, {month} {day}"),
        MeasurementSystem::Metric => format!("{name}, {day} {month}"),
    }
}

#[test]
fn regional_display_and_location() {
    use MeasurementSystem::*;
    assert_eq!(format_temp(22., TemperatureUnit::Fahrenheit), "72°F");
    assert_eq!(format_temp(22., TemperatureUnit::Celsius), "22°C");
    assert_eq!(format_wind(10., Us), "6 mph");
    assert_eq!(format_wind(10., Metric), "10 km/h");
    assert_eq!(format_distance(16., Us), "10 mi");
    assert_eq!(format_distance(16., Metric), "16 km");
    assert_eq!(format_date(2026, 12, 14, 1, Us), "Mon, Dec 14");
    assert_eq!(format_date(2026, 12, 14, 1, Metric), "Mon, 14 Dec");
    let bytes = serde_json::to_vec(
        &serde_json::json!({"weather_location":format!("  \n{}\t","市".repeat(100))}),
    )
    .unwrap();
    assert_eq!(
        Preferences::restore(&bytes).weather_location,
        "市".repeat(80)
    );
}

fn enabled() -> bool {
    true
}
impl NotchTrigger {
    pub fn hover_delay(self, delay: HoverOpenDelay) -> Option<f64> {
        (self == Self::HoverAndClick).then_some(match delay {
            HoverOpenDelay::Instant => 0.06,
            HoverOpenDelay::Quick => 0.13,
            HoverOpenDelay::Patient => 0.7,
            HoverOpenDelay::Natural => 0.22,
            HoverOpenDelay::Deliberate => 0.42,
        })
    }
}
impl NotchScale {
    pub fn factor(self) -> f32 {
        match self {
            Self::Compact => 0.9,
            Self::Balanced => 1.,
            Self::Expansive => 1.12,
            Self::Small => 0.82,
            Self::Large => 1.24,
            Self::Wide => 1.36,
            Self::ExtraLarge => 1.60,
            Self::Max => 1.90,
        }
    }
}
impl DefaultNotchTab {
    pub fn resolve(self, last: usize) -> usize {
        match self {
            Self::Controls => 2,
            Self::Shelf => 1,
            Self::Agents => 3,
            Self::Tray => 4,
            Self::Hub => 0,
            Self::RememberLast => last,
        }
    }
}
impl AnimationSpeed {
    pub fn factor(self) -> f32 {
        match self {
            Self::Snappy => 1.4,
            Self::Swift => 1.7,
            Self::Brisk => 1.18,
            Self::Gentle => 0.86,
            Self::Relaxed => 0.58,
            Self::Balanced => 1.,
            Self::Fluid => 0.72,
        }
    }
}

/// The six materials. Three are opaque and three are liquid glass, drawn
/// as a tinted, lit sheet over the compositor's live blur.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum Material {
    #[default]
    PureObsidian,
    Graphite,
    PitchObsidian,
    /// State files written before the glass materials call this Win11Acrylic.
    #[serde(alias = "Win11Acrylic")]
    LiquidGlass,
    LightLiquidGlass,
    DarkLiquidGlass,
}
/// The numbers a material is drawn from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MaterialSpec {
    /// Upper and lower fill of a solid. A glass repeats its tint in both.
    pub top: u32,
    pub bottom: u32,
    pub glass: bool,
    /// Dark ink on a pale sheet.
    pub light: bool,
    /// Tint opacity with glass intensity at 0 and at 1.
    pub tint: (f32, f32),
    /// How the tint thins between those two. One is a straight line. More
    /// holds the everyday look through the middle of the slider and clears
    /// quickly toward its top.
    pub curve: f32,
    /// Lowest tint opacity, whatever the sliders say.
    pub floor: f32,
    /// Lowest tint opacity where the compositor cannot tone what shows
    /// through, and the tint alone has to carry the ink.
    pub plain_floor: f32,
    /// Rim light at the top and the foot of the outline.
    pub rim: (f32, f32),
    pub specular: f32,
}
impl Material {
    pub const ALL: &'static [Self] = &[
        Self::PitchObsidian,
        Self::PureObsidian,
        Self::Graphite,
        Self::LiquidGlass,
        Self::LightLiquidGlass,
        Self::DarkLiquidGlass,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::PitchObsidian => "Pitch Obsidian",
            Self::PureObsidian => "Pure Obsidian",
            Self::Graphite => "Graphite",
            Self::LiquidGlass => "Liquid Glass",
            Self::LightLiquidGlass => "Light Liquid Glass",
            Self::DarkLiquidGlass => "Dark Liquid Glass",
        }
    }
    pub fn spec(self) -> MaterialSpec {
        let solid = |top, bottom, rim| MaterialSpec {
            top,
            bottom,
            glass: false,
            light: false,
            tint: (1., 1.),
            curve: 1.,
            floor: 1.,
            plain_floor: 1.,
            rim,
            specular: 0.,
        };
        let glass =
            |tint, (range, curve), (floor, plain_floor), rim, specular, light| MaterialSpec {
                top: tint,
                bottom: tint,
                glass: true,
                light,
                tint: range,
                curve,
                floor,
                plain_floor,
                rim,
                specular,
            };
        match self {
            // Neutral steps. Pitch meets the black edge of the display.
            Self::PitchObsidian => solid(0x030303, 0x000000, (0.16, 0.05)),
            Self::PureObsidian => solid(0x101010, 0x040404, (0.22, 0.08)),
            Self::Graphite => solid(0x202020, 0x101010, (0.25, 0.10)),
            // The rim and specular are quiet on purpose: one fine highlight
            // along the upper edge, as on a machined sheet, not a plastic bead.
            //
            // Liquid Glass is the clear one: a tenth of smoke at the default
            // Transparency and nothing else over a dark or a mid-toned
            // desktop. Dark Liquid Glass is smoked all the way through and
            // Light Liquid Glass is porcelain. None of the three carries its
            // ink by its tint alone. `dim` and `tone` say what is done to
            // the desktop where the ink would not read.
            Self::LiquidGlass => glass(
                0x0a0a0a,
                ((0.46, 0.0), 0.52),
                (0.02, 0.35),
                (0.58, 0.18),
                0.12,
                false,
            ),
            Self::LightLiquidGlass => glass(
                0xf8f8fc,
                ((0.68, 0.12), 1.),
                (0.10, 0.55),
                (0.94, 0.5),
                0.34,
                true,
            ),
            Self::DarkLiquidGlass => glass(
                0x000000,
                ((0.87, 0.20), 1.),
                (0.16, 0.62),
                (0.40, 0.12),
                0.06,
                false,
            ),
        }
    }
    /// How the compositor dims the desktop behind a dark glass before the
    /// tint goes over it: `[cap, fall]`. A place of luminance `y` keeps
    /// `cap * y ^ -fall` of its light, and never more than all of it. White
    /// is held to `cap`, and whatever is darker than a mid grey comes through
    /// as it is. Windows works this out for every place under the sheet and
    /// every frame, so one glass can be clear over a dark photo at its left
    /// and dimmed over a white page at its right, with no step between.
    pub fn dim(self, alpha: f32) -> [f32; 2] {
        // The brightest the finished sheet may be, and how level it runs
        // up to there.
        let (most, fall) = match self {
            // The second line of a label still reads at 4.5:1 on this, with
            // the light that lies on the sheet.
            Self::LiquidGlass => (0.365, 0.38),
            // Darker than its ink needs. That is the point of it: over a
            // white page it is smoke, where the clear glass is a mid grey.
            Self::DarkLiquidGlass => (0.28, 0.32),
            _ => return [1., 0.],
        };
        let own = (self.spec().top & 255) as f32 / 255. * alpha;
        [
            ((most - own) / (1. - alpha).max(0.01)).clamp(0.05, 1.),
            fall,
        ]
    }
    /// What the compositor does to the desktop behind a pale glass before
    /// the tint goes over it: each colour channel `v`, from 0 to 1, becomes
    /// `amplitude * v.powf(exponent) + offset`.
    ///
    /// A thin tint cannot keep dark ink readable over a black desktop, so
    /// the darkest it lets through is lifted. It is lifted only as much as
    /// the tint leaves undone: under a thick tint this changes nothing. The
    /// exponent brings up detail in a dark desktop, which a tint would only
    /// bury.
    pub fn tone(self, alpha: f32) -> [f32; 3] {
        let open = (1. - alpha).max(0.01);
        let past = |from: f32, to: f32| ((from - alpha) / (from - to)).clamp(0., 1.);
        match self {
            // Dark ink reads at 4.5:1 on nothing darker than 0.48. The
            // white tint supplies part of it and the offset the rest.
            Self::LightLiquidGlass => {
                let lift = ((0.48 - 0.973 * alpha) / open).clamp(0., 1.);
                [1. - lift, 1. - 0.2 * past(0.49, 0.1), lift]
            }
            _ => [1., 1., 0.],
        }
    }
    pub fn is_glass(self) -> bool {
        self.spec().glass
    }
    /// Text and glyph colour on this material.
    pub fn ink(self) -> u32 {
        if self.spec().light {
            0x0a0a0d
        } else {
            0xf4f4f6
        }
    }
    /// Opacity of the tint. More intensity shows more of the desktop, more
    /// frost shows less, and neither takes a glass below its floor.
    pub fn tint_alpha(self, intensity: f32, frost: f32) -> f32 {
        let s = self.spec();
        if !s.glass {
            return 1.;
        }
        let base = s.tint.0 + (s.tint.1 - s.tint.0) * intensity.clamp(0., 1.).powf(s.curve);
        (base + (frost.clamp(0., 1.) - 0.3) * 0.22).clamp(s.floor, 0.92)
    }
    /// The colour the eye sees where this material covers `backdrop`: the
    /// backdrop as `dim` and `tone` leave it, under the tint.
    pub fn over(self, backdrop: u32, intensity: f32, frost: f32) -> u32 {
        use crate::accent::{dimmed, over, toned};
        let alpha = self.tint_alpha(intensity, frost);
        let seen = toned(dimmed(backdrop, self.dim(alpha)), self.tone(alpha));
        over(self.spec().top, seen, alpha as f64)
    }
    /// Contrast of the ink against the material over `backdrop`.
    pub fn ink_contrast(self, backdrop: u32, intensity: f32, frost: f32) -> f64 {
        crate::accent::contrast(self.ink(), self.over(backdrop, intensity, frost))
    }
    /// The surface the accent is measured against as text.
    pub fn accent_surface(self) -> u32 {
        match self {
            Self::PitchObsidian => 0x000000,
            Self::PureObsidian | Self::LiquidGlass | Self::DarkLiquidGlass => 0x0a0a0a,
            Self::Graphite => 0x101010,
            Self::LightLiquidGlass => 0xeeeef3,
        }
    }
}
impl Hue {
    pub fn rgb(self) -> u32 {
        [0x8b7af0, 0x8cbfff, 0xef91ab, 0xf0b44c, 0xf0f0f3][self as usize]
    }
}
impl DockIconSize {
    /// Resting icon edge in device-independent pixels.
    pub fn px(self) -> f32 {
        [46., 40., 54.][self as usize]
    }
}
impl DockSpacing {
    /// Gap between resting icons, before the dock is fitted to its window.
    pub fn gap(self) -> f32 {
        [12., 8., 17.][self as usize]
    }
}
impl HoverTint {
    /// Multiplier for the accent wash under hovered surfaces.
    pub fn strength(self) -> f32 {
        [1., 0.5, 1.7][self as usize]
    }
}
impl LaunchBounce {
    /// Height of a launch hop as a share of the lively one.
    pub fn strength(self) -> f32 {
        [1., 0.5, 0.][self as usize]
    }
}
impl PreviewSize {
    /// Long edge of a preview tile: one window, several, and the smallest a
    /// tile shrinks to before the strip scrolls.
    pub fn edges(self) -> (f32, f32, f32) {
        [(240., 184., 148.), (200., 160., 132.), (288., 216., 168.)][self as usize]
    }
}
impl ControlId {
    pub fn label(self) -> &'static str {
        [
            "Volume",
            "Output device",
            "Mic mute",
            "Brightness",
            "Dark mode",
            "Ethernet",
            "Media",
            "Wi-Fi",
            "Bluetooth",
            "Lock",
            "Display off",
        ][self as usize]
    }
    /// Whether Search has a row of its own for this control.
    pub fn searchable(self) -> bool {
        !matches!(self, Self::Media | Self::Lock | Self::DisplayOff)
    }
}
/// Where one control appears. The order of the list is the order shown.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Placement {
    pub id: ControlId,
    pub notch: bool,
    pub search: bool,
    pub drawer: bool,
}
pub fn default_controls() -> Vec<Placement> {
    use ControlId::*;
    [
        (Volume, true, true, true),
        (OutputDevice, true, false, true),
        (MicMute, true, true, false),
        (Brightness, true, true, true),
        (DarkMode, false, true, true),
        (Ethernet, false, true, false),
        (Media, true, false, false),
        (WiFi, false, true, true),
        (Bluetooth, false, true, true),
        (Lock, false, false, true),
        (DisplayOff, false, false, false),
    ]
    .map(|(id, notch, search, drawer)| Placement {
        id,
        notch,
        search: search && id.searchable(),
        drawer,
    })
    .into()
}

/// Material and glass settings of one surface, or of the shared look.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Look {
    /// Follow the shared look instead of the values below.
    pub inherit: bool,
    pub material: Material,
    pub glass_intensity: f32,
    pub border_sheen: f32,
    pub frost: f32,
    /// How much of the accent the sheet carries. Zero is neutral.
    pub accent_tint: f32,
    /// Colour of what shows through a glass: muted at zero, as it is at a
    /// third, vivid at one.
    pub vibrancy: f32,
    /// Depth of the shadow the surface casts. Zero casts none.
    pub shadow_depth: f32,
}
impl Default for Look {
    fn default() -> Self {
        Self {
            inherit: true,
            material: Material::default(),
            glass_intensity: 0.62,
            border_sheen: 0.45,
            frost: 0.3,
            accent_tint: 0.,
            vibrancy: 0.6,
            shadow_depth: 0.5,
        }
    }
}
impl Look {
    fn clamped(mut self) -> Self {
        let d = Self::default();
        for (v, or) in [
            (&mut self.glass_intensity, 0.5),
            (&mut self.border_sheen, 0.5),
            (&mut self.frost, 0.5),
            (&mut self.accent_tint, d.accent_tint),
            (&mut self.vibrancy, d.vibrancy),
            (&mut self.shadow_depth, d.shadow_depth),
        ] {
            *v = if v.is_finite() { v.clamp(0., 1.) } else { or }
        }
        self
    }
    /// Saturation the compositor gives the desktop behind a glass. One
    /// leaves its colours as they are.
    pub fn saturation(self) -> f32 {
        let v = self.vibrancy.clamp(0., 1.);
        // Glass carries the colour of what is behind it, a little richer
        // than it is, as Apple's does. The bottom of the slider still takes
        // all colour out of a dark glass and the top doubles it. Mirror in
        // shell.ts.
        match self.material {
            Material::LiquidGlass | Material::DarkLiquidGlass => 2. * v.powf(0.85),
            Material::LightLiquidGlass => 0.5 + 1.5 * v,
            _ => 1.,
        }
    }
    /// Blur added to the compositor's own, in pixels. Frost up to the
    /// default adds none.
    pub fn extra_blur(self) -> f32 {
        ((self.frost.clamp(0., 1.) - 0.3) / 0.7).max(0.) * 26.
    }
    /// Strength of the cast shadow. One at the default depth.
    pub fn shadow(self) -> f32 {
        self.shadow_depth.clamp(0., 1.) * 2.
    }
    /// Multiplier for rim light. One at the default sheen.
    pub fn sheen(self) -> f32 {
        0.35 + self.border_sheen * 1.4444
    }
    pub fn tint_alpha(self) -> f32 {
        self.material.tint_alpha(self.glass_intensity, self.frost)
    }
    /// What the compositor does to the brightness of the desktop behind
    /// this look: see `Material::tone`.
    pub fn tone(self) -> [f32; 3] {
        self.material.tone(self.tint_alpha())
    }
    /// How the compositor dims a bright desktop behind it: see
    /// `Material::dim`.
    pub fn dim(self) -> [f32; 2] {
        self.material.dim(self.tint_alpha())
    }
    /// The tint where the compositor cannot tone what shows through.
    pub fn plain_alpha(self) -> f32 {
        self.tint_alpha().max(self.material.spec().plain_floor)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SurfaceId {
    Dock,
    Notch,
    Search,
    Popups,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Looks {
    pub dock: Look,
    pub notch: Look,
    pub search: Look,
    pub popups: Look,
}
impl Default for Looks {
    fn default() -> Self {
        let shared = Look::default();
        Self {
            dock: shared,
            // The Notch matches Vellum's: a cut-out of the screen.
            notch: Look {
                inherit: false,
                material: Material::PitchObsidian,
                ..shared
            },
            search: shared,
            popups: shared,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum DockVisibility {
    Always,
    #[default]
    Smart,
    Edge,
}
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum NotchVisibility {
    #[default]
    Always,
    Edge,
    Activity,
}
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum CuePalette {
    #[default]
    Soft,
    Glass,
    Wood,
    Pulse,
    /// Recorded sounds embedded in the app. The other four are synthesized.
    Studio,
}
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum DictationGesture {
    #[default]
    DoubleTap,
    SingleTap,
    Hold,
}
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum SpeechProvider {
    #[default]
    Windows,
    ElevenLabs,
    OpenRouter,
}
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum HoverCurve {
    /// Move shared boundaries along a sine curve about the pointer.
    #[default]
    Dock,
    Linear,
    Smooth,
    Steep,
}
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Phrase {
    pub spoken: String,
    pub written: String,
}

/// Settings browses the factory vocabulary by category and written term.
/// Profiles still store individual spoken rules, including edits and deletions.
pub type BuiltInTerm = (&'static str, &'static [&'static str]);
pub const WORD_GROUPS: &[(&str, &[BuiltInTerm])] = include!("vocabulary.rs");

/// Factory entries are copied on first use. A saved empty list stays empty.
pub fn built_in_words() -> Vec<Phrase> {
    WORD_GROUPS
        .iter()
        .flat_map(|&(_, terms)| terms)
        .flat_map(|&(written, forms)| {
            forms.iter().map(move |&spoken| Phrase {
                spoken: spoken.into(),
                written: written.into(),
            })
        })
        .collect()
}

#[test]
fn built_in_terms_and_spoken_forms_have_one_owner() {
    use std::collections::HashSet;
    let mut categories = HashSet::new();
    let mut spellings = HashSet::new();
    let mut spoken = HashSet::new();
    for &(category, terms) in WORD_GROUPS {
        assert!(!terms.is_empty() && categories.insert(category));
        for &(word, forms) in terms {
            assert!(!forms.is_empty() && spellings.insert(word), "{word}");
            for form in forms {
                assert!(spoken.insert(form.to_lowercase()), "{form}");
            }
        }
    }
    let mut words = built_in_words();
    assert_eq!(words.len(), spoken.len());
    words.retain(|p| p.written != "ChatGPT" && p.spoken != "11 labs");
    let saved = serde_json::to_vec(&serde_json::json!({"built_in_words":words})).unwrap();
    assert_eq!(Preferences::restore(&saved).built_in_words, words);
}

#[test]
fn coding_hosts_use_exact_process_names_and_respect_exceptions() {
    let mut p = Preferences::default();
    for exe in [
        r"C:\Apps\T3 Code (Nightly).exe",
        "T3 Code.exe",
        "codex.exe",
        "ChatGPT.exe",
        "claude.exe",
        "Claude Code.exe",
        "OpenCode.exe",
        "kiro-cli.exe",
        "Cursor.exe",
        "cursor-agent.exe",
        "Orca.exe",
        "WindowsTerminal.exe",
        "Code - Insiders.exe",
        "Windsurf.exe",
        "Antigravity.exe",
    ] {
        assert_eq!(p.writing_style(exe), CleanupStyle::Code, "{exe}");
    }
    assert_eq!(p.writing_style("chatgpt-notes.exe"), p.voice_cleanup_style);
    p.default_style_apps.push("chatgpt".into());
    assert_eq!(p.writing_style("ChatGPT.exe"), p.voice_cleanup_style);
    p.automatic_styles = false;
    assert_eq!(p.writing_style("claude.exe"), p.voice_cleanup_style);
}

#[test]
fn factory_words_and_automatic_styles_upgrade_without_replacing_overrides() {
    let p = Preferences::restore(
        &serde_json::to_vec(&serde_json::json!({"built_in_words":old_words()})).unwrap(),
    );
    assert!(p.built_in_words.len() > 450);
    assert_eq!(p.writing_style("Code.exe"), CleanupStyle::Code);
    assert_eq!(p.writing_style("Slack.exe"), CleanupStyle::Concise);
    assert_eq!(p.writing_style("Unknown.exe"), p.voice_cleanup_style);
    let mut old = old_words();
    old.remove(1);
    let custom=Preferences::restore(&serde_json::to_vec(&serde_json::json!({"built_in_words":old,"default_style_apps":["slack"],"app_writing_styles":[{"app":"code","style":"Email"}]})).unwrap());
    assert_eq!(custom.built_in_words, old);
    assert_eq!(
        custom.writing_style("slack.exe"),
        custom.voice_cleanup_style
    );
    assert_eq!(custom.writing_style("code"), CleanupStyle::Email);
}

fn old_words() -> Vec<Phrase> {
    [
        ("11 labs", "ElevenLabs"),
        ("eleven labs", "ElevenLabs"),
        ("11labs", "ElevenLabs"),
        ("elevenlabs", "ElevenLabs"),
        ("open router", "OpenRouter"),
        ("openrouter", "OpenRouter"),
        ("deep gram", "Deepgram"),
        ("open ai", "OpenAI"),
        ("chat gpt", "ChatGPT"),
        ("chat g p t", "ChatGPT"),
        ("git hub", "GitHub"),
        ("git lab", "GitLab"),
        ("mac os", "macOS"),
        ("vs code", "VS Code"),
        ("t 3 code", "T3 Code"),
        ("t three code", "T3 Code"),
        ("type script", "TypeScript"),
        ("java script", "JavaScript"),
        ("node js", "Node.js"),
        ("notch nook", "NotchNook"),
        ("wispr flow", "Wispr Flow"),
        ("super whisper", "Superwhisper"),
    ]
    .into_iter()
    .map(|(spoken, written)| Phrase {
        spoken: spoken.into(),
        written: written.into(),
    })
    .collect()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AppWritingStyle {
    pub app: String,
    pub style: CleanupStyle,
}

/// The Settings window as it first opens, and the smallest it is resized
/// to: the width its narrow layout still reads at.
pub const SETTINGS_SIZE: [u16; 2] = [1040, 820];
pub const SETTINGS_SMALLEST: [u16; 2] = [860, 600];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Preferences {
    pub check_updates: bool,
    pub settings_density: SettingsDensity,
    pub preview_layout: PreviewLayout,
    pub settings_theme: SettingsTheme,
    pub interface_style: InterfaceStyle,
    pub dither_strength: f32,
    pub glass_lens: f32,
    /// How far a glass rim splits its light into colour, nought to one.
    pub glass_dispersion: f32,
    /// Let the highlight on a glass sheet lean toward the pointer.
    pub glass_follow_light: bool,
    /// The print as older builds read it: `print_pattern`, or the nearest one
    /// they know.
    pub dither_pattern: DitherPattern,
    pub print_pattern: DitherPattern,
    pub view_change: ViewChange,
    /// Size of the text in the Settings window, as a percentage.
    pub settings_text: u8,
    /// Tell a screen reader what changed on the desktop surfaces.
    pub announce: bool,
    pub numerals: Numerals,
    /// Looks saved by name in Settings, at most `THEMES_MOST`.
    #[serde(deserialize_with = "known")]
    pub saved_themes: Vec<SavedTheme>,
    pub signal_mode: SignalMode,
    pub signal_color: SignalColor,
    pub signal_glow: f32,
    pub signal_response: SignalResponse,
    pub focus_tone: FocusTone,
    pub focus_edges: FocusEdges,
    pub focus_icons: FocusIcons,
    pub widget_icons: WidgetIcons,
    pub focus_desktop: bool,
    pub settings_icons: bool,
    /// Use the chosen accent for filled Settings icons. Previously saved outline mode takes priority.
    pub tint_settings_icons: bool,
    pub inset_sidebar: bool,
    /// The size the Settings window was last left at, in the units of its
    /// own layout: width, then height.
    pub settings_size: [u16; 2],
    pub show_shortcut_hints: bool,
    pub reduce_transparency: bool,
    pub follow_windows_motion: bool,
    pub follow_windows_transparency: bool,
    /// Thicker glass, firmer edges and brighter secondary text.
    pub increase_contrast: bool,
    /// How round tabs, buttons, chips and switches are, on every surface.
    pub corner_style: CornerStyle,
    /// Let the accent warm the neutral greys of the Settings window.
    pub window_tinting: bool,
    pub dock_visibility: DockVisibility,
    pub notch_visibility: NotchVisibility,
    /// Keep recording controls at the edge until the pointer returns.
    pub record_hover: bool,
    /// Empty uses the current Pictures folder, or the portable data folder.
    pub capture_folder: String,
    pub notch_width: u16,
    pub edge_ms: u16,
    pub edge_band: u8,
    pub edge_hide_ms: u16,
    pub notch_response: u16,
    pub notch_elasticity: u8,
    pub avatar_tempo: u16,
    pub hover_close_ms: u16,
    pub transcript_lines: u8,
    pub hover_ms: u16,
    /// Time to close 90% of a horizontal step. Zero locks to the pointer.
    pub dock_tracking_ms: u16,
    pub dock_reveal_ms: u16,
    pub dock_hide_ms: u16,
    pub hover_lift: u8,
    pub hover_curve: HoverCurve,
    pub bounce_count: u8,
    pub speech_provider: SpeechProvider,
    pub speech_speed: u16,
    pub speech_volume: u8,
    pub windows_voice: String,
    pub eleven_voice: String,
    pub eleven_model: String,
    pub router_voice: String,
    pub router_speech_model: String,
    pub sound_volume: u8,
    pub cue_palette: CuePalette,
    pub cue_capture: bool,
    pub cue_success: bool,
    /// Sounds for work that finishes while you look elsewhere.
    pub cue_agent_done: bool,
    pub cue_agent_failed: bool,
    pub cue_answer: bool,
    pub cue_report: bool,
    pub cue_timer: bool,
    /// What Ask did, could not do, or has to ask first.
    pub cue_acts: bool,
    pub dictation_gesture: DictationGesture,
    pub follow_focus: bool,
    pub reply_seconds: u8,
    pub deepgram_terms: bool,
    pub smooth_pauses: bool,
    pub waveform_gain: u16,
    pub show_word_count: bool,
    pub voice_cleanup_model: String,
    pub dictionary: Vec<Phrase>,
    pub built_in_words: Vec<Phrase>,
    #[serde(deserialize_with = "known")]
    pub app_writing_styles: Vec<AppWritingStyle>,
    pub automatic_styles: bool,
    pub concise_coding: bool,
    pub style_instructions: std::collections::BTreeMap<String, String>,
    pub default_style_apps: Vec<String>,
    pub circle_while_dictating: bool,
    pub indicator_intensity: u8,
    pub desktop_actions: bool,
    pub review_edits: bool,
    pub snippets: Vec<Phrase>,
    /// The shared look: material and the three surface sliders.
    pub material: Material,
    pub glass_intensity: f32,
    pub border_sheen: f32,
    pub frost: f32,
    pub accent_tint: f32,
    pub vibrancy: f32,
    pub shadow_depth: f32,
    /// Let each surface depart from the shared look.
    pub surface_overrides: bool,
    pub looks: Looks,
    pub accent: Accent,
    pub fades: bool,
    pub notch_peek: bool,
    #[serde(default = "enabled")]
    pub now_playing_side_ears: bool,
    #[serde(default = "enabled")]
    pub monitor_agents: bool,
    #[serde(default)]
    pub monitor_t3: bool,
    #[serde(default)]
    pub agent_approvals: bool,
    #[serde(default)]
    pub agent_ear_priority: AgentEarPriority,
    #[serde(default)]
    pub agent_attention_style: AgentAttentionStyle,
    #[serde(default)]
    pub connector_write_safety: ConnectorWriteSafety,
    #[serde(default, deserialize_with = "known")]
    pub connectors: Vec<ConnectorConfig>,
    #[serde(default = "enabled")]
    pub dock_agent_badges: bool,
    /// Name the step a working agent is on: a tool, a file's own name, never
    /// a command or a search.
    #[serde(default = "enabled")]
    pub agent_activity: bool,
    #[serde(default)]
    pub agent_rows: AgentRows,
    #[serde(default)]
    pub agent_attention_chime: bool,
    #[serde(default)]
    pub default_agent_harness: AgentHarness,
    #[serde(default)]
    pub default_agent_host: AgentHost,
    #[serde(default)]
    pub notch_trigger: NotchTrigger,
    #[serde(default)]
    pub hover_open_delay: HoverOpenDelay,
    #[serde(default)]
    pub notch_scale: NotchScale,
    #[serde(default)]
    pub default_expanded_tab: DefaultNotchTab,
    /// The first four tools among the favourites. Builds from before
    /// favourites read this, so it is kept in step with `hub_items`.
    pub hub_shortcuts: [HubAction; 4],
    /// The Hub's favourites in order, at most eight.
    #[serde(deserialize_with = "known")]
    pub hub_items: Vec<HubItem>,
    pub hub_prefer_shortcuts: bool,
    /// While something plays, show a compact player with the favourites
    /// instead of one replacing the other.
    pub hub_player_beside: bool,
    #[serde(default = "enabled")]
    pub icon_micro_animations: bool,
    pub icon_motion: IconMotion,
    #[serde(default)]
    pub animation_speed: AnimationSpeed,
    #[serde(default)]
    pub launcher_density: LauncherDensity,
    pub search_category: SearchCategory,
    pub search_layout: SearchLayout,
    /// Open Search as its field alone and grow once something is typed.
    pub search_compact: bool,
    pub search_type_labels: bool,
    pub search_file_details: bool,
    pub preview_width: u16,
    pub preview_icon_size: u8,
    pub preview_light: PreviewLight,
    pub preview_intensity: u8,
    pub preview_rows: PreviewRows,
    pub preview_paths: bool,
    pub preview_pictures: bool,
    pub keep_answers: bool,
    /// Keep each dictation's text, raw and cleaned, in Dictation history.
    pub keep_dictations: bool,
    /// Which dictations keep their recording, and for how long.
    pub dictation_audio: DictationAudio,
    pub dictation_audio_keep: KeepFor,
    pub answer_text_size: u8,
    pub answer_excerpts: bool,
    pub search_filters: bool,
    pub reduced_motion: bool,
    /// The level between Full and Reduced: lights step half as often,
    /// nothing bounces and nothing moves while idle. Never set together
    /// with `reduced_motion` or `follow_windows_motion`.
    pub balanced_motion: bool,
    pub dock_shape: DockShape,
    pub bottom_offset: f32,
    pub screen_edge: bool,
    pub magnification: f32,
    /// Neighbours on each side that rise with the hovered icon.
    pub hover_reach: u8,
    pub exit_smoothness: ExitSmoothness,
    /// Return time for the Custom smoothness, in milliseconds.
    pub return_ms: u16,
    /// The visualizer as older builds read it: `visualizer`, or the nearest
    /// one they know.
    pub voice_visual: VoiceVisual,
    pub visualizer: VoiceVisual,
    pub edge_light: EdgeLight,
    pub companion: Companion,
    pub animate_avatar: bool,
    pub show_suggested: bool,
    pub show_recent: bool,
    pub search_scope: SearchScopePreset,
    pub max_depth: u8,
    pub search_roots: Vec<PathBuf>,
    pub excluded_dirs: Vec<String>,
    pub everything: bool,
    #[serde(deserialize_with = "known")]
    pub controls: Vec<Placement>,
    pub dock_icon_size: DockIconSize,
    pub dock_spacing: DockSpacing,
    pub icon_style: IconStyle,
    pub running_indicator: RunningIndicator,
    pub dock_hover_light: DockHoverLight,
    pub dither_accent: DitherAccent,
    /// The Dock's instruments from left to right. The weather and the clock
    /// keep their own switches. The others show while they are listed.
    #[serde(deserialize_with = "known")]
    pub dock_widgets: Vec<WidgetKind>,
    /// Widgets in the Notch's Hub, beside the favourites.
    #[serde(deserialize_with = "known")]
    pub hub_widgets: Vec<WidgetKind>,
    /// Widgets on the desktop, under every window.
    #[serde(deserialize_with = "known")]
    pub desk_widgets: Vec<DeskWidget>,
    /// They stay where they are when dragged.
    pub desk_widgets_locked: bool,
    /// Put away for now, with every place kept.
    pub desk_widgets_hidden: bool,
    /// The face each kind wears, by its place in `WidgetKind::faces`. A kind
    /// that is not listed wears its first.
    #[serde(deserialize_with = "known_faces")]
    pub widget_faces: std::collections::BTreeMap<WidgetKind, u8>,
    /// Hours of focus to aim for in a week. Zero sets no aim.
    pub focus_goal_hours: u8,
    pub show_clock: bool,
    pub dock_details: bool,
    pub dock_widget_style: DockWidgetStyle,
    pub dock_widget_hover: DockWidgetHover,
    pub dock_widget_delay_ms: u16,
    pub notch_clock: bool,
    pub notch_date: bool,
    /// What the two weather switches come to, for the builds that read
    /// this alone. Kept in step with them.
    pub notch_weather: NotchWeather,
    /// The weather icon and the temperature, each on its own.
    pub notch_sky: bool,
    pub notch_temp: bool,
    /// The resting line from left to right.
    #[serde(deserialize_with = "known")]
    pub notch_order: Vec<NotchPart>,
    pub notch_timer: bool,
    #[serde(default)]
    pub dock_suite: DockSuiteIcons,
    #[serde(default = "enabled")]
    pub show_open_apps: bool,
    #[serde(default)]
    pub clock_format: ClockFormat,
    #[serde(default)]
    pub clock_position: ClockPosition,
    #[serde(default)]
    pub measurement_system: MeasurementSystem,
    #[serde(default)]
    pub temperature_unit: TemperatureUnit,
    #[serde(default = "enabled")]
    pub show_weather: bool,
    #[serde(default)]
    pub weather_location: String,
    pub weather_art: WeatherArt,
    /// The next hours along the foot of the weather card.
    pub weather_hours: bool,
    /// A Dock icon gives a little under a click.
    pub dock_press: bool,
    pub launch_bounce: LaunchBounce,
    pub window_previews: bool,
    pub preview_delay_ms: u16,
    pub preview_switch: PreviewSwitch,
    pub preview_private: bool,
    pub preview_size: PreviewSize,
    /// Independent of hover previews. The Windows shortcut stays native until opted in.
    pub switcher_enabled: bool,
    pub switcher_layout: SwitcherLayout,
    pub switcher_size: PreviewSize,
    pub switcher_scope: SwitcherScope,
    pub switcher_minimized: bool,
    pub switcher_grouped: bool,
    pub switcher_private: bool,
    pub switcher_delay_ms: u16,
    /// First lines of tray labels explicitly chosen in Settings. Windows
    /// remains in charge of the notification area and its hidden icons.
    pub tray_favorites: Vec<String>,
    pub tray_hidden: Vec<String>,
    /// Only filters explicitly assigned a shortcut. Empty slots preserve
    /// the numbers of the ones after them.
    pub files_filters: Vec<String>,
    pub notch_style: NotchStyle,
    pub notch_shoulder: NotchShoulder,
    pub hover_tint: HoverTint,
    pub preview_pane: bool,
    /// The displays that carry a Dock.
    pub dock_screens: Screens,
    /// The displays that carry a Top Notch.
    pub notch_screens: Screens,
    /// The display Search opens on. Never `All`: there is one Search.
    pub search_screen: Screens,
    /// Step out of the way of a full-screen app, display by display.
    pub hide_on_fullscreen: bool,
    /// Put the Windows taskbar away on every display while Sable runs.
    pub hide_windows_taskbar: bool,
    /// Sable told Windows to slide its taskbar away, and gives that back
    /// when the setting above is turned off.
    pub windows_taskbar_slid: bool,
    /// Hand folders that still reach File Explorer to the program Windows
    /// opens folders with. Off until someone asks for it.
    pub replace_explorer: bool,
    /// The Side Notch: a slim tab at a screen edge with a light for each
    /// agent and timer at work. The pointer opens it into a list of them.
    pub side_notch: bool,
    /// Sizes the tab and its expanded list independently of the top Notch.
    pub side_notch_scale: NotchScale,
    pub side_notch_edge: SideEdge,
    pub side_notch_show: SideShow,
    pub side_notch_view: SideView,
    pub side_notch_width: u16,
    pub side_notch_rows: u8,
    pub side_notch_hover: bool,
    pub side_notch_agents: bool,
    pub side_notch_excerpts: bool,
    /// Where along the edge the tab sits: 0 at the top, 1 at the bottom.
    pub side_notch_place: f32,
    /// Running timers have a light and a row of their own.
    pub side_notch_timers: bool,
    /// OpenRouter model slug used for Voice Dictation (STT).
    pub voice_stt_model: String,
    /// OpenRouter model slug used for Voice Ask & Web Search.
    pub voice_ask_model: String,
    /// Independent, image-capable model for an explicitly selected area.
    pub voice_vision_model: String,
    /// When cloud Ask may search the web or start a research run.
    pub voice_web_access: WebAccess,
    /// OpenRouter model that searches, weighs sources and writes research reports.
    pub voice_research_model: String,
    /// Whether the Ask model may choose what Sable does on this PC, where the
    /// words alone do not say it.
    pub ask_model_acts: Consent,
    /// Whether it may read and work the controls inside other apps.
    pub ask_inside_apps: Consent,
    /// Send Ask's questions only to hosts that keep nothing of them.
    pub ask_private_hosts: bool,
    /// Ask may do things on this PC: open and close apps, work the volume and
    /// the music, change settings. `desktop_actions` is what it was called.
    pub ask_acts: bool,
    /// Look up a song by its name at Apple when none on this PC fits. The
    /// name is sent.
    pub ask_song_search: bool,
    /// Speak assistant replies aloud via Windows SpeechSynthesizer.
    pub voice_speak_replies: bool,
    /// Whether dictated text pastes into the focused app or copies to clipboard only.
    pub voice_insert_mode: InsertBehavior,
    /// Main dictation style, before app-specific choices.
    pub voice_cleanup_style: CleanupStyle,
    /// In Cloud mode, send a Default dictation to the cleanup model to have
    /// false starts, restarts and repeated points taken out.
    pub voice_polish: bool,
    pub cleanup_strength: CleanupStrength,
    /// Lay out a spoken list ("first, second, third") as one.
    pub spoken_lists: bool,
    /// Show the native live dictation preview card directly beneath the Active Notch.
    pub voice_live_preview: bool,
    #[serde(default)]
    pub voice_mode: VoiceMode,
    #[serde(default)]
    pub local_stt_engine: LocalSttEngine,
    #[serde(default)]
    pub local_whisper_model: LocalWhisperModel,
    #[serde(default = "stt_url")]
    pub local_stt_url: String,
    #[serde(default = "stt_model")]
    pub local_stt_model: String,
    #[serde(default)]
    pub local_llm_mode: LocalLlmMode,
    #[serde(default = "llm_url")]
    pub local_llm_url: String,
    #[serde(default = "llm_model")]
    pub local_llm_model: String,
    #[serde(default)]
    pub screen_context_mode: ScreenContextMode,
    #[serde(default = "enabled")]
    pub screen_context_ocr_fallback: bool,
    #[serde(default = "enabled")]
    pub screen_context_auto_style: bool,
    #[serde(default)]
    pub screen_context_excluded_apps: Vec<String>,
    /// Send up to 40 names of open apps and words of the dictionary with each
    /// take, to a cloud model that takes them.
    pub voice_send_names: bool,
    /// Live words from the voice key itself, where there is no Deepgram key.
    pub voice_live_router: bool,
    /// Global keyboard shortcuts (9 actions, canonical strings).
    pub hotkeys: HotkeyPrefs,
}
pub const DEFAULT_GLASS_LENS: f32 = 0.52;
pub const DEFAULT_GLASS_DISPERSION: f32 = 0.4;
/// The most looks a profile keeps under names of its own.
pub const THEMES_MOST: usize = 24;
/// A whole look under a name: what the theme gallery sets in one click.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct SavedTheme {
    pub name: String,
    pub interface_style: InterfaceStyle,
    pub material: Material,
    pub accent: Accent,
    pub accent_tint: f32,
    pub glass_intensity: f32,
    pub frost: f32,
    pub vibrancy: f32,
    pub border_sheen: f32,
    pub shadow_depth: f32,
    pub glass_lens: f32,
    pub glass_dispersion: f32,
    pub dither_strength: f32,
    pub dither_pattern: DitherPattern,
    /// The print it was saved with, where `dither_pattern` can only hold the
    /// nearest one an older build knows.
    pub print_pattern: Option<DitherPattern>,
    pub signal_color: SignalColor,
    pub corner_style: CornerStyle,
}
impl Default for SavedTheme {
    fn default() -> Self {
        let look = Look::default();
        Self {
            name: String::new(),
            interface_style: InterfaceStyle::Dither,
            material: look.material,
            accent: Accent::default(),
            accent_tint: look.accent_tint,
            glass_intensity: look.glass_intensity,
            frost: look.frost,
            vibrancy: look.vibrancy,
            border_sheen: look.border_sheen,
            shadow_depth: look.shadow_depth,
            glass_lens: DEFAULT_GLASS_LENS,
            glass_dispersion: DEFAULT_GLASS_DISPERSION,
            dither_strength: 0.65,
            dither_pattern: DitherPattern::Dots,
            print_pattern: None,
            signal_color: SignalColor::Spectrum,
            corner_style: CornerStyle::Rounded,
        }
    }
}
impl SavedTheme {
    /// Names are one line of at most 32 characters, unique whatever their
    /// case, and every number is inside its slider.
    fn tidy(themes: &mut Vec<Self>) {
        let unit = |v: &mut f32, or: f32| *v = if v.is_finite() { v.clamp(0., 1.) } else { or };
        let d = Self::default();
        let mut names = std::collections::HashSet::new();
        for t in themes.iter_mut() {
            t.name.retain(|c| !c.is_control());
            t.name = t.name.trim().chars().take(32).collect();
            t.name = t.name.trim_end().into();
            t.accent = t.accent.normalized();
            unit(&mut t.accent_tint, d.accent_tint);
            unit(&mut t.glass_intensity, d.glass_intensity);
            unit(&mut t.frost, d.frost);
            unit(&mut t.vibrancy, d.vibrancy);
            unit(&mut t.border_sheen, d.border_sheen);
            unit(&mut t.shadow_depth, d.shadow_depth);
            unit(&mut t.glass_lens, d.glass_lens);
            unit(&mut t.glass_dispersion, d.glass_dispersion);
            unit(&mut t.dither_strength, d.dither_strength);
            // A build that does not know the newer name leaves it out.
            let print = t.print_pattern.unwrap_or(t.dither_pattern);
            t.print_pattern = Some(print);
            t.dither_pattern = print.older();
        }
        themes.retain(|t| !t.name.is_empty() && names.insert(t.name.to_lowercase()));
        themes.truncate(THEMES_MOST);
    }
}
pub const DEFAULT_STT_MODEL: &str = "microsoft/mai-transcribe-2.5";
pub const DEFAULT_ASK_MODEL: &str = "deepseek/deepseek-v4.1-flash-1214";
pub const DEFAULT_RESEARCH_MODEL: &str = "google/gemini-4-hydrogen";

impl Default for Preferences {
    fn default() -> Self {
        let shared = Look::default();
        Self {
            material: shared.material,
            check_updates: true,
            settings_density: SettingsDensity::Regular,
            preview_layout: PreviewLayout::Automatic,
            settings_theme: SettingsTheme::Dark,
            interface_style: InterfaceStyle::Dither,
            dither_strength: 0.65,
            glass_lens: DEFAULT_GLASS_LENS,
            glass_dispersion: DEFAULT_GLASS_DISPERSION,
            glass_follow_light: true,
            dither_pattern: DitherPattern::Dots,
            print_pattern: DitherPattern::Dots,
            view_change: ViewChange::default(),
            settings_text: 100,
            announce: true,
            numerals: Numerals::Theme,
            saved_themes: vec![],
            signal_mode: SignalMode::Matrix,
            signal_color: SignalColor::Spectrum,
            signal_glow: 0.65,
            signal_response: SignalResponse::Balanced,
            focus_tone: FocusTone::Neutral,
            focus_edges: FocusEdges::Balanced,
            focus_icons: FocusIcons::Outline,
            widget_icons: WidgetIcons::Theme,
            focus_desktop: true,
            settings_icons: false,
            tint_settings_icons: false,
            inset_sidebar: false,
            settings_size: SETTINGS_SIZE,
            show_shortcut_hints: true,
            reduce_transparency: false,
            follow_windows_motion: true,
            follow_windows_transparency: true,
            increase_contrast: false,
            corner_style: CornerStyle::Rounded,
            window_tinting: false,
            glass_intensity: shared.glass_intensity,
            border_sheen: shared.border_sheen,
            frost: shared.frost,
            accent_tint: shared.accent_tint,
            vibrancy: shared.vibrancy,
            shadow_depth: shared.shadow_depth,
            surface_overrides: true,
            looks: Looks::default(),
            accent: Accent::default(),
            fades: true,
            dock_visibility: DockVisibility::Smart,
            notch_visibility: NotchVisibility::Always,
            record_hover: false,
            capture_folder: String::new(),
            notch_width: 164,
            edge_ms: 230,
            edge_band: 4,
            edge_hide_ms: 190,
            notch_response: 100,
            notch_elasticity: 45,
            avatar_tempo: 110,
            hover_close_ms: 360,
            transcript_lines: 4,
            hover_ms: 140,
            dock_tracking_ms: 0,
            dock_reveal_ms: 220,
            dock_hide_ms: 190,
            hover_lift: 0,
            hover_curve: HoverCurve::Dock,
            bounce_count: 2,
            speech_provider: SpeechProvider::Windows,
            speech_speed: 100,
            speech_volume: 65,
            windows_voice: String::new(),
            eleven_voice: "SAz9YHcvj6GT2YYXdXww".into(),
            eleven_model: "eleven_v4_turbo".into(),
            router_voice: "sarah".into(),
            router_speech_model: "elevenlabs/eleven-v4-turbo".into(),
            sound_volume: 22,
            cue_palette: CuePalette::Soft,
            cue_capture: true,
            cue_success: true,
            cue_agent_done: false,
            cue_agent_failed: false,
            cue_answer: false,
            cue_report: true,
            cue_timer: true,
            cue_acts: true,
            dictation_gesture: DictationGesture::DoubleTap,
            follow_focus: true,
            reply_seconds: 18,
            deepgram_terms: false,
            smooth_pauses: true,
            waveform_gain: 115,
            show_word_count: true,
            voice_cleanup_model: String::new(),
            dictionary: vec![],
            built_in_words: built_in_words(),
            app_writing_styles: Vec::new(),
            automatic_styles: true,
            concise_coding: false,
            style_instructions: Default::default(),
            default_style_apps: vec![],
            circle_while_dictating: true,
            indicator_intensity: 100,
            desktop_actions: true,
            review_edits: true,
            snippets: vec![],
            notch_peek: true,
            now_playing_side_ears: true,
            monitor_agents: true,
            monitor_t3: false,
            agent_approvals: false,
            agent_ear_priority: AgentEarPriority::AttentionFirst,
            agent_attention_style: AgentAttentionStyle::SoftTint,
            connector_write_safety: ConnectorWriteSafety::default(),
            connectors: Vec::new(),
            dock_agent_badges: true,
            agent_activity: true,
            agent_rows: AgentRows::Comfortable,
            agent_attention_chime: false,
            default_agent_harness: AgentHarness::Claude,
            default_agent_host: AgentHost::T3Code,
            notch_trigger: NotchTrigger::default(),
            hover_open_delay: HoverOpenDelay::default(),
            notch_scale: NotchScale::default(),
            default_expanded_tab: DefaultNotchTab::default(),
            hub_shortcuts: HubAction::DEFAULTS,
            hub_items: HubAction::DEFAULTS.map(HubItem::Action).into(),
            hub_player_beside: true,
            hub_prefer_shortcuts: false,
            icon_micro_animations: true,
            icon_motion: IconMotion::default(),
            animation_speed: AnimationSpeed::default(),
            launcher_density: LauncherDensity::default(),
            search_category: SearchCategory::All,
            search_layout: SearchLayout::Streamlined,
            search_compact: false,
            search_type_labels: true,
            search_file_details: true,
            preview_width: 390,
            preview_icon_size: 72,
            preview_light: PreviewLight::Icon,
            preview_intensity: 32,
            preview_rows: PreviewRows::Tinted,
            preview_paths: true,
            preview_pictures: true,
            keep_answers: true,
            keep_dictations: true,
            dictation_audio: DictationAudio::Off,
            // Never, until a time is chosen: a settings file an older Sable
            // rewrote without this key must not delete recordings at start.
            dictation_audio_keep: KeepFor::Forever,
            answer_text_size: 14,
            answer_excerpts: true,
            search_filters: true,
            reduced_motion: false,
            balanced_motion: false,
            dock_shape: DockShape::default(),
            bottom_offset: 4.,
            screen_edge: true,
            magnification: 0.68,
            hover_reach: 2,
            exit_smoothness: ExitSmoothness::Crisp,
            return_ms: 300,
            voice_visual: VoiceVisual::default(),
            visualizer: VoiceVisual::default(),
            edge_light: EdgeLight::default(),
            companion: Companion::default(),
            animate_avatar: true,
            show_suggested: true,
            show_recent: true,
            search_scope: SearchScopePreset::default(),
            max_depth: SearchScopePreset::default().default_depth(),
            search_roots: vec![],
            everything: false,
            excluded_dirs: [
                "node_modules",
                ".git",
                "target",
                "Windows",
                "ProgramData",
                "$Recycle.Bin",
                "AppData",
            ]
            .map(String::from)
            .into(),
            controls: default_controls(),
            dock_icon_size: DockIconSize::default(),
            dock_spacing: DockSpacing::default(),
            icon_style: IconStyle::default(),
            running_indicator: RunningIndicator::default(),
            dock_hover_light: DockHoverLight::default(),
            dither_accent: DitherAccent::default(),
            dock_widgets: vec![WidgetKind::Weather, WidgetKind::Clock],
            hub_widgets: vec![],
            desk_widgets: vec![],
            desk_widgets_locked: false,
            desk_widgets_hidden: false,
            widget_faces: Default::default(),
            focus_goal_hours: 0,
            show_clock: true,
            dock_details: true,
            dock_widget_style: DockWidgetStyle::Integrated,
            dock_widget_hover: DockWidgetHover::Detail,
            dock_widget_delay_ms: 240,
            notch_clock: false,
            notch_date: false,
            notch_weather: NotchWeather::Off,
            notch_sky: false,
            notch_temp: false,
            notch_order: NotchPart::DEFAULTS.into(),
            notch_timer: true,
            dock_suite: DockSuiteIcons::default(),
            show_open_apps: true,
            clock_format: ClockFormat::Hour12,
            clock_position: ClockPosition::Right,
            measurement_system: MeasurementSystem::Us,
            temperature_unit: TemperatureUnit::Fahrenheit,
            show_weather: true,
            weather_location: String::new(),
            weather_art: WeatherArt::default(),
            weather_hours: true,
            dock_press: true,
            launch_bounce: LaunchBounce::default(),
            window_previews: true,
            preview_delay_ms: 480,
            preview_switch: PreviewSwitch::default(),
            preview_private: false,
            preview_size: PreviewSize::default(),
            switcher_enabled: false,
            switcher_layout: SwitcherLayout::Grid,
            switcher_size: PreviewSize::Standard,
            switcher_scope: SwitcherScope::All,
            switcher_minimized: true,
            switcher_grouped: false,
            switcher_private: false,
            switcher_delay_ms: 120,
            tray_favorites: Vec::new(),
            tray_hidden: Vec::new(),
            files_filters: Vec::new(),
            notch_style: NotchStyle::default(),
            notch_shoulder: NotchShoulder::default(),
            hover_tint: HoverTint::default(),
            preview_pane: true,
            dock_screens: Screens::All,
            notch_screens: Screens::Primary,
            search_screen: Screens::Active,
            hide_on_fullscreen: true,
            hide_windows_taskbar: true,
            windows_taskbar_slid: false,
            replace_explorer: false,
            side_notch: true,
            side_notch_scale: NotchScale::default(),
            side_notch_edge: SideEdge::Left,
            side_notch_show: SideShow::Always,
            side_notch_view: SideView::Live,
            side_notch_width: 280,
            side_notch_rows: 6,
            side_notch_hover: true,
            side_notch_agents: true,
            side_notch_excerpts: true,
            side_notch_place: 0.5,
            side_notch_timers: true,
            voice_stt_model: DEFAULT_STT_MODEL.into(),
            voice_ask_model: DEFAULT_ASK_MODEL.into(),
            voice_vision_model: DEFAULT_ASK_MODEL.into(),
            voice_web_access: WebAccess::Automatic,
            voice_research_model: DEFAULT_RESEARCH_MODEL.into(),
            ask_model_acts: Consent::Unasked,
            ask_inside_apps: Consent::Unasked,
            ask_private_hosts: true,
            ask_acts: true,
            ask_song_search: true,
            voice_speak_replies: true,
            voice_insert_mode: InsertBehavior::Paste,
            voice_cleanup_style: CleanupStyle::Clean,
            voice_polish: true,
            cleanup_strength: CleanupStrength::default(),
            spoken_lists: true,
            voice_live_preview: true,
            voice_mode: VoiceMode::Cloud,
            local_stt_engine: LocalSttEngine::Whisper,
            local_whisper_model: LocalWhisperModel::BaseEn,
            local_stt_url: stt_url(),
            local_stt_model: stt_model(),
            local_llm_mode: LocalLlmMode::Off,
            local_llm_url: llm_url(),
            local_llm_model: llm_model(),
            screen_context_mode: ScreenContextMode::AppAndTerms,
            screen_context_ocr_fallback: true,
            screen_context_auto_style: true,
            screen_context_excluded_apps: Vec::new(),
            voice_send_names: true,
            // It costs money of its own, so it waits for the person.
            voice_live_router: false,
            hotkeys: HotkeyPrefs::default(),
        }
    }
}
/// Bring a state file written by an earlier build up to this one's names.
/// Values it already holds are kept.
/// Which of the settings that replaced an older one a file has.
struct Held {
    parts: bool,
    depth: bool,
    favourites: bool,
    visualizer: bool,
    print: bool,
    acts: bool,
}
fn migrate(state: &mut serde_json::Value) {
    use serde_json::{json, Value};
    let Some(map) = state.as_object_mut() else {
        return;
    };
    // Existing installations used one pair of durations for both edges.
    for (key, previous) in [
        ("dock_reveal_ms", "edge_ms"),
        ("dock_hide_ms", "edge_hide_ms"),
    ] {
        if let Some(old) = map.get(previous).cloned() {
            map.entry(key).or_insert(old);
        }
    }
    // Only upgrade an untouched factory list. Explicit removals and edits survive.
    if map
        .get("built_in_words")
        .and_then(Value::as_array)
        .is_some_and(|a| a.len() == 22)
        && map["built_in_words"] == json!(old_words())
    {
        map.remove("built_in_words");
    }
    // The accent was one of five named swatches.
    if !map.contains_key("accent") {
        if let Some(Ok(hue)) = map
            .get("hue")
            .map(|v| serde_json::from_value::<Hue>(v.clone()))
        {
            map.insert("accent".into(), json!(Accent::from_rgb(hue.rgb())));
        }
    }
    // Launch bounce was a switch.
    if let Some(Value::Bool(on)) = map.get("launch_bounce") {
        let style = if *on {
            LaunchBounce::Lively
        } else {
            LaunchBounce::Off
        };
        map.insert("launch_bounce".into(), json!(style));
    }
    // Quick controls were six switches in a fixed order.
    if !map.contains_key("controls") {
        if let Some(Ok(pinned)) = map
            .get("pinned")
            .map(|v| serde_json::from_value::<[bool; 6]>(v.clone()))
        {
            use ControlId::*;
            let old = [DarkMode, Volume, Ethernet, WiFi, Bluetooth, Brightness];
            let mut controls = default_controls();
            for c in &mut controls {
                if let Some(i) = old.iter().position(|id| *id == c.id) {
                    c.notch = pinned[i];
                    c.search = pinned[i];
                }
            }
            // Keep the order the switches were listed in.
            controls.sort_by_key(|c| old.iter().position(|id| *id == c.id).unwrap_or(old.len()));
            map.insert("controls".into(), json!(controls));
        }
    }
    // A display choice this build cannot read falls back to its default
    // and takes no other setting with it.
    for key in ["dock_screens", "notch_screens", "search_screen"] {
        if map
            .get(key)
            .is_some_and(|v| serde_json::from_value::<Screens>(v.clone()).is_err())
        {
            map.remove(key);
        }
    }
}
impl Preferences {
    pub fn effective_motion_reduction(&self, system: bool) -> bool {
        self.reduced_motion || (self.follow_windows_motion && system)
    }
    /// Steps a second for lights that step on their own with nothing else
    /// moving: thirty at Full, half that at Balanced.
    pub fn light_steps(&self) -> f64 {
        if self.balanced_motion {
            15.
        } else {
            30.
        }
    }
    /// The face a kind of widget wears, by its place in `WidgetKind::faces`.
    pub fn face(&self, kind: WidgetKind) -> usize {
        self.widget_faces.get(&kind).map_or(0, |&f| f.into())
    }
    /// The Dock's instruments that show, from left to right.
    pub fn dock_instruments(&self) -> impl Iterator<Item = WidgetKind> + '_ {
        self.dock_widgets.iter().copied().filter(|k| match k {
            WidgetKind::Weather => self.show_weather,
            WidgetKind::Clock => self.show_clock,
            _ => true,
        })
    }
    pub fn effective_transparency_reduction(&self, system: bool) -> bool {
        self.reduce_transparency || (self.follow_windows_transparency && system)
    }
    /// One reset patch for both the native export and Settings. Keep the
    /// user's visibility, screen, material, pins and top-edge timings.
    pub fn dock_motion_defaults() -> serde_json::Value {
        let p = Self::default();
        serde_json::json!({
            "dock_icon_size":p.dock_icon_size,"dock_spacing":p.dock_spacing,
            "magnification":p.magnification,"hover_lift":p.hover_lift,
            "hover_curve":p.hover_curve,"hover_reach":p.hover_reach,
            "hover_ms":p.hover_ms,"dock_tracking_ms":p.dock_tracking_ms,
            "exit_smoothness":p.exit_smoothness,"return_ms":p.return_ms,
            "dock_reveal_ms":p.dock_reveal_ms,"dock_hide_ms":p.dock_hide_ms,
            "launch_bounce":p.launch_bounce,"bounce_count":p.bounce_count,
            "preview_switch":p.preview_switch,"preview_delay_ms":p.preview_delay_ms
        })
    }

    /// Match the executable, never a document title, URL or substring.
    pub fn suggested_style(stem: &str) -> Option<CleanupStyle> {
        use CleanupStyle::*;
        Some(match stem {
            "code" | "code - insiders" | "cursor" | "windsurf" | "devenv" | "idea64"
            | "rustrover64" | "pycharm64" | "webstorm64" | "zed" | "sublime_text" | "notepad++"
            | "t3 code" | "t3code" | "t3-code" | "t3 code (nightly)" | "t3 code nightly"
            | "t3code-nightly" | "codex" | "codex cli" | "chatgpt" | "claude" | "claude code"
            | "claude-code" | "opencode" | "opencode desktop" | "opencode-cli" | "antigravity"
            | "kiro" | "kiro-cli" | "cursor-agent" | "cursor nightly" | "cursor - insiders"
            | "orca" | "t3" | "vscodium" | "codium" | "rider64" | "goland64" | "clion64"
            | "phpstorm64" | "datagrip64" | "wezterm" | "wt" | "alacritty" | "windowsterminal"
            | "powershell" | "pwsh" | "wezterm-gui" | "warp" | "androidstudio" | "studio64" => Code,
            "outlook" | "olk" | "thunderbird" | "hxoutlook" | "mailspring" | "mailbird" => Email,
            "teams" | "ms-teams" | "slack" | "zoom" | "mattermost" => Concise,
            "winword" | "powerpnt" | "soffice.bin" => Formal,
            "discord" | "discordcanary" | "whatsapp" | "telegram" | "signal" | "messenger" => {
                Casual
            }
            "obsidian" | "onenote" | "notion" | "logseq" | "evernote" | "onenoteim" => Notes,
            _ => return None,
        })
    }
    pub fn instructions(&self, style: CleanupStyle) -> &str {
        self.style_instructions
            .get(style.label())
            .map_or("", |s| s.trim())
    }
    pub fn writing_style(&self, process: &str) -> CleanupStyle {
        let exe = process
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or("")
            .to_lowercase();
        let stem = exe.strip_suffix(".exe").unwrap_or(&exe);
        self.app_writing_styles
            .iter()
            .find(|r| r.app == stem)
            .map(|r| r.style)
            .or_else(|| {
                if self.automatic_styles && !self.default_style_apps.iter().any(|a| a == stem) {
                    Self::suggested_style(stem).map(|style| {
                        if self.concise_coding && style == CleanupStyle::Code {
                            CleanupStyle::ConciseCode
                        } else {
                            style
                        }
                    })
                } else {
                    None
                }
            })
            .unwrap_or(self.voice_cleanup_style)
    }

    /// Set the two weather switches from the one older choice.
    pub fn weather_parts(&mut self) {
        self.notch_sky = self.notch_weather != NotchWeather::Off;
        self.notch_temp = self.notch_weather == NotchWeather::Temperature;
    }
    /// The older choice the two weather switches come to.
    pub fn weather_choice(&self) -> NotchWeather {
        match (self.notch_sky, self.notch_temp) {
            (false, false) => NotchWeather::Off,
            (true, false) => NotchWeather::Symbol,
            // An older build has no temperature without its icon.
            _ => NotchWeather::Temperature,
        }
    }

    /// What a session goes by while the user's own settings cannot be read.
    /// They may have turned any of these off, so nothing asks the network by
    /// itself, sends what was said away, keeps it, follows other programs or
    /// changes Windows.
    pub fn cautious() -> Self {
        Self {
            check_updates: false,
            show_weather: false,
            voice_mode: VoiceMode::Local,
            keep_answers: false,
            keep_dictations: false,
            monitor_agents: false,
            hide_windows_taskbar: false,
            ask_song_search: false,
            ..Self::default()
        }
    }
    pub fn restore(bytes: &[u8]) -> Self {
        let mut state: serde_json::Value = serde_json::from_slice(bytes).unwrap_or_default();
        migrate(&mut state);
        // On disk an older Sable sees Coding. A choice changed there to
        // another style always wins over the extra key left by this build.
        if let Some(extra) = state.get("concise_code").cloned() {
            // Older versions filter out instructions for unknown styles on
            // save. Keep this style's instructions with its other new data.
            if let Some(text) = extra.get("instructions").and_then(|v| v.as_str()) {
                if state["style_instructions"].is_null() {
                    state["style_instructions"] = serde_json::json!({});
                }
                if let Some(styles) = state["style_instructions"].as_object_mut() {
                    styles
                        .entry(CleanupStyle::ConciseCode.label())
                        .or_insert_with(|| text.into());
                }
            }
            if extra["main"] == true && state["voice_cleanup_style"] == "Code" {
                state["voice_cleanup_style"] = "ConciseCode".into();
            }
            if let Some(apps) = extra["apps"].as_array() {
                if let Some(rows) = state
                    .get_mut("app_writing_styles")
                    .and_then(|v| v.as_array_mut())
                {
                    for row in rows {
                        if row["style"] == "Code" && apps.contains(&row["app"]) {
                            row["style"] = "ConciseCode".into();
                        }
                    }
                }
            }
        }
        // Pre-style profiles used Sable. Only a genuinely new profile starts in Dither.
        if state
            .as_object()
            .is_some_and(|v| !v.is_empty() && !v.contains_key("interface_style"))
        {
            state["interface_style"] = "Sable".into();
        }
        let p = Self::deserialize(&state).unwrap_or_else(|_| {
            Self::keep_readable(&mut state);
            Self::deserialize(&state).unwrap_or_default()
        });
        let has = |key| state.get(key).is_some();
        p.normalize_with(Held {
            parts: has("notch_sky") || has("notch_temp"),
            depth: has("max_depth"),
            favourites: has("hub_items"),
            visualizer: has("visualizer"),
            print: has("print_pattern"),
            acts: has("ask_acts"),
        })
    }

    /// Drop each setting that cannot be read, such as a choice from a newer
    /// build, so that it alone returns to its default.
    fn keep_readable(state: &mut serde_json::Value) {
        match state.as_object_mut() {
            Some(map) => map.retain(|key, value| {
                let one = serde_json::Map::from_iter([(key.clone(), value.clone())]);
                Self::read(&serde_json::Value::Object(one)).is_ok()
            }),
            None => *state = serde_json::json!({}),
        }
    }

    /// Settings as JSON has them, none of them checked. Every caller reads
    /// them this way: each other source serde can read from is all of the
    /// reader once more, a hundred kilobytes and up.
    pub fn read(state: &serde_json::Value) -> serde_json::Result<Self> {
        Self::deserialize(state)
    }

    /// Normalize and clamp all fields in-place, matching `Preferences::restore`
    /// on a fully-populated struct without a JSON round-trip.
    pub fn normalize(mut self) -> Self {
        if self.built_in_words.len() == 22 && self.built_in_words == old_words() {
            self.built_in_words = built_in_words();
        }
        self.normalize_with(Held {
            parts: true,
            depth: true,
            favourites: true,
            visualizer: true,
            print: true,
            acts: true,
        })
    }

    fn normalize_with(mut self, held: Held) -> Self {
        let p = &mut self;
        // An older build changes the one choice it knows. When the two
        // disagree, its change is the newer one.
        if !held.visualizer || p.voice_visual != p.visualizer.older() {
            p.visualizer = p.voice_visual
        }
        p.voice_visual = p.visualizer.older();
        if !held.print || p.dither_pattern != p.print_pattern.older() {
            p.print_pattern = p.dither_pattern
        }
        p.dither_pattern = p.print_pattern.older();
        // Whoever had switched off what Ask does on this PC keeps it off,
        // whichever build the change was made in.
        if !held.acts || p.desktop_actions != p.ask_acts {
            p.ask_acts = p.desktop_actions
        }
        crate::widgets::tidy_dock(&mut p.dock_widgets);
        crate::widgets::tidy_hub(&mut p.hub_widgets);
        crate::widgets::tidy_faces(&mut p.widget_faces);
        DeskWidget::tidy(&mut p.desk_widgets);
        p.focus_goal_hours = p.focus_goal_hours.min(80);
        p.settings_text = p.settings_text.clamp(90, 140);
        // A file from before the two weather switches holds one choice.
        // An older build that kept the switches changes only that choice,
        // and then the two disagree: its change is the newer one.
        if !held.parts || p.notch_weather != p.weather_choice() {
            p.weather_parts()
        }
        p.notch_weather = p.weather_choice();
        p.notch_order = NotchPart::order(&p.notch_order).into();
        // Older profiles may only contain the scope. Preserve explicit limits, including zero.
        if !held.depth {
            p.max_depth = p.search_scope.default_depth();
        }
        for i in 0..p.hub_shortcuts.len() {
            if p.hub_shortcuts[..i].contains(&p.hub_shortcuts[i]) {
                if let Some(&spare) = HubAction::DEFAULTS
                    .iter()
                    .find(|a| !p.hub_shortcuts.contains(a))
                {
                    p.hub_shortcuts[i] = spare;
                }
            }
        }
        // A file from before favourites holds only the four shortcuts.
        if !held.favourites || p.hub_items.is_empty() {
            p.hub_items = p.hub_shortcuts.map(HubItem::Action).into()
        }
        HubItem::tidy(&mut p.hub_items);
        // The four shortcuts stay in step, for the builds that read them:
        // the first four tools among the favourites, then the usual ones.
        let mut tools: Vec<HubAction> = p.hub_items.iter().filter_map(HubItem::action).collect();
        for &spare in HubAction::DEFAULTS.iter().chain(HubAction::ALL) {
            if tools.len() < 4 && !tools.contains(&spare) {
                tools.push(spare)
            }
        }
        p.hub_shortcuts.copy_from_slice(&tools[..4]);
        let mut ids = std::collections::HashSet::new();
        p.connectors
            .retain(|c| c.valid() && ids.insert(c.id.clone()));
        let unit = |v: f32, or: f32| if v.is_finite() { v.clamp(0., 1.) } else { or };
        let d = Look::default();
        p.glass_intensity = unit(p.glass_intensity, d.glass_intensity);
        p.glass_lens = unit(p.glass_lens, DEFAULT_GLASS_LENS);
        p.glass_dispersion = unit(p.glass_dispersion, DEFAULT_GLASS_DISPERSION);
        SavedTheme::tidy(&mut p.saved_themes);
        p.signal_glow = unit(p.signal_glow, 0.65);
        p.dither_strength = unit(p.dither_strength, 0.65);
        p.border_sheen = unit(p.border_sheen, d.border_sheen);
        p.frost = unit(p.frost, d.frost);
        p.accent_tint = unit(p.accent_tint, d.accent_tint);
        p.vibrancy = unit(p.vibrancy, d.vibrancy);
        p.shadow_depth = unit(p.shadow_depth, d.shadow_depth);
        for look in [
            &mut p.looks.dock,
            &mut p.looks.notch,
            &mut p.looks.search,
            &mut p.looks.popups,
        ] {
            *look = look.clamped()
        }
        p.weather_location.retain(|c| !c.is_control());
        p.weather_location = p.weather_location.trim().chars().take(80).collect();
        p.accent = p.accent.normalized();
        p.bottom_offset = p.bottom_offset.clamp(0., 24.);
        p.magnification = p.magnification.clamp(0., 0.8);
        p.hover_reach = p.hover_reach.min(4);
        p.return_ms = p.return_ms.clamp(120, 900);
        p.notch_width = p.notch_width.clamp(92, 340);
        p.hover_ms = p.hover_ms.clamp(70, 500);
        p.dock_tracking_ms = p.dock_tracking_ms.min(100);
        p.dock_reveal_ms = p.dock_reveal_ms.clamp(90, 550);
        p.dock_hide_ms = p.dock_hide_ms.clamp(80, 680);
        p.hover_lift = p.hover_lift.min(85);
        p.indicator_intensity = p.indicator_intensity.clamp(10, 160);
        p.preview_width = p.preview_width.clamp(360, 490);
        p.preview_icon_size = p.preview_icon_size.clamp(48, 88);
        p.preview_intensity = p.preview_intensity.min(100);
        p.answer_text_size = p.answer_text_size.clamp(13, 18);
        p.default_style_apps
            .retain(|s| !s.is_empty() && s.len() <= 96);
        p.default_style_apps.truncate(256);
        p.style_instructions.retain(|name, text| {
            CleanupStyle::ALL
                .iter()
                .any(|s| s.label() == name && *s != CleanupStyle::Raw)
                && text.chars().count() <= 1200
                && !text.trim().is_empty()
        });
        p.bounce_count = p.bounce_count.clamp(1, 3);
        p.edge_ms = p.edge_ms.clamp(90, 550);
        p.edge_band = p.edge_band.clamp(1, 14);
        p.edge_hide_ms = p.edge_hide_ms.clamp(80, 680);
        p.notch_response = p.notch_response.clamp(55, 170);
        p.notch_elasticity = p.notch_elasticity.min(100);
        // One motion level at a time. Reduced and Windows come first.
        p.balanced_motion &= !p.reduced_motion && !p.follow_windows_motion;
        // The two largest scales are for the Side Notch only.
        if matches!(p.notch_scale, NotchScale::ExtraLarge | NotchScale::Max) {
            p.notch_scale = NotchScale::Wide;
        }
        p.side_notch_rows = p.side_notch_rows.clamp(2, 6);
        p.side_notch_width = p.side_notch_width.clamp(236, 396);
        p.side_notch_place = if p.side_notch_place.is_finite() {
            p.side_notch_place.clamp(0., 1.)
        } else {
            0.5
        };
        p.avatar_tempo = p.avatar_tempo.clamp(55, 170);
        p.hover_close_ms = p.hover_close_ms.clamp(100, 1500);
        p.dock_widget_delay_ms = p.dock_widget_delay_ms.min(1200);
        p.transcript_lines = p.transcript_lines.clamp(2, 4);
        p.speech_speed = p.speech_speed.clamp(70, 120);
        p.speech_volume = p.speech_volume.min(100);
        p.sound_volume = p.sound_volume.min(100);
        p.reply_seconds = p.reply_seconds.clamp(5, 60);
        p.waveform_gain = p.waveform_gain.clamp(40, 220);
        for mut rule in std::mem::take(&mut p.app_writing_styles) {
            let name = rule.app.trim().to_lowercase();
            let stem = name.strip_suffix(".exe").unwrap_or(&name).trim();
            if !stem.is_empty()
                && stem.len() <= 96
                && !stem.contains("..")
                && !stem.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|'])
                && !stem.contains(char::is_control)
                && !p.app_writing_styles.iter().any(|r| r.app == stem)
            {
                rule.app = stem.into();
                p.app_writing_styles.push(rule);
                if p.app_writing_styles.len() == 256 {
                    break;
                }
            }
        }
        for (list, limit) in [
            (&mut p.dictionary, 256),
            (&mut p.snippets, 256),
            (&mut p.built_in_words, 1024),
        ] {
            list.truncate(limit);
            list.retain(|item| {
                !item.spoken.trim().is_empty()
                    && item.spoken.len() <= 120
                    && !item.written.trim().is_empty()
                    && item.written.len() <= 4096
            });
        }
        p.preview_delay_ms = p.preview_delay_ms.clamp(150, 900);
        p.switcher_delay_ms = p.switcher_delay_ms.min(350);
        p.files_filters.truncate(9);
        for filter in &mut p.files_filters {
            if filter.encode_utf16().count() > 256
                || filter.contains(char::is_control)
                || filter.contains(['\u{2028}', '\u{2029}'])
            {
                filter.clear();
            } else if filter.trim().len() != filter.len() {
                *filter = filter.trim().to_owned();
            }
        }
        while p.files_filters.last().is_some_and(String::is_empty) {
            p.files_filters.pop();
        }
        // Keep a single preference per label. Hiding wins if a hand-edited
        // file puts the same app on both lists. Never store a status line.
        let mut labels = std::collections::HashSet::new();
        for list in [&mut p.tray_hidden, &mut p.tray_favorites] {
            let mut slots = 128;
            list.retain_mut(|s| {
                if slots == 0
                    || s.len() > 1024
                    || s.contains(char::is_control)
                    || s.contains(['\u{2028}', '\u{2029}'])
                {
                    return false;
                }
                let label = s.trim();
                if label.is_empty() || !labels.insert(label.to_lowercase()) {
                    return false;
                }
                if s.len() != label.len() {
                    *s = label.to_owned();
                }
                slots -= 1;
                true
            });
        }
        p.max_depth = p.max_depth.min(12);
        // One on a drive that is left alone now is not searched, and there
        // again once the drive is.
        p.search_roots.retain(|r| crate::files::whole(r));
        // Search is one window: "every display" means the one in use.
        if p.search_screen == Screens::All {
            p.search_screen = Screens::Active
        }
        // One row per control, each known one present, in the saved order.
        let mut seen = vec![];
        p.controls.retain(|c| {
            let fresh = !seen.contains(&c.id);
            seen.push(c.id);
            fresh
        });
        for c in default_controls() {
            if !seen.contains(&c.id) {
                p.controls.push(c)
            }
        }
        for c in &mut p.controls {
            c.search &= c.id.searchable()
        }
        let valid_model = |s: &str| {
            let t = s.trim();
            !t.is_empty()
                && t.len() <= 128
                && t.bytes()
                    .all(|b| b.is_ascii_graphic() && !b.is_ascii_whitespace())
        };
        if !valid_model(&p.voice_cleanup_model) {
            p.voice_cleanup_model.clear();
        }
        let defaults = Self::default();
        for (value, default) in [
            (&mut p.router_speech_model, defaults.router_speech_model),
            (&mut p.router_voice, defaults.router_voice),
            (&mut p.eleven_model, defaults.eleven_model),
            (&mut p.eleven_voice, defaults.eleven_voice),
        ] {
            if !valid_model(value) {
                *value = default;
            }
        }
        if !valid_model(&p.voice_stt_model) {
            p.voice_stt_model = DEFAULT_STT_MODEL.into()
        } else {
            p.voice_stt_model = p.voice_stt_model.trim().into()
        }
        p.voice_vision_model = if valid_model(&p.voice_vision_model) {
            p.voice_vision_model.trim().into()
        } else {
            DEFAULT_ASK_MODEL.into()
        };
        if !valid_model(&p.voice_ask_model) {
            p.voice_ask_model = DEFAULT_ASK_MODEL.into()
        } else {
            p.voice_ask_model = p.voice_ask_model.trim().into()
        }
        p.voice_research_model = if valid_model(&p.voice_research_model) {
            p.voice_research_model.trim().into()
        } else {
            DEFAULT_RESEARCH_MODEL.into()
        };
        for (url, fallback) in [
            (&mut p.local_stt_url, stt_url as fn() -> String),
            (&mut p.local_llm_url, llm_url),
        ] {
            *url = if loopback(url.trim()).is_some() {
                url.trim().trim_end_matches('/').into()
            } else {
                fallback()
            };
        }
        for (model, fallback) in [
            (&mut p.local_stt_model, stt_model as fn() -> String),
            (&mut p.local_llm_model, llm_model),
        ] {
            *model = if valid_model(model) && model.trim().len() <= 96 {
                model.trim().into()
            } else {
                fallback()
            };
        }
        for name in std::mem::take(&mut p.screen_context_excluded_apps) {
            let name = name.trim().to_lowercase();
            let stem = name.strip_suffix(".exe").unwrap_or(&name).trim();
            if !stem.is_empty()
                && stem.len() <= 96
                && !stem.contains("..")
                && !stem.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|'])
                && !stem.contains(char::is_control)
                && !p.screen_context_excluded_apps.iter().any(|n| n == stem)
            {
                p.screen_context_excluded_apps.push(stem.into());
                if p.screen_context_excluded_apps.len() == 32 {
                    break;
                }
            }
        }
        p.hotkeys = p.hotkeys.sanitized();
        self
    }
    pub fn merge(&self, bytes: &[u8]) -> Vec<u8> {
        let mut state: serde_json::Value =
            serde_json::from_slice(bytes).unwrap_or_else(|_| serde_json::json!({}));
        if !state.is_object() {
            state = serde_json::json!({})
        }
        let map = state.as_object_mut().unwrap();
        // Names this build has replaced.
        map.remove("hue");
        map.remove("pinned");
        let mut new = serde_json::to_value(self).unwrap();
        let main = self.voice_cleanup_style == CleanupStyle::ConciseCode;
        if main {
            new["voice_cleanup_style"] = "Code".into();
        }
        let mut apps = Vec::new();
        for row in new["app_writing_styles"].as_array_mut().unwrap() {
            if row["style"] == "ConciseCode" {
                apps.push(row["app"].clone());
                row["style"] = "Code".into();
            }
        }
        map.remove("concise_code");
        let instructions = new["style_instructions"]
            .as_object_mut()
            .unwrap()
            .remove(CleanupStyle::ConciseCode.label());
        if main || !apps.is_empty() || instructions.is_some() {
            new["concise_code"] =
                serde_json::json!({"main":main, "apps":apps, "instructions": instructions});
        }
        for (key, reads) in LISTS {
            let old = map.get(key).and_then(|v| v.as_array());
            if let Some((old, new)) = old.zip(new[key].as_array_mut()) {
                carry(old, new, reads)
            }
        }
        let faces = map.get("widget_faces").and_then(|v| v.as_object());
        for (kind, face) in faces.into_iter().flatten() {
            if !reads::<WidgetKind>(&kind.as_str().into()) {
                new["widget_faces"][kind] = face.clone()
            }
        }
        map.extend(new.as_object().unwrap().clone());
        serde_json::to_vec(&state).unwrap()
    }
    /// The shared look as one value.
    pub fn shared(&self) -> Look {
        Look {
            inherit: false,
            material: self.material,
            glass_intensity: self.glass_intensity,
            border_sheen: self.border_sheen,
            frost: self.frost,
            accent_tint: self.accent_tint,
            vibrancy: self.vibrancy,
            shadow_depth: self.shadow_depth,
        }
    }
    /// What a surface is drawn with: its own look when overrides are on and
    /// it has left the shared one, the shared look otherwise.
    pub fn look(&self, surface: SurfaceId) -> Look {
        let own = match surface {
            SurfaceId::Dock => self.looks.dock,
            SurfaceId::Notch => self.looks.notch,
            SurfaceId::Search => self.looks.search,
            SurfaceId::Popups => self.looks.popups,
        };
        let mut look = if self.surface_overrides && !own.inherit {
            Look {
                inherit: false,
                ..own.clamped()
            }
        } else {
            self.shared().clamped()
        };
        if self.reduce_transparency && look.material.is_glass() {
            look.material = Material::Graphite;
        }
        look
    }
    pub fn desktop_focus(&self) -> bool {
        self.interface_style == InterfaceStyle::Focus && self.focus_desktop
    }
    /// Desktop tool artwork is independent of app icons and Settings navigation.
    pub fn widget_finish(&self) -> FocusIcons {
        match self.widget_icons {
            WidgetIcons::Theme if self.desktop_focus() => self.focus_icons,
            WidgetIcons::Theme | WidgetIcons::Color => FocusIcons::Color,
            WidgetIcons::Accent => FocusIcons::Accent,
            WidgetIcons::Outline => FocusIcons::Outline,
        }
    }
    /// Whether large figures are drawn as lit points.
    pub fn matrix_numerals(&self) -> bool {
        match self.numerals {
            Numerals::Theme => self.dither() > 0.,
            Numerals::Standard => false,
            Numerals::Matrix => true,
        }
    }
    /// Whether the weather card carries the halftone scene.
    pub fn halftone_weather(&self) -> bool {
        match self.weather_art {
            WeatherArt::Theme => self.interface_style == InterfaceStyle::Dither,
            WeatherArt::Halftone => true,
            WeatherArt::Optical => false,
        }
    }
    pub fn dither(&self) -> f32 {
        if self.interface_style == InterfaceStyle::Dither && !self.increase_contrast {
            self.dither_strength
        } else {
            0.
        }
    }
    /// The desktop and the live previews use the same finish. Focus changes
    /// only the paint, so switching back restores even per-surface choices.
    pub fn material_spec(&self, material: Material) -> MaterialSpec {
        let mut spec = material.spec();
        if !self.desktop_focus() {
            return spec;
        }
        // Narrow the gap between the two ends of a solid. Keep the black
        // foot of Pitch at the display edge and leave glass opacity alone.
        let (top, bottom) = match material {
            Material::PitchObsidian => (0x030303, 0),
            Material::PureObsidian => (0x101010, 0x0c0c0c),
            Material::Graphite => (0x1b1b1b, 0x171717),
            Material::LightLiquidGlass => (0xf8f8f8, 0xf8f8f8),
            Material::LiquidGlass => (0x0c0c0c, 0x0c0c0c),
            Material::DarkLiquidGlass => (0x040404, 0x040404),
        };
        let tint = |color| match (self.focus_tone, spec.light) {
            (_, _) if color == 0 => 0,
            (FocusTone::Slate, false) => color + 0x000104,
            (FocusTone::Slate, true) => 0xf3f5fb,
            (FocusTone::Sand, false) => color + 0x040200,
            (FocusTone::Sand, true) => 0xfbf7ef,
            (FocusTone::Neutral, _) => color,
        };
        spec.top = tint(top);
        spec.bottom = tint(bottom);
        let edge = match self.focus_edges {
            FocusEdges::Soft => 0.42,
            FocusEdges::Balanced => 0.68,
            FocusEdges::Crisp => 1.,
        };
        spec.rim = (spec.rim.0 * edge, spec.rim.1 * edge);
        spec.specular *= 0.5 * edge;
        spec
    }
    /// Whether any surface is drawn in glass, and so needs the compositor.
    pub fn any_glass(&self) -> bool {
        [
            SurfaceId::Dock,
            SurfaceId::Notch,
            SurfaceId::Search,
            SurfaceId::Popups,
        ]
        .iter()
        .any(|s| self.look(*s).material.is_glass())
    }
    /// The accent as text on a surface: the step that clears 4.5:1 there.
    pub fn accent_on(&self, surface: SurfaceId) -> u32 {
        self.accent
            .on(self.look(surface).material.accent_surface())
            .1
    }
    /// Controls shown in one place, in order.
    pub fn placed(&self, place: fn(&Placement) -> bool) -> Vec<ControlId> {
        self.controls
            .iter()
            .filter(|c| place(c))
            .map(|c| c.id)
            .collect()
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn sidebar_defaults_to_outline_and_keeps_saved_finishes() {
        for p in [
            Preferences::default(),
            Preferences::restore(b"{}"),
            Preferences::restore(br#"{"interface_style":"Sable"}"#),
        ] {
            assert!(!p.settings_icons);
            assert_eq!(p.focus_icons, FocusIcons::Outline);
            assert_eq!(p.widget_icons, WidgetIcons::Theme);
        }
        for tint in [false, true] {
            let saved = Preferences {
                settings_icons: true,
                tint_settings_icons: tint,
                focus_icons: FocusIcons::Accent,
                ..Default::default()
            };
            let loaded = Preferences::restore(&saved.merge(b"{}"));
            assert!(loaded.settings_icons);
            assert_eq!(loaded.tint_settings_icons, tint);
            assert_eq!(loaded.focus_icons, FocusIcons::Accent);
        }
    }
    #[test]
    fn saved_themes_stay_named_unique_and_in_range() {
        let named = |name: &str| SavedTheme {
            name: name.into(),
            ..Default::default()
        };
        let mut p = Preferences {
            saved_themes: vec![
                named("  Harbour\n  "),
                named("harbour"),
                named(" "),
                SavedTheme {
                    frost: f32::NAN,
                    glass_dispersion: 9.,
                    ..named("Tide")
                },
            ],
            ..Default::default()
        }
        .normalize();
        let names: Vec<_> = p.saved_themes.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names, ["Harbour", "Tide"]);
        assert_eq!(p.saved_themes[1].frost, SavedTheme::default().frost);
        assert_eq!(p.saved_themes[1].glass_dispersion, 1.);
        assert_eq!(Preferences::restore(&p.merge(b"{}")), p);
        p.saved_themes = (0..40).map(|i| named(&format!("Look {i}"))).collect();
        assert_eq!(p.normalize().saved_themes.len(), THEMES_MOST);
    }
    #[test]
    fn file_depth_defaults_only_apply_when_missing() {
        let fresh = Preferences::restore(b"{}");
        assert_eq!(
            (fresh.search_scope, fresh.max_depth),
            (SearchScopePreset::Quick, 6)
        );
        for scope in SearchScopePreset::ALL {
            let mut state = serde_json::json!({"search_scope":scope});
            let restore = |v: &serde_json::Value| {
                Preferences::restore(&serde_json::to_vec(v).unwrap()).max_depth
            };
            assert_eq!(restore(&state), scope.default_depth());
            for depth in [0u8, 2, 4, 6, 8, 10, 12, 13] {
                state["max_depth"] = depth.into();
                assert_eq!(restore(&state), depth.min(12));
            }
        }
    }
    #[test]
    fn reducing_transparency_preserves_glass_choices() {
        let mut p = Preferences {
            surface_overrides: false,
            material: Material::LightLiquidGlass,
            ..Default::default()
        };
        assert!(p.any_glass());
        assert!(p.effective_motion_reduction(true));
        assert!(p.effective_transparency_reduction(true));
        p.follow_windows_motion = false;
        p.follow_windows_transparency = false;
        assert!(!p.effective_motion_reduction(true));
        assert!(!p.effective_transparency_reduction(true));
        p.reduce_transparency = true;
        assert!(!p.any_glass());
        let mut restored = Preferences::restore(&serde_json::to_vec(&p).unwrap());
        assert!(!restored.any_glass());
        restored.reduce_transparency = false;
        assert_eq!(
            restored.look(SurfaceId::Dock).material,
            Material::LightLiquidGlass
        );
    }
    #[test]
    fn old_model_choices_survive_the_new_default_and_missing_image_field() {
        let mut value = serde_json::to_value(Preferences::default()).unwrap();
        value["voice_stt_model"] = "cohere/transcribe-2".into();
        value["voice_ask_model"] = "deepseek/deepseek-v4.1-flash".into();
        value["voice_cleanup_model"] = "other/writer".into();
        value["router_voice"] = "beth".into();
        value["router_speech_model"] = "speechify/simba-3.5".into();
        value.as_object_mut().unwrap().remove("voice_vision_model");
        value["hotkeys"].as_object_mut().unwrap().remove("circle");
        let p = Preferences::restore(&serde_json::to_vec(&value).unwrap());
        assert_eq!(p.voice_stt_model, "cohere/transcribe-2");
        assert_eq!(p.voice_ask_model, "deepseek/deepseek-v4.1-flash");
        assert_eq!(p.voice_cleanup_model, "other/writer");
        assert_eq!(p.router_voice, "beth");
        assert_eq!(p.router_speech_model, "speechify/simba-3.5");
        assert_eq!(p.voice_vision_model, DEFAULT_ASK_MODEL);
        assert_eq!(p.hotkeys.circle, "Ctrl+Shift+1");
        assert_eq!(Preferences::default().voice_stt_model, DEFAULT_STT_MODEL);
    }
    use super::*;
    #[test]
    fn concise_coding_keeps_explicit_choices_and_saves_legacy_values() {
        use CleanupStyle::*;
        let mut p = Preferences::restore(br#"{"voice_cleanup_style":"ConciseCode","concise_coding":true,
            "app_writing_styles":[{"app":"code","style":"Code"},{"app":"desk","style":"ConciseCode"}],
            "style_instructions":{"Concise coding":"Keep case."},"fades":false}"#);
        assert_eq!(p.writing_style("code.exe"), Code);
        assert_eq!(p.writing_style("t3code.exe"), ConciseCode);
        assert_eq!(p.writing_style("slack.exe"), Concise);
        assert_eq!(p.instructions(ConciseCode), "Keep case.");
        let saved = p.merge(b"{}");
        let old = Preferences::read(&serde_json::from_slice(&saved).unwrap()).unwrap();
        assert_eq!(old.voice_cleanup_style, Code);
        assert_eq!(old.writing_style("desk"), Code);
        assert!(old.instructions(ConciseCode).is_empty());
        assert!(!old.fades);
        assert_eq!(Preferences::restore(&saved), p);
        // Simulate the older build saving the legacy fields it understands.
        let mut legacy: serde_json::Value = serde_json::from_slice(&saved).unwrap();
        legacy["voice_cleanup_style"] = "Formal".into();
        legacy["style_instructions"]["Coding"] = "Keep symbols.".into();
        let back = Preferences::restore(&serde_json::to_vec(&legacy).unwrap());
        assert_eq!(back.voice_cleanup_style, Formal);
        assert_eq!(back.writing_style("desk"), ConciseCode);
        assert_eq!(back.instructions(ConciseCode), "Keep case.");
        assert_eq!(back.instructions(Code), "Keep symbols.");
        assert!(!back.fades);
        p.app_writing_styles.clear();
        p.voice_cleanup_style = Email;
        p.automatic_styles = false;
        assert_eq!(p.writing_style("codex"), Email);
        assert_eq!(Preferences::restore(&p.merge(&saved)), p);
    }

    #[test]
    fn writing_profiles_and_word_removal_survive_restore() {
        let defaults = Preferences::restore(b"{}");
        assert!(!defaults.built_in_words.is_empty() && defaults.review_edits);
        let p=Preferences::restore(br#"{"voice_cleanup_style":"Email","built_in_words":[],"review_edits":false,"app_writing_styles":[{"app":" Code.EXE ","style":"Code"},{"app":"code","style":"Casual"},{"app":"../x","style":"Raw"},{"app":"discord","style":"Casual"}]}"#);
        let p = Preferences::restore(&serde_json::to_vec(&p).unwrap());
        assert_eq!(p.app_writing_styles.len(), 2);
        assert_eq!(p.writing_style(r"C:\apps\CODE.exe"), CleanupStyle::Code);
        assert_eq!(p.writing_style("discord.exe"), CleanupStyle::Casual);
        assert_eq!(p.writing_style("decode.exe"), CleanupStyle::Email);
        assert!(p.built_in_words.is_empty() && !p.review_edits);
    }
    use serde_json::json;
    #[test]
    fn roundtrip() {
        let p = Preferences {
            material: Material::LightLiquidGlass,
            glass_intensity: 0.2,
            border_sheen: 0.9,
            frost: 0.75,
            surface_overrides: false,
            looks: Looks {
                dock: Look {
                    inherit: false,
                    material: Material::Graphite,
                    glass_intensity: 1.,
                    border_sheen: 0.,
                    frost: 0.,
                    accent_tint: 0.35,
                    vibrancy: 0.1,
                    shadow_depth: 0.8,
                },
                ..Default::default()
            },
            accent_tint: 0.25,
            vibrancy: 0.9,
            shadow_depth: 0.2,
            increase_contrast: true,
            corner_style: CornerStyle::Capsule,
            window_tinting: false,
            accent: Accent {
                hue: 162.,
                chroma: 0.1,
                lightness: 0.74,
            }
            .normalized(),
            fades: false,
            notch_peek: false,
            now_playing_side_ears: false,
            monitor_agents: false,
            agent_ear_priority: AgentEarPriority::AlwaysShow,
            agent_attention_style: AgentAttentionStyle::Quiet,
            connector_write_safety: ConnectorWriteSafety::ReadOnlyOnly,
            connectors: vec![ConnectorConfig {
                enabled: true,
                access: ConnectorAccess::ConfirmWrites,
                cached_tools: vec![ConnectorToolSummary {
                    name: "get_issue".into(),
                    description: "Find an issue".into(),
                    read_only: true,
                }],
                ..ConnectorPreset::GitHub.info().config
            }],
            dock_agent_badges: false,
            agent_attention_chime: true,
            default_agent_harness: AgentHarness::Codex,
            default_agent_host: AgentHost::WindowsTerminal,
            notch_trigger: NotchTrigger::ClickOnly,
            hover_open_delay: HoverOpenDelay::Deliberate,
            notch_scale: NotchScale::Expansive,
            default_expanded_tab: DefaultNotchTab::RememberLast,
            icon_micro_animations: false,
            animation_speed: AnimationSpeed::Fluid,
            launcher_density: LauncherDensity::Compact,
            reduced_motion: true,
            dock_shape: DockShape::Pill,
            bottom_offset: 0.,
            screen_edge: false,
            magnification: 0.2,
            hover_reach: 3,
            exit_smoothness: ExitSmoothness::Custom,
            return_ms: 640,
            voice_visual: VoiceVisual::Halftone,
            visualizer: VoiceVisual::Ripple,
            animate_avatar: false,
            show_suggested: false,
            show_recent: false,
            search_scope: SearchScopePreset::Deep,
            max_depth: 0,
            search_roots: vec!["C:/Projects".into()],
            excluded_dirs: vec!["tmp".into()],
            everything: true,
            controls: {
                let mut c = default_controls();
                c.reverse();
                c[0].drawer = true;
                c
            },
            dock_icon_size: DockIconSize::Large,
            dock_spacing: DockSpacing::Airy,
            icon_style: IconStyle::Monochrome,
            running_indicator: RunningIndicator::SubtleDot,
            show_clock: false,
            dock_suite: DockSuiteIcons::all(true),
            show_open_apps: false,
            clock_format: ClockFormat::Hour24,
            clock_position: ClockPosition::Left,
            measurement_system: MeasurementSystem::Metric,
            temperature_unit: TemperatureUnit::Celsius,
            show_weather: false,
            weather_location: "Tokyo".into(),
            launch_bounce: LaunchBounce::Subtle,
            window_previews: false,
            preview_delay_ms: 500,
            preview_switch: PreviewSwitch::Full,
            preview_private: true,
            preview_size: PreviewSize::Large,
            switcher_enabled: true,
            switcher_layout: SwitcherLayout::List,
            switcher_size: PreviewSize::Compact,
            switcher_scope: SwitcherScope::Display,
            switcher_minimized: false,
            switcher_private: true,
            switcher_delay_ms: 80,
            notch_style: NotchStyle::FloatingPill,
            hover_tint: HoverTint::Defined,
            preview_pane: false,
            dock_screens: Screens::Monitor {
                key: MonitorKey {
                    edid: "AUS27F9".into(),
                    path: r"\\?\DISPLAY#AUS27F9#b".into(),
                    name: "XG270HU".into(),
                },
            },
            notch_screens: Screens::All,
            search_screen: Screens::Primary,
            hide_on_fullscreen: false,
            replace_explorer: true,
            voice_stt_model: "mistralai/voxtral-mini-transcribe-3-0".into(),
            voice_ask_model: "google/gemini-2.5-flash".into(),
            voice_web_access: WebAccess::WhenAsked,
            voice_research_model: "openai/gpt-6.2-sol".into(),
            ask_model_acts: Consent::Allowed,
            ask_inside_apps: Consent::Refused,
            ask_private_hosts: false,
            ask_acts: false,
            desktop_actions: false,
            ask_song_search: false,
            cue_acts: false,
            voice_speak_replies: false,
            voice_insert_mode: InsertBehavior::CopyOnly,
            voice_cleanup_style: CleanupStyle::Concise,
            voice_live_preview: false,
            voice_mode: VoiceMode::Local,
            local_stt_engine: LocalSttEngine::LocalServer,
            local_whisper_model: LocalWhisperModel::LargeV3Turbo,
            local_stt_url: "https://localhost:8123/v1".into(),
            local_stt_model: "tiny".into(),
            local_llm_mode: LocalLlmMode::LocalServer,
            local_llm_url: "http://127.0.0.1:1234/v1".into(),
            local_llm_model: "llama:latest".into(),
            screen_context_mode: ScreenContextMode::FullSnippet,
            screen_context_ocr_fallback: false,
            screen_context_auto_style: false,
            screen_context_excluded_apps: vec!["notes".into()],
            voice_send_names: false,
            voice_live_router: true,
            hotkeys: HotkeyPrefs {
                dictate: "Alt+D".into(),
                ask: "RightCtrl".into(),
                ..HotkeyPrefs::default()
            },
            ..Default::default()
        };
        let bytes = p.merge(
            br#"{"usage":{},"dock_pins":[],"hue":"Rose","pinned":[true,true,true,true,true,true]}"#,
        );
        assert_eq!(Preferences::restore(&bytes), p);
        assert_eq!(Preferences::restore(b"{}"), Preferences::default());
        let saved = serde_json::from_slice::<serde_json::Value>(&bytes).unwrap();
        assert!(saved["dock_pins"].is_array());
        // Replaced names leave the file. The new ones are plain JSON.
        assert!(saved.get("hue").is_none() && saved.get("pinned").is_none());
        assert_eq!(saved["accent"]["hue"], 162.);
        assert_eq!(saved["looks"]["dock"]["material"], "Graphite");
        assert_eq!(saved["controls"][0]["id"], "DisplayOff");
    }
    /// Where each surface goes by default, how the choices are stored, and
    /// that Search never ends up on "every display".
    #[test]
    fn saved_filters_preserve_numbers_and_count_utf16_units() {
        let mut p = Preferences {
            files_filters: vec![
                "  kind:file  ".into(),
                "   ".into(),
                "a\nb".into(),
                "📎".repeat(128),
                "📎".repeat(129),
                "ext:jpg,png".into(),
            ],
            ..Preferences::default()
        };
        p.files_filters
            .extend(["".into(), "".into(), "".into(), "tenth".into()]);
        let p = p.normalize();
        assert_eq!(p.files_filters.len(), 6);
        assert_eq!(&p.files_filters[..3], ["kind:file", "", ""]);
        assert_eq!(p.files_filters[3], "📎".repeat(128));
        assert_eq!(&p.files_filters[4..], ["", "ext:jpg,png"]);
        let json = serde_json::to_vec(&p).unwrap();
        assert_eq!(Preferences::restore(&json).files_filters, p.files_filters);
    }

    #[test]
    fn tray_preferences_keep_order_and_never_save_duplicates_or_status_lines() {
        let mut p = Preferences {
            tray_favorites: vec![
                " Music ".into(),
                "MUSIC".into(),
                "tools".into(),
                "A\nB".into(),
            ],
            tray_hidden: vec![
                " Tools ".into(),
                "".into(),
                "A\u{2028}B".into(),
                "X".repeat(1025),
            ],
            ..Preferences::default()
        };
        p.tray_favorites.extend((1..=130).map(|n| n.to_string()));
        let p = p.normalize();
        assert_eq!(p.tray_hidden, ["Tools"]);
        assert_eq!(p.tray_favorites.len(), 128);
        assert_eq!(p.tray_favorites[0], "Music");
        assert_eq!(p.tray_favorites[127], "127");
    }

    #[test]
    fn window_switcher_preserves_windows_by_default_and_limits_the_wait() {
        let old = Preferences::restore(br#"{"preview_private":true}"#);
        assert!(!old.switcher_enabled);
        assert!(!old.switcher_grouped);
        assert!(old.tray_hidden.is_empty() && old.tray_favorites.is_empty());
        assert!(old.switcher_minimized);
        assert_eq!(old.switcher_delay_ms, 120);
        assert_eq!(old.switcher_layout, SwitcherLayout::Grid);
        assert_eq!(old.switcher_scope, SwitcherScope::All);
        let mut changed = Preferences::restore(
            br#"{"switcher_enabled":true,"switcher_layout":"Strip","switcher_delay_ms":65535}"#,
        );
        assert!(changed.switcher_enabled);
        assert_eq!(changed.switcher_layout, SwitcherLayout::Strip);
        assert_eq!(changed.switcher_delay_ms, 350);
        changed.switcher_delay_ms = 0;
        assert_eq!(Preferences::restore(&changed.merge(b"{}")), changed);
    }
    #[test]
    fn screens_defaults_and_coercion() {
        let d = Preferences::default();
        assert_eq!(d.dock_screens, Screens::All);
        assert_eq!(d.notch_screens, Screens::Primary);
        assert_eq!(d.search_screen, Screens::Active);
        assert!(d.hide_on_fullscreen);
        // A file from before these settings takes the defaults.
        let old = Preferences::restore(br#"{"fades":false,"dock_pins":[]}"#);
        assert!(!old.fades);
        assert_eq!(
            (&old.dock_screens, &old.notch_screens, &old.search_screen),
            (&Screens::All, &Screens::Primary, &Screens::Active)
        );
        assert!(old.hide_on_fullscreen);
        // Search set to All is read as Active. Dock and Notch keep All.
        let p = Preferences::restore(
            br#"{"search_screen":"All","dock_screens":"All","notch_screens":"All"}"#,
        );
        assert_eq!(p.search_screen, Screens::Active);
        assert_eq!(p.dock_screens, Screens::All);
        assert_eq!(p.notch_screens, Screens::All);
        // The stored shapes.
        assert_eq!(json!(Screens::Active), json!("Active"));
        let picked = Screens::Monitor {
            key: MonitorKey {
                edid: "ACR0A1F".into(),
                path: "p".into(),
                name: "ED273UR".into(),
            },
        };
        assert_eq!(
            json!(picked),
            json!({"Monitor":{"key":{"edid":"ACR0A1F","path":"p","name":"ED273UR"}}})
        );
        let p = Preferences::restore(
            br#"{"search_screen":{"Monitor":{"key":{"name":"XG270HU"}}},"hide_on_fullscreen":false}"#,
        );
        assert!(!p.hide_on_fullscreen);
        assert_eq!(
            p.search_screen,
            Screens::Monitor {
                key: MonitorKey {
                    name: "XG270HU".into(),
                    ..Default::default()
                }
            }
        );
        // A choice this build cannot read resets that one choice only.
        let p = Preferences::restore(
            br#"{"dock_screens":"Hologram","notch_screens":{"Monitor":7},"search_screen":3,
            "fades":false,"magnification":0.3}"#,
        );
        assert_eq!(
            (&p.dock_screens, &p.notch_screens, &p.search_screen),
            (&Screens::All, &Screens::Primary, &Screens::Active)
        );
        assert!(!p.fades && p.magnification == 0.3);
        // Which displays a choice names, with two connected.
        let keys = [
            MonitorKey {
                edid: "ACR0A1F".into(),
                path: "a".into(),
                name: "ED273UR".into(),
            },
            MonitorKey {
                edid: "AUS27F9".into(),
                path: "b".into(),
                name: "XG270HU".into(),
            },
        ];
        assert_eq!(Screens::All.shows(&keys, 0, 1), [true, true]);
        assert_eq!(Screens::Primary.shows(&keys, 0, 1), [true, false]);
        assert_eq!(Screens::Active.shows(&keys, 0, 1), [false, true]);
        let second = Screens::Monitor {
            key: keys[1].clone(),
        };
        assert_eq!(second.shows(&keys, 0, 0), [false, true]);
        // The picked display is unplugged: the main one stands in.
        assert_eq!(second.shows(&keys[..1], 0, 0), [true]);
        assert_eq!(second.pick(&keys[..1], 0, 0), 0);
        // Search: one display, and All means the one in use.
        assert_eq!(Screens::All.pick(&keys, 0, 1), 1);
        assert_eq!(Screens::Active.pick(&keys, 0, 1), 1);
        assert_eq!(Screens::Primary.pick(&keys, 0, 1), 0);
        assert_eq!(second.pick(&keys, 0, 0), 1);
        // No display at all, or a stale index, never reaches past the list.
        assert_eq!(Screens::Active.pick(&keys, 0, 9), 1);
        assert_eq!(Screens::All.shows(&[], 0, 0), Vec::<bool>::new());
    }
    /// A state file from before this build keeps every value it holds and
    /// takes the defaults for the rest.
    #[test]
    fn balanced_motion_is_a_level_of_its_own() {
        let p = Preferences::restore(br#"{"follow_windows_motion":false,"balanced_motion":true}"#);
        assert!(p.balanced_motion && !p.effective_motion_reduction(true));
        assert_eq!(
            (p.light_steps(), Preferences::default().light_steps()),
            (15., 30.)
        );
        // Reduced and Windows come first: Balanced never rides along.
        for other in [
            r#"{"balanced_motion":true,"follow_windows_motion":false,"reduced_motion":true}"#,
            r#"{"balanced_motion":true,"follow_windows_motion":true}"#,
            r#"{"balanced_motion":true}"#,
        ] {
            assert!(
                !Preferences::restore(other.as_bytes()).balanced_motion,
                "{other}"
            );
        }
    }

    #[test]
    fn hub_favourites_come_from_the_four_shortcuts_and_keep_them_in_step() {
        use HubAction::*;
        // A file from before favourites: its four shortcuts become them.
        let old =
            Preferences::restore(br#"{"hub_shortcuts":["Dictate","Search","Circle","Tray"]}"#);
        assert_eq!(
            old.hub_items,
            [Dictate, Search, Circle, Tray].map(HubItem::Action)
        );
        assert!(old.hub_player_beside);
        // Each favourite once, bad ones out, no more than fit, and the four
        // shortcuts follow the tools among them.
        let p = Preferences::restore(
            br#"{"hub_items":[{"Timer":15},{"Action":"Ask"},{"Pin":"shortcut:downloads"},
            {"Action":"Ask"},{"Timer":0},{"Pin":""},{"Control":"DarkMode"},{"Action":"Agents"}]}"#,
        );
        assert_eq!(
            p.hub_items,
            [
                HubItem::Timer(15),
                HubItem::Action(Ask),
                HubItem::Pin("shortcut:downloads".into()),
                HubItem::Control(ControlId::DarkMode),
                HubItem::Action(Agents),
            ]
        );
        assert_eq!(p.hub_shortcuts, [Ask, Agents, Search, Dictate]);
        let many: Vec<_> = (1..=12).map(HubItem::Timer).collect();
        let text = serde_json::to_vec(&serde_json::json!({ "hub_items": many })).unwrap();
        assert_eq!(Preferences::restore(&text).hub_items.len(), HubItem::MOST);
        // The Hub is never left with none.
        assert_eq!(
            Preferences::restore(br#"{"hub_items":[]}"#).hub_items,
            HubAction::DEFAULTS.map(HubItem::Action)
        );
        assert_eq!(Preferences::restore(&p.merge(b"{}")), p);
    }

    #[test]
    fn resting_notch_parts_keep_an_older_choice_and_any_order() {
        use NotchPart::*;
        let p = Preferences::default();
        assert!(!p.notch_sky && !p.notch_temp);
        assert_eq!(p.notch_order, NotchPart::DEFAULTS);
        // The one older choice becomes the two switches.
        for (old, sky, temp) in [
            ("Off", false, false),
            ("Symbol", true, false),
            ("Temperature", true, true),
        ] {
            let text = format!(r#"{{"notch_weather":"{old}"}}"#);
            let p = Preferences::restore(text.as_bytes());
            assert_eq!((p.notch_sky, p.notch_temp), (sky, temp), "{old}");
            assert_eq!(p.notch_order, NotchPart::DEFAULTS);
            assert_eq!(Preferences::restore(&p.merge(b"{}")), p);
        }
        // The temperature alone is kept, and reads as icon and
        // temperature to an older build.
        let alone = br#"{"notch_weather":"Temperature","notch_sky":false,"notch_temp":true}"#;
        let p = Preferences::restore(alone);
        assert!(!p.notch_sky && p.notch_temp);
        assert_eq!(p.notch_weather, NotchWeather::Temperature);
        assert_eq!(Preferences::restore(&p.merge(b"{}")), p);
        // An older build kept the switches and changed its one choice.
        for (old, sky, temp) in [("Off", false, false), ("Symbol", true, false)] {
            let text =
                format!(r#"{{"notch_weather":"{old}","notch_sky":false,"notch_temp":true}}"#);
            let p = Preferences::restore(text.as_bytes());
            assert_eq!((p.notch_sky, p.notch_temp), (sky, temp), "{old}");
            assert_eq!(p.notch_weather, p.weather_choice());
        }
        // Each part once, missing ones after, unknown ones left out.
        let p = Preferences::restore(
            br#"{"notch_order":["Temp","Clock","Temp","Moon","Sky"],"show_clock":false}"#,
        );
        assert_eq!(p.notch_order, [Temp, Clock, Sky, Date]);
        assert!(!p.show_clock);
        assert_eq!(
            Preferences::restore(br#"{"notch_order":7}"#).notch_order,
            NotchPart::DEFAULTS
        );
        assert_eq!(NotchPart::order(&[]), NotchPart::DEFAULTS);
    }

    #[test]
    fn side_notch_starts_on_the_left_and_keeps_its_place_on_the_edge() {
        let restored=Preferences::restore(br#"{"side_notch_rows":0,"side_notch_width":900,"side_notch_scale":"Max","notch_scale":"Max"}"#);
        assert_eq!(
            (restored.side_notch_rows, restored.side_notch_width),
            (2, 396)
        );
        assert_eq!(restored.side_notch_scale, NotchScale::Max);
        assert_eq!(restored.notch_scale, NotchScale::Wide);
        assert!(restored.side_notch_hover && restored.side_notch_agents);
        assert_eq!(restored.side_notch_view, SideView::Live);
        let p = Preferences::default();
        assert!(p.side_notch && p.side_notch_timers);
        assert_eq!(
            Preferences::restore(br#"{"notch_scale":"Large"}"#).side_notch_scale,
            NotchScale::Balanced
        );
        assert_eq!(
            (p.side_notch_edge, p.side_notch_show, p.side_notch_place),
            (SideEdge::Left, SideShow::Always, 0.5)
        );
        let p = Preferences::restore(
            br#"{"side_notch_edge":"Right","side_notch_scale":"Wide","side_notch_show":"Active","side_notch_place":7.5}"#,
        );
        assert_eq!(p.side_notch_scale, NotchScale::Wide);
        assert_eq!(p.notch_scale, NotchScale::Balanced);
        assert_eq!(
            (p.side_notch_edge, p.side_notch_show, p.side_notch_place),
            (SideEdge::Right, SideShow::Active, 1.)
        );
        assert_eq!(Preferences::restore(&p.merge(b"{}")), p);
    }

    #[test]
    fn notch_open_choices() {
        use HoverOpenDelay::*;
        for (delay, seconds) in [(Instant, 0.06), (Natural, 0.22), (Deliberate, 0.42)] {
            assert_eq!(
                NotchTrigger::HoverAndClick.hover_delay(delay),
                Some(seconds)
            );
            assert_eq!(NotchTrigger::ClickOnly.hover_delay(delay), None);
        }
        for last in 0..3 {
            assert_eq!(DefaultNotchTab::Controls.resolve(last), 2);
            assert_eq!(DefaultNotchTab::Shelf.resolve(last), 1);
            assert_eq!(DefaultNotchTab::RememberLast.resolve(last), last);
        }
    }
    #[test]
    fn local_voice_validation() {
        for url in [
            "http://localhost@remote",
            "http://127.0.0.1:0",
            "http://localhost.other",
            "file:///tmp",
            "https://localhost/../",
            "http://localhost:9\\x",
        ] {
            assert!(loopback(url).is_none());
        }
        let p=Preferences::restore(br#"{"local_stt_url":"http://remote","screen_context_excluded_apps":[" Notes.EXE ","notes","../bad"]}"#);
        assert_eq!(p.local_stt_url, stt_url());
        assert_eq!(p.screen_context_excluded_apps, ["notes"]);
    }
    #[test]
    fn earlier_state_files_load() {
        let old = Preferences::restore(
            br#"{"material":"Win11Acrylic","hue":"Amber","fades":false,"dock_shape":"Pill",
            "magnification":0.3,"exit_smoothness":"Crisp","launch_bounce":false,
            "pinned":[true,false,true,false,false,true],"notch_style":"FloatingPill",
            "dock_icon_size":"Large","usage":{"x":1},"dock_pins":[]}"#,
        );
        assert_eq!(old.material, Material::LiquidGlass);
        assert_eq!(old.voice_mode, VoiceMode::Cloud);
        assert_eq!(old.local_stt_engine, LocalSttEngine::Whisper);
        assert_eq!(old.local_whisper_model, LocalWhisperModel::BaseEn);
        assert_eq!(old.local_llm_mode, LocalLlmMode::Off);
        assert_eq!(old.screen_context_mode, ScreenContextMode::AppAndTerms);
        assert!(old.screen_context_ocr_fallback && old.screen_context_auto_style);
        assert_eq!(old.dock_shape, DockShape::Pill);
        assert_eq!(old.exit_smoothness, ExitSmoothness::Crisp);
        assert_eq!(old.launch_bounce, LaunchBounce::Off);
        assert_eq!(old.dock_icon_size, DockIconSize::Large);
        assert_eq!(old.notch_style, NotchStyle::FloatingPill);
        assert!(old.now_playing_side_ears);
        assert!(old.monitor_agents && old.dock_agent_badges && !old.agent_attention_chime);
        assert_eq!(old.agent_ear_priority, AgentEarPriority::AttentionFirst);
        assert_eq!(old.agent_attention_style, AgentAttentionStyle::SoftTint);
        let legacy_rail = Preferences::restore(br#"{"agent_attention_style":"AccentRail"}"#);
        assert_eq!(
            legacy_rail.agent_attention_style,
            AgentAttentionStyle::SoftTint
        );
        assert_eq!(
            old.connector_write_safety,
            ConnectorWriteSafety::ConfirmInNotch
        );
        assert!(old.connectors.is_empty());
        assert_eq!(old.default_agent_host, AgentHost::T3Code);
        assert_eq!(old.default_agent_harness, AgentHarness::Claude);
        assert_eq!(old.notch_trigger, NotchTrigger::default());
        assert_eq!(old.hover_open_delay, HoverOpenDelay::default());
        assert_eq!(old.notch_scale, NotchScale::default());
        assert_eq!(old.default_expanded_tab, DefaultNotchTab::default());
        assert!(old.icon_micro_animations);
        assert_eq!(old.animation_speed, AnimationSpeed::default());
        assert_eq!(old.launcher_density, LauncherDensity::default());
        assert!(!old.fades && old.magnification == 0.3);
        assert!(!old.replace_explorer);
        // Amber stays amber, now as a tone inside the pad's window.
        assert!((60. ..100.).contains(&old.accent.hue), "{}", old.accent.hue);
        assert_eq!(old.accent, old.accent.normalized());
        // The six switches become placements in their old order.
        let ids: Vec<_> = old.controls.iter().take(6).map(|c| c.id).collect();
        use ControlId::*;
        assert_eq!(
            ids,
            [DarkMode, Volume, Ethernet, WiFi, Bluetooth, Brightness]
        );
        let on = |id| old.controls.iter().find(|c| c.id == id).unwrap().notch;
        assert!(on(DarkMode) && !on(Volume) && on(Ethernet) && !on(WiFi) && on(Brightness));
        assert_eq!(old.controls.len(), ControlId::ALL.len());
        // New options take their defaults.
        let d = Preferences::default();
        assert_eq!(
            (old.hover_reach, old.return_ms, old.icon_style),
            (2, 300, IconStyle::Native)
        );
        assert!(old.window_previews && old.show_clock && old.preview_pane);
        assert_eq!(old.preview_switch, PreviewSwitch::Brief);
        assert_eq!(old.preview_switch.delay(320), 0.16);
        assert_eq!(old.preview_switch.delay(900), 0.18);
        assert_eq!(PreviewSwitch::Full.delay(900), 0.9);
        assert_eq!(PreviewSwitch::Instant.delay(150), 0.);
        assert!(old.show_open_apps && old.show_weather && old.weather_location.is_empty());
        assert!(!old.dock_suite.any_on());
        assert_eq!(old.clock_format, ClockFormat::Hour12);
        assert_eq!(old.clock_position, ClockPosition::Right);
        assert_eq!(old.measurement_system, MeasurementSystem::Us);
        assert_eq!(old.temperature_unit, TemperatureUnit::Fahrenheit);
        assert_eq!(
            (old.preview_delay_ms, old.preview_size),
            (480, PreviewSize::Standard)
        );
        assert_eq!(old.looks, d.looks);
        assert_eq!(old.look(SurfaceId::Notch).material, Material::PitchObsidian);
        assert_eq!(old.look(SurfaceId::Dock).material, Material::LiquidGlass);

        let was_on = Preferences::restore(br#"{"launch_bounce":true}"#);
        assert_eq!(was_on.launch_bounce, LaunchBounce::Lively);
        let untouched = Preferences::restore(br#"{"dock_shape":"Pill","magnification":0.3}"#);
        assert_eq!(untouched.accent, Accent::default());
        assert_eq!(untouched.controls, default_controls());
        // Bytes that are no settings at all are a new profile.
        for bad in ["", "{", "[1]", "null", r#""text""#] {
            assert_eq!(Preferences::restore(bad.as_bytes()), d)
        }
    }
    #[test]
    fn a_choice_that_cannot_be_read_resets_alone() {
        let kept = r#""dock_shape":"Pill","hover_ms":420,"screen_context_excluded_apps":["notes"],"voice_mode":"Local""#;
        let whole = Preferences::restore(format!("{{{kept}}}").as_bytes());
        assert_eq!(whole.voice_mode, VoiceMode::Local);
        for bad in [
            r#""notch_style":"Square""#,
            r#""material":"Chrome""#,
            r#""launch_bounce":"Wild""#,
            r#""icon_style":7"#,
            r#""voice_visual":"Tide""#,
            r#""hub_items":[{"Action":"Fly"}]"#,
            r#""accent":{"hue":"red"}"#,
        ] {
            let read = Preferences::restore(format!("{{{kept},{bad}}}").as_bytes());
            assert_eq!(read, whole, "{bad}");
        }
        // A saved look that cannot be read leaves the others in place.
        let looks = Preferences::restore(
            br#"{"saved_themes":[{"name":"A","dither_pattern":"Waves"},{"name":"B"},7]}"#,
        );
        assert_eq!(looks.saved_themes.len(), 1);
        assert_eq!(looks.saved_themes[0].name, "B");
        assert!(Preferences::restore(br#"{"saved_themes":null}"#)
            .saved_themes
            .is_empty());
    }
    /// Going back a version and forward again keeps what only the newer one
    /// knows, and one such entry takes no other with it.
    #[test]
    fn entries_of_a_newer_sable_outlive_a_save() {
        use serde_json::{json, Value};
        let theirs = json!({
            "hub_items": [{"Action": "Ask"}, {"Action": "Fly"}, {"Timer": 15}, {"Moon": 3}],
            "connectors": [
                {"id": "mine", "name": "Mine", "url": "https://example.com/mcp", "enabled": true},
                {"id": "newer", "name": "Newer", "url": "https://example.com/new", "scope": "all"}
            ],
            "controls": [
                {"id": "Lamp", "notch": true, "search": true, "drawer": true},
                {"id": "DarkMode", "notch": true, "search": false, "drawer": false}
            ],
            "dock_widgets": ["Clock", "Tides", "Weather"],
            "hub_widgets": ["Tides", "Calendar"],
            "desk_widgets": [
                {"id": 1, "kind": "Clock", "x": 0.5}, {"id": 2, "kind": "Tides", "x": 0.25}
            ],
            "notch_order": ["Tides", "Clock"],
            "saved_themes": [{"name": "Glow", "material": "Plasma"}, {"name": "Plain"}],
            "app_writing_styles": [{"app": "a", "style": "Verse"}, {"app": "b", "style": "Code"}],
            "widget_faces": {"Tides": 2, "Clock": 1}
        });
        // Every list of the preferences is one of these, but for those of
        // plain text or numbers and the four shortcuts, which follow the
        // favourites.
        let plain = [
            "settings_size",
            "built_in_words",
            "dictionary",
            "snippets",
            "default_style_apps",
            "search_roots",
            "excluded_dirs",
            "screen_context_excluded_apps",
            "hub_shortcuts",
            "tray_favorites",
            "tray_hidden",
            "files_filters",
        ];
        for (key, value) in serde_json::to_value(Preferences::default())
            .unwrap()
            .as_object()
            .unwrap()
        {
            let covered = plain.contains(&key.as_str()) || LISTS.iter().any(|list| list.0 == key);
            assert!(!value.is_array() || covered, "{key}")
        }
        let mut p = Preferences::restore(&serde_json::to_vec(&theirs).unwrap());
        let ask = HubItem::Action(HubAction::Ask);
        assert_eq!(p.hub_items, [ask.clone(), HubItem::Timer(15)]);
        assert_eq!(p.connectors.len(), 1);
        assert!(p.controls[0].id == ControlId::DarkMode && !p.controls[0].search);
        assert_eq!(p.widget_faces.get(&WidgetKind::Clock), Some(&1));
        assert_eq!((p.desk_widgets.len(), p.saved_themes.len()), (1, 1));
        assert_eq!(p.app_writing_styles.len(), 1);
        // The user goes on with this build, and changes most of it.
        p.hub_items = vec![HubItem::Timer(5), ask];
        p.connectors[0].enabled = false;
        p.controls[0].search = true;
        p.desk_widgets[0].x = 0.75;
        let mut saved = serde_json::to_vec(&theirs).unwrap();
        for _ in 0..2 {
            saved = p.merge(&saved);
        }
        assert_eq!(Preferences::restore(&saved), p);
        let now: Value = serde_json::from_slice(&saved).unwrap();
        assert_eq!(
            now["hub_items"],
            json!([{"Timer": 5}, {"Action": "Ask"}, {"Action": "Fly"}, {"Moon": 3}])
        );
        assert_eq!(now["connectors"][0]["enabled"], false);
        for (key, at) in [
            ("connectors", 1),
            ("controls", 0),
            ("dock_widgets", 1),
            ("hub_widgets", 0),
            ("notch_order", 0),
            ("saved_themes", 0),
            ("app_writing_styles", 0),
        ] {
            assert_eq!(now[key][at], theirs[key][at], "{key}")
        }
        let desk = now["desk_widgets"].as_array().unwrap();
        assert!(desk.len() == 2 && desk.contains(&theirs["desk_widgets"][1]));
        assert_eq!(now["widget_faces"], theirs["widget_faces"]);
        // A choice of this build for the same connector is the later one.
        let again = json!({"connectors": [{"id": "mine", "scope": "all"}]});
        let now = p.merge(&serde_json::to_vec(&again).unwrap());
        let now: Value = serde_json::from_slice(&now).unwrap();
        assert_eq!(now["connectors"].as_array().unwrap().len(), 1);
    }
    #[test]
    fn a_new_visualizer_leaves_a_name_older_builds_can_read() {
        use VoiceVisual::*;
        for &v in VoiceVisual::ALL {
            // What Settings posts reaches the file through `normalize`.
            let p = Preferences {
                visualizer: v,
                voice_visual: v.older(),
                ..Default::default()
            }
            .normalize();
            assert_eq!(p.visualizer, v);
            assert!([Aurora, Halftone, StudioBars].contains(&p.voice_visual));
            assert_eq!(Preferences::restore(&p.merge(b"{}")), p);
        }
        // A file from 0.6.0 has only the older name.
        let old = Preferences::restore(br#"{"voice_visual":"StudioBars"}"#);
        assert_eq!(old.visualizer, StudioBars);
        // That build kept the newer name and changed the one it knows.
        let back = Preferences::restore(br#"{"visualizer":"Ripple","voice_visual":"Aurora"}"#);
        assert_eq!(back.visualizer, Aurora);
    }
    #[test]
    fn a_new_print_leaves_a_name_older_builds_can_read() {
        use DitherPattern::*;
        for &v in DitherPattern::ALL {
            let mut p = Preferences {
                print_pattern: v,
                dither_pattern: v.older(),
                ..Default::default()
            };
            p.saved_themes.push(SavedTheme {
                name: "Mine".into(),
                print_pattern: Some(v),
                ..Default::default()
            });
            let p = p.normalize();
            assert_eq!(p.print_pattern, v);
            assert_eq!(p.saved_themes[0].print_pattern, Some(v));
            for old in [p.dither_pattern, p.saved_themes[0].dither_pattern] {
                assert!([Dots, Bayer, Lines, Weave].contains(&old))
            }
            assert_eq!(Preferences::restore(&p.merge(b"{}")), p);
        }
        // A file and a look from 0.7.0 have only the older name.
        let old = Preferences::restore(
            br#"{"dither_pattern":"Weave","saved_themes":[{"name":"A","dither_pattern":"Lines"}]}"#,
        );
        assert_eq!(old.print_pattern, Weave);
        assert_eq!(old.saved_themes[0].print_pattern, Some(Lines));
        // That build kept the newer name and changed the one it knows.
        let back = Preferences::restore(br#"{"print_pattern":"Glyphs","dither_pattern":"Lines"}"#);
        assert_eq!(back.print_pattern, Lines);
    }
    #[test]
    fn what_ask_may_do_stays_as_the_person_left_it() {
        let new = Preferences::default();
        assert!(new.ask_acts && new.ask_song_search && new.ask_private_hosts && new.cue_acts);
        // Nobody has been asked yet, and nothing takes that for a yes.
        assert_eq!(new.ask_model_acts, Consent::Unasked);
        assert_eq!(new.ask_inside_apps, Consent::Unasked);
        // A file from 0.8.0 has only the older name.
        assert!(!Preferences::restore(br#"{"desktop_actions":false}"#).ask_acts);
        assert!(Preferences::restore(br#"{"desktop_actions":true}"#).ask_acts);
        // That build kept the newer name and changed the one it knows.
        let back = Preferences::restore(br#"{"ask_acts":true,"desktop_actions":false}"#);
        assert!(!back.ask_acts && !back.desktop_actions);
        assert_eq!(Preferences::restore(&back.merge(b"{}")), back);
        // With settings nobody can read, no name is sent anywhere.
        assert!(!Preferences::cautious().ask_song_search);
    }
    #[test]
    fn numbers_are_clamped_and_controls_stay_whole() {
        let p = Preferences::restore(
            json!({"glass_intensity":7,"border_sheen":-2,"frost":1.5,"hover_reach":9,
                "return_ms":20,"preview_delay_ms":5000,"bottom_offset":90,"magnification":2,
                "accent":{"hue":-73,"chroma":4,"lightness":0.1},
                "looks":{"search":{"inherit":false,"material":"DarkLiquidGlass","frost":44}},
                "controls":[{"id":"Media","notch":true,"search":true,"drawer":true},
                    {"id":"Media","notch":false,"search":false,"drawer":false},
                    {"id":"Volume","notch":false,"search":true,"drawer":false}]})
            .to_string()
            .as_bytes(),
        );
        assert_eq!((p.glass_intensity, p.border_sheen, p.frost), (1., 0., 1.));
        assert_eq!(
            (p.hover_reach, p.return_ms, p.preview_delay_ms),
            (4, 120, 900)
        );
        assert_eq!((p.bottom_offset, p.magnification), (24., 0.8));
        assert_eq!(p.accent.hue, 287.);
        assert_eq!(p.looks.search.frost, 1.);
        assert_eq!(p.looks.search.border_sheen, 0.45);
        // The first Media row wins, Search drops it, and the rest are added.
        assert_eq!(p.controls.len(), ControlId::ALL.len());
        assert_eq!(p.controls[0].id, ControlId::Media);
        assert!(p.controls[0].notch && !p.controls[0].search && p.controls[0].drawer);
        assert_eq!(p.controls[1].id, ControlId::Volume);
        for id in ControlId::ALL {
            assert_eq!(p.controls.iter().filter(|c| c.id == *id).count(), 1)
        }
        for (size, px) in DockIconSize::ALL.iter().zip([46., 40., 54.]) {
            assert_eq!(size.px(), px)
        }
        assert!(DockSpacing::Tight.gap() < DockSpacing::Balanced.gap());
        assert!(HoverTint::Whisper.strength() < HoverTint::Defined.strength());
        assert_eq!(PreviewSize::Standard.edges(), (240., 184., 148.));
        assert!(LaunchBounce::Subtle.strength() < LaunchBounce::Lively.strength());
        assert_eq!(LaunchBounce::Off.strength(), 0.)
    }
    /// One shared look, and a surface leaves it only when overrides are on
    /// and that surface has stopped inheriting.
    #[test]
    fn per_surface_overrides() {
        use SurfaceId::*;
        let mut p = Preferences::default();
        // Out of the box: Pure Obsidian everywhere, Pitch on the Notch.
        assert_eq!(p.look(Dock).material, Material::PureObsidian);
        assert_eq!(p.look(Notch).material, Material::PitchObsidian);
        assert_eq!(p.look(Search).material, Material::PureObsidian);
        assert_eq!(p.look(Popups).material, Material::PureObsidian);
        assert!(!p.any_glass());
        p.material = Material::Graphite;
        p.border_sheen = 0.8;
        assert_eq!(p.look(Dock).material, Material::Graphite);
        assert_eq!(p.look(Search).border_sheen, 0.8);
        assert_eq!(p.look(Notch).material, Material::PitchObsidian);
        assert_eq!(p.look(Notch).border_sheen, 0.45);
        // Each surface overrides on its own.
        p.looks.dock = Look {
            inherit: false,
            material: Material::LightLiquidGlass,
            glass_intensity: 0.9,
            border_sheen: 0.1,
            frost: 0.6,
            ..Default::default()
        };
        p.looks.popups.material = Material::DarkLiquidGlass;
        assert_eq!(p.look(Dock), p.looks.dock);
        assert_eq!(p.look(Popups).material, Material::Graphite);
        assert_eq!(p.look(Search).material, Material::Graphite);
        assert!(p.any_glass());
        p.looks.popups.inherit = false;
        assert_eq!(p.look(Popups).material, Material::DarkLiquidGlass);
        // Turning overrides off returns every surface to the shared look
        // and keeps what each one had chosen.
        p.surface_overrides = false;
        for s in [Dock, Notch, Search, Popups] {
            assert_eq!(p.look(s), p.shared())
        }
        assert!(!p.any_glass());
        assert_eq!(p.looks.dock.material, Material::LightLiquidGlass);
        p.material = Material::LiquidGlass;
        assert!(p.any_glass());
        // The accent darkens only where the surface is pale.
        p.surface_overrides = true;
        let (light, dark) = (p.accent_on(Dock), p.accent_on(Notch));
        assert!(crate::accent::luminance(light) < crate::accent::luminance(dark));
        assert!(crate::accent::contrast(light, 0xeeeef3) >= 4.5);
        assert!(crate::accent::contrast(dark, 0x050506) >= 4.5);
    }
    #[test]
    fn six_materials() {
        assert_eq!(Material::ALL.len(), 6);
        let glass: Vec<_> = Material::ALL.iter().filter(|m| m.is_glass()).collect();
        assert_eq!(glass.len(), 3);
        for m in Material::ALL {
            let s = m.spec();
            assert!(!m.label().is_empty());
            assert!(s.rim.0 > s.rim.1 && s.rim.0 <= 1.);
            assert_eq!(s.light, *m == Material::LightLiquidGlass);
            // A solid ignores the glass sliders.
            if !s.glass {
                assert_eq!(m.tint_alpha(0., 0.), 1.);
                assert_eq!(m.tint_alpha(1., 1.), 1.);
                assert!(m.ink_contrast(0xffffff, 1., 0.) >= 10.);
                assert!(crate::accent::luminance(s.top) > crate::accent::luminance(s.bottom))
            }
            // The round trip through a state file keeps the name.
            let text = serde_json::to_string(m).unwrap();
            assert_eq!(serde_json::from_str::<Material>(&text).unwrap(), *m)
        }
        // Pitch is the darkest solid and Graphite the lightest.
        let top = |m: Material| crate::accent::luminance(m.spec().top);
        assert!(top(Material::PitchObsidian) < top(Material::PureObsidian));
        assert!(top(Material::PureObsidian) < top(Material::Graphite));
        assert_eq!(Material::PitchObsidian.spec().bottom, 0x000000);
        // The concept's numbers at the default sliders.
        let d = Look::default();
        for (m, alpha) in [
            (Material::LiquidGlass, 0.101),
            (Material::LightLiquidGlass, 0.333),
            (Material::DarkLiquidGlass, 0.455),
        ] {
            let a = m.tint_alpha(d.glass_intensity, d.frost);
            assert!((a - alpha).abs() < 0.01, "{m:?} {a}")
        }
        assert!((d.sheen() - 1.).abs() < 0.001);
    }
    /// Light Liquid Glass carries dark ink and the other two pale ink, and
    /// each reads whatever is behind the glass at every setting. The tint
    /// does a part of it. The compositor limits how dark or how bright the
    /// desktop may show through, and the two together carry it.
    #[test]
    fn glass_ink_reads_on_any_backdrop() {
        let light = Material::LightLiquidGlass;
        let dark = Material::DarkLiquidGlass;
        let clear = Material::LiquidGlass;
        assert_eq!(light.ink(), 0x0a0a0d);
        assert_eq!((dark.ink(), clear.ink()), (0xf4f4f6, 0xf4f4f6));
        let backdrops = [
            0x000000, 0xffffff, 0x808080, 0xff0000, 0x00ff00, 0x0000ff, 0xffff00, 0x17113d,
            0xf6f8fc, 0xf08a3c, 0x07060d, 0xfff3cf,
        ];
        for intensity in [0., 0.25, 0.62, 0.8, 0.9, 1.] {
            for frost in [0., 0.3, 1.] {
                for m in [light, dark, clear] {
                    let alpha = m.tint_alpha(intensity, frost);
                    let [amplitude, exponent, offset] = m.tone(alpha);
                    // A thick white tint leaves the desktop as it is, and a
                    // dark glass is dimmed and never toned. Otherwise the
                    // range is only ever narrowed.
                    if intensity == 0. || m != light {
                        assert_eq!([amplitude, exponent, offset], [1., 1., 0.], "{m:?}")
                    }
                    assert_eq!(m.dim(alpha) == [1., 0.], m == light);
                    assert!((0.3..=1.).contains(&amplitude) && (0.7..=1.).contains(&exponent));
                    assert!((0. ..=0.5).contains(&offset) && amplitude + offset <= 1.0001);
                }
                for backdrop in backdrops {
                    let ink = |m: Material| m.ink_contrast(backdrop, intensity, frost);
                    let (l, d, c) = (ink(light), ink(dark), ink(clear));
                    assert!(l >= 4.5, "light {backdrop:06x} {intensity} {frost} {l}");
                    assert!(d >= 4.5, "dark {backdrop:06x} {intensity} {frost} {d}");
                    assert!(c >= 4.5, "clear {backdrop:06x} {intensity} {frost} {c}");
                    // The wrong ink would fail on the same sheet.
                    assert!(
                        crate::accent::contrast(0xf4f4f6, light.over(backdrop, intensity, frost))
                            < l
                    )
                }
            }
        }
        // The worst case for dark ink is a black backdrop at full intensity
        // with no frost, and for pale ink a white one. Neither gives up much
        // more of the desktop than ink and its quiet second line need. Dark
        // glass goes further, to be smoke and not a second clear glass.
        let worst = (
            light.ink_contrast(0, 1., 0.),
            clear.ink_contrast(0xffffff, 1., 0.),
        );
        assert!(
            (4.5..5.).contains(&worst.0) && (4.5..6.).contains(&worst.1),
            "{worst:?}"
        );
        // Transparency now shows the desktop: at its top the tint is a
        // fifth of the sheet or less, where it was never under a half.
        let glass = Material::LiquidGlass;
        for (m, most) in [(glass, 0.03), (light, 0.13), (dark, 0.21)] {
            assert!(m.tint_alpha(1., 0.3) <= most, "{m:?}");
            // Where the compositor cannot tone, the old floor still stands.
            let look = Look {
                material: m,
                glass_intensity: 1.,
                ..Default::default()
            };
            assert!(look.plain_alpha() >= m.spec().plain_floor);
            assert!(look.plain_alpha() >= if m == glass { 0.35 } else { 0.55 });
        }
        // A dark desktop keeps its detail behind dark glass: a deep purple
        // comes through brighter than the flat tint used to leave it.
        let through = dark.over(0x380f38, 1., 0.1);
        assert!(through >> 16 > 0x20, "{through:06x}");
        // More intensity shows more desktop. More frost shows less.
        for m in [glass, light, dark] {
            assert!(m.tint_alpha(1., 0.3) <= m.tint_alpha(0., 0.3));
            assert!(m.tint_alpha(0.5, 1.) >= m.tint_alpha(0.5, 0.))
        }
    }
    /// The clear glass is clear wherever it may be: a dark or a middling
    /// desktop comes through nearly whole, only a bright one is dimmed, and
    /// a brighter place never ends up darker than its neighbour. Over any
    /// desktop the three glasses stand well apart.
    #[test]
    fn three_glasses_nobody_can_mix_up() {
        let (clear, dark, light) = (
            Material::LiquidGlass,
            Material::DarkLiquidGlass,
            Material::LightLiquidGlass,
        );
        let green = |c: u32| (c >> 8 & 255) as f32;
        let mut last = -1.;
        for v in (0..=255u32).step_by(5) {
            let desk = v * 0x010101;
            let [c, d, l] = [clear, dark, light].map(|m| green(m.over(desk, 0.62, 0.3)));
            if v <= 0x50 {
                assert!(c >= v as f32 * 0.88, "{v} came through as {c}")
            }
            assert!(c >= last, "{v} is darker than the one before it");
            // Near twice the light, as the eye and the screen reckon it.
            assert!(v < 40 || c > d * 1.28, "{v}: clear {c}, dark {d}");
            assert!(l > c + 90., "{v}: light {l}, clear {c}");
            last = c
        }
        // A hue keeps its own balance: nothing is clipped on the way down.
        let [r, g, b] = [16, 8, 0].map(|s| (clear.over(0xf08a3c, 0.62, 0.3) >> s & 255) as f32);
        assert!(
            (r / b - 4.).abs() < 0.5 && (r / g - 1.74).abs() < 0.12,
            "{r} {g} {b}"
        );
    }
    #[test]
    fn dark_materials_keep_neutral_blacks_and_adjustable_wallpaper_color() {
        for &material in Material::ALL {
            let spec = material.spec();
            let look = Look {
                material,
                ..Look::default()
            };
            if spec.light {
                assert!((look.saturation() - 1.4).abs() < 0.001);
                continue;
            }
            for rgb in [spec.top, spec.bottom, material.accent_surface()] {
                assert_eq!(rgb, (rgb & 255) * 0x010101, "{material:?}");
            }
            if spec.glass {
                assert!((look.saturation() - 1.2955).abs() < 0.001);
                assert_eq!(
                    Look {
                        vibrancy: 0.,
                        ..look
                    }
                    .saturation(),
                    0.
                );
                assert_eq!(
                    Look {
                        vibrancy: 1.,
                        ..look
                    }
                    .saturation(),
                    2.
                );
            }
        }
    }
    /// A state file written before the finish controls loads with their
    /// defaults, and out-of-range values are brought back into range.
    #[test]
    fn finish_controls_default_clamp_and_scale() {
        let old = Preferences::restore(br#"{"material":"DarkLiquidGlass","frost":0.3}"#);
        let d = Look::default();
        assert_eq!(
            (old.accent_tint, old.vibrancy, old.shadow_depth),
            (d.accent_tint, d.vibrancy, d.shadow_depth)
        );
        assert_eq!(old.corner_style, CornerStyle::Rounded);
        assert!(!old.increase_contrast && !old.window_tinting);
        assert!(Preferences::restore(br#"{"window_tinting":true}"#).window_tinting);
        assert_eq!(old.looks.dock.vibrancy, d.vibrancy);
        let p = Preferences::restore(
            json!({"accent_tint":4,"vibrancy":-1,"shadow_depth":2,"corner_style":"Capsule",
                "looks":{"dock":{"inherit":false,"accent_tint":9,"shadow_depth":-3}}})
            .to_string()
            .as_bytes(),
        );
        assert_eq!((p.accent_tint, p.vibrancy, p.shadow_depth), (1., 0., 1.));
        assert_eq!(
            (p.looks.dock.accent_tint, p.looks.dock.shadow_depth),
            (1., 0.)
        );
        assert_eq!(p.shared().accent_tint, 1.);
        assert_eq!(d.saturation(), 1.);
        assert_eq!(d.extra_blur(), 0.);
        assert_eq!(d.shadow(), 1.);
        let frosted = Look { frost: 1., ..d };
        assert!((frosted.extra_blur() - 26.).abs() < 0.001);
        // A control is never rounder than a capsule, and the three styles
        // stay in order at every height a control is drawn at.
        for h in [15., 19., 22., 28., 34., 48.] {
            let (subtle, rounded, capsule) = (
                CornerStyle::Subtle.radius(h),
                CornerStyle::Rounded.radius(h),
                CornerStyle::Capsule.radius(h),
            );
            assert!(subtle < rounded && rounded < capsule, "{h}");
            assert_eq!(capsule, h / 2.);
        }
        assert_eq!(CornerStyle::Rounded.radius(6.), 3.);
    }
}
