pub use crate::accent::{Accent, Ramp};
pub use crate::hotkeys::HotkeyPrefs;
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
                && !s.to_ascii_lowercase().contains("d:")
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
                        && crate::files::allowed(std::path::Path::new(&self.command))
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
choices!(WeatherSky: ClearDay, ClearNight, PartlyCloudy, Cloudy, Rain, Storm, Snow, Fog);
choices!(DockShape: Nook,Rectangular,Pill);
choices!(ExitSmoothness: Gentle,Balanced,Crisp,UltraGentle,Custom);
choices!(VoiceVisual: Aurora,Halftone,StudioBars);
choices!(SearchScopePreset: Quick,Standard,Deep);
choices!(Hue: Violet,Ice,Rose,Amber,Pearl);
choices!(DockIconSize: Standard,Compact,Large);
choices!(DockSpacing: Balanced,Tight,Airy);
choices!(RunningIndicator: LuminousBar,SubtleDot,MinimalLine);
choices!(NotchStyle: HardwareNotch,FloatingPill,MinimalHairline);
choices!(HoverTint: Balanced,Whisper,Defined);
choices!(IconStyle: Native,SquircleGlass,Monochrome);
choices!(LaunchBounce: Lively,Subtle,Off);
choices!(PreviewSize: Standard,Compact,Large);
choices!(InsertBehavior: Paste,CopyOnly);
choices!(CleanupStyle: Clean,Raw,Concise,Email,Code);
choices!(VoiceMode: Cloud, Local);
choices!(LocalSttEngine: Whisper, WindowsOffline, LocalServer);
choices!(LocalWhisperModel: BaseEn, TinyEn, SmallEn, LargeV3Turbo);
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
    "llama3.2".into()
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
    Deliberate,
}
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum NotchScale {
    #[default]
    Balanced,
    Compact,
    Expansive,
}
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum DefaultNotchTab {
    #[default]
    Controls,
    Shelf,
    Agents,
    RememberLast,
}
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum AnimationSpeed {
    #[default]
    Balanced,
    Snappy,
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
        }
    }
}
impl DefaultNotchTab {
    pub fn resolve(self, last: usize) -> usize {
        match self {
            Self::Controls => 2,
            Self::Shelf => 1,
            Self::Agents => 3,
            Self::RememberLast => last,
        }
    }
}
impl AnimationSpeed {
    pub fn factor(self) -> f32 {
        match self {
            Self::Snappy => 1.4,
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
    /// Lowest tint opacity, whatever the sliders say.
    pub floor: f32,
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
            floor: 1.,
            rim,
            specular: 0.,
        };
        let glass = |tint, range, floor, rim, specular, light| MaterialSpec {
            top: tint,
            bottom: tint,
            glass: true,
            light,
            tint: range,
            floor,
            rim,
            specular,
        };
        match self {
            // The tone of Vellum's notch. Reads as a cut-out of the screen.
            Self::PitchObsidian => solid(0x0a0a0c, 0x050506, (0.16, 0.05)),
            Self::PureObsidian => solid(0x17171c, 0x09090d, (0.24, 0.08)),
            Self::Graphite => solid(0x2b2d36, 0x15161b, (0.28, 0.10)),
            Self::LiquidGlass => glass(0x1a1a26, (0.62, 0.10), 0.08, (0.8, 0.22), 0.22, false),
            Self::LightLiquidGlass => glass(0xf8f8fc, (0.68, 0.55), 0.55, (1., 0.6), 0.5, true),
            Self::DarkLiquidGlass => glass(0x050508, (0.80, 0.58), 0.58, (0.5, 0.12), 0.10, false),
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
        let base = s.tint.0 + (s.tint.1 - s.tint.0) * intensity.clamp(0., 1.);
        (base + (frost.clamp(0., 1.) - 0.3) * 0.22).clamp(s.floor, 0.92)
    }
    /// The colour the eye sees where this material covers `backdrop`.
    pub fn over(self, backdrop: u32, intensity: f32, frost: f32) -> u32 {
        crate::accent::over(
            self.spec().top,
            backdrop,
            self.tint_alpha(intensity, frost) as f64,
        )
    }
    /// Contrast of the ink against the material over `backdrop`.
    pub fn ink_contrast(self, backdrop: u32, intensity: f32, frost: f32) -> f64 {
        crate::accent::contrast(self.ink(), self.over(backdrop, intensity, frost))
    }
    /// The surface the accent is measured against as text.
    pub fn accent_surface(self) -> u32 {
        match self {
            Self::PitchObsidian => 0x050506,
            Self::PureObsidian | Self::LiquidGlass | Self::DarkLiquidGlass => 0x0f0f12,
            Self::Graphite => 0x15161b,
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
}
impl Default for Look {
    fn default() -> Self {
        Self {
            inherit: true,
            material: Material::default(),
            glass_intensity: 0.62,
            border_sheen: 0.45,
            frost: 0.3,
        }
    }
}
impl Look {
    fn clamped(mut self) -> Self {
        for v in [
            &mut self.glass_intensity,
            &mut self.border_sheen,
            &mut self.frost,
        ] {
            *v = if v.is_finite() { v.clamp(0., 1.) } else { 0.5 }
        }
        self
    }
    /// Multiplier for rim light. One at the default sheen.
    pub fn sheen(self) -> f32 {
        0.35 + self.border_sheen * 1.4444
    }
    pub fn tint_alpha(self) -> f32 {
        self.material.tint_alpha(self.glass_intensity, self.frost)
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

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Preferences {
    /// The shared look: material and the three surface sliders.
    pub material: Material,
    pub glass_intensity: f32,
    pub border_sheen: f32,
    pub frost: f32,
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
    pub agent_ear_priority: AgentEarPriority,
    #[serde(default)]
    pub agent_attention_style: AgentAttentionStyle,
    #[serde(default)]
    pub connector_write_safety: ConnectorWriteSafety,
    #[serde(default)]
    pub connectors: Vec<ConnectorConfig>,
    #[serde(default = "enabled")]
    pub dock_agent_badges: bool,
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
    #[serde(default = "enabled")]
    pub icon_micro_animations: bool,
    #[serde(default)]
    pub animation_speed: AnimationSpeed,
    #[serde(default)]
    pub launcher_density: LauncherDensity,
    pub reduced_motion: bool,
    pub dock_shape: DockShape,
    pub bottom_offset: f32,
    pub screen_edge: bool,
    pub magnification: f32,
    /// Neighbours on each side that rise with the hovered icon.
    pub hover_reach: u8,
    pub exit_smoothness: ExitSmoothness,
    /// Return time for the Custom smoothness, in milliseconds.
    pub return_ms: u16,
    pub voice_visual: VoiceVisual,
    pub animate_avatar: bool,
    pub show_suggested: bool,
    pub show_recent: bool,
    pub search_scope: SearchScopePreset,
    pub max_depth: u8,
    pub search_roots: Vec<PathBuf>,
    pub excluded_dirs: Vec<String>,
    pub everything: bool,
    pub controls: Vec<Placement>,
    pub dock_icon_size: DockIconSize,
    pub dock_spacing: DockSpacing,
    pub icon_style: IconStyle,
    pub running_indicator: RunningIndicator,
    pub show_clock: bool,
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
    pub launch_bounce: LaunchBounce,
    pub window_previews: bool,
    pub preview_delay_ms: u16,
    pub preview_size: PreviewSize,
    pub notch_style: NotchStyle,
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
    /// OpenRouter model slug used for Voice Dictation (STT).
    pub voice_stt_model: String,
    /// OpenRouter model slug used for Voice Ask & Web Search.
    pub voice_ask_model: String,
    /// Include OpenRouter web search plugin when using Voice Ask.
    pub voice_web_search: bool,
    /// Speak assistant replies aloud via Windows SpeechSynthesizer.
    pub voice_speak_replies: bool,
    /// Whether dictated text pastes into the focused app or copies to clipboard only.
    pub voice_insert_mode: InsertBehavior,
    /// Dictation transcript cleanup preset (Raw, Clean, Concise, Email, Code).
    pub voice_cleanup_style: CleanupStyle,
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
    /// Global keyboard shortcuts (9 actions, canonical strings).
    pub hotkeys: HotkeyPrefs,
}
impl Default for Preferences {
    fn default() -> Self {
        let shared = Look::default();
        Self {
            material: shared.material,
            glass_intensity: shared.glass_intensity,
            border_sheen: shared.border_sheen,
            frost: shared.frost,
            surface_overrides: true,
            looks: Looks::default(),
            accent: Accent::default(),
            fades: true,
            notch_peek: true,
            now_playing_side_ears: true,
            monitor_agents: true,
            agent_ear_priority: AgentEarPriority::AttentionFirst,
            agent_attention_style: AgentAttentionStyle::SoftTint,
            connector_write_safety: ConnectorWriteSafety::default(),
            connectors: Vec::new(),
            dock_agent_badges: true,
            agent_attention_chime: false,
            default_agent_harness: AgentHarness::Claude,
            default_agent_host: AgentHost::T3Code,
            notch_trigger: NotchTrigger::default(),
            hover_open_delay: HoverOpenDelay::default(),
            notch_scale: NotchScale::default(),
            default_expanded_tab: DefaultNotchTab::default(),
            icon_micro_animations: true,
            animation_speed: AnimationSpeed::default(),
            launcher_density: LauncherDensity::default(),
            reduced_motion: false,
            dock_shape: DockShape::default(),
            bottom_offset: 4.,
            screen_edge: true,
            magnification: 0.55,
            hover_reach: 2,
            exit_smoothness: ExitSmoothness::default(),
            return_ms: 300,
            voice_visual: VoiceVisual::default(),
            animate_avatar: true,
            show_suggested: true,
            show_recent: true,
            search_scope: SearchScopePreset::Quick,
            max_depth: 2,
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
            show_clock: true,
            dock_suite: DockSuiteIcons::default(),
            show_open_apps: true,
            clock_format: ClockFormat::Hour12,
            clock_position: ClockPosition::Right,
            measurement_system: MeasurementSystem::Us,
            temperature_unit: TemperatureUnit::Fahrenheit,
            show_weather: true,
            weather_location: String::new(),
            launch_bounce: LaunchBounce::default(),
            window_previews: true,
            preview_delay_ms: 320,
            preview_size: PreviewSize::default(),
            notch_style: NotchStyle::default(),
            hover_tint: HoverTint::default(),
            preview_pane: true,
            dock_screens: Screens::All,
            notch_screens: Screens::Primary,
            search_screen: Screens::Active,
            hide_on_fullscreen: true,
            voice_stt_model: "cohere/transcribe-2".into(),
            voice_ask_model: "deepseek/deepseek-v4.1-flash".into(),
            voice_web_search: false,
            voice_speak_replies: true,
            voice_insert_mode: InsertBehavior::Paste,
            voice_cleanup_style: CleanupStyle::Clean,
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
            hotkeys: HotkeyPrefs::default(),
        }
    }
}
/// Bring a state file written by an earlier build up to this one's names.
/// Values it already holds are kept.
fn migrate(state: &mut serde_json::Value) {
    use serde_json::{json, Value};
    let Some(map) = state.as_object_mut() else {
        return;
    };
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
    pub fn restore(bytes: &[u8]) -> Self {
        let mut state: serde_json::Value = serde_json::from_slice(bytes).unwrap_or_default();
        migrate(&mut state);
        let mut p: Self = serde_json::from_value(state).unwrap_or_default();
        let mut ids = std::collections::HashSet::new();
        p.connectors
            .retain(|c| c.valid() && ids.insert(c.id.clone()));
        let unit = |v: f32, or: f32| if v.is_finite() { v.clamp(0., 1.) } else { or };
        let d = Look::default();
        p.glass_intensity = unit(p.glass_intensity, d.glass_intensity);
        p.border_sheen = unit(p.border_sheen, d.border_sheen);
        p.frost = unit(p.frost, d.frost);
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
        p.magnification = p.magnification.clamp(0., 0.65);
        p.hover_reach = p.hover_reach.clamp(1, 3);
        p.return_ms = p.return_ms.clamp(120, 900);
        p.preview_delay_ms = p.preview_delay_ms.clamp(150, 900);
        p.max_depth = p.max_depth.min(12);
        p.search_roots.retain(|r| crate::files::allowed(r));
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
        if !valid_model(&p.voice_stt_model) {
            p.voice_stt_model = "cohere/transcribe-2".into()
        } else {
            p.voice_stt_model = p.voice_stt_model.trim().into()
        }
        if !valid_model(&p.voice_ask_model) {
            p.voice_ask_model = "deepseek/deepseek-v4.1-flash".into()
        } else {
            p.voice_ask_model = p.voice_ask_model.trim().into()
        }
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
        p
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
        map.extend(
            serde_json::to_value(self)
                .unwrap()
                .as_object()
                .unwrap()
                .clone(),
        );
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
        if self.surface_overrides && !own.inherit {
            Look {
                inherit: false,
                ..own.clamped()
            }
        } else {
            self.shared().clamped()
        }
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
    use super::*;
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
                },
                ..Default::default()
            },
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
            preview_size: PreviewSize::Large,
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
            voice_stt_model: "mistralai/voxtral-mini-transcribe-3-0".into(),
            voice_ask_model: "google/gemini-2.5-flash".into(),
            voice_web_search: true,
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
            hotkeys: HotkeyPrefs {
                dictate: "Alt+D".into(),
                ask: "RightCtrl".into(),
                ..HotkeyPrefs::default()
            },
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
        assert!(old.show_open_apps && old.show_weather && old.weather_location.is_empty());
        assert!(!old.dock_suite.any_on());
        assert_eq!(old.clock_format, ClockFormat::Hour12);
        assert_eq!(old.clock_position, ClockPosition::Right);
        assert_eq!(old.measurement_system, MeasurementSystem::Us);
        assert_eq!(old.temperature_unit, TemperatureUnit::Fahrenheit);
        assert_eq!(
            (old.preview_delay_ms, old.preview_size),
            (320, PreviewSize::Standard)
        );
        assert_eq!(old.looks, d.looks);
        assert_eq!(old.look(SurfaceId::Notch).material, Material::PitchObsidian);
        assert_eq!(old.look(SurfaceId::Dock).material, Material::LiquidGlass);

        let was_on = Preferences::restore(br#"{"launch_bounce":true}"#);
        assert_eq!(was_on.launch_bounce, LaunchBounce::Lively);
        let untouched = Preferences::restore(br#"{"dock_shape":"Pill","magnification":0.3}"#);
        assert_eq!(untouched.accent, Accent::default());
        assert_eq!(untouched.controls, default_controls());
        // An unknown choice resets the file.
        for bad in [
            r#"{"notch_style":"Square"}"#,
            r#"{"material":"Chrome"}"#,
            r#"{"launch_bounce":"Wild"}"#,
            r#"{"icon_style":7}"#,
        ] {
            assert_eq!(Preferences::restore(bad.as_bytes()), d)
        }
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
            (3, 120, 900)
        );
        assert_eq!((p.bottom_offset, p.magnification), (24., 0.65));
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
        assert_eq!(Material::PitchObsidian.spec().bottom, 0x050506);
        // The concept's numbers at the default sliders.
        let d = Look::default();
        for (m, alpha) in [
            (Material::LiquidGlass, 0.30),
            (Material::LightLiquidGlass, 0.60),
            (Material::DarkLiquidGlass, 0.66),
        ] {
            let a = m.tint_alpha(d.glass_intensity, d.frost);
            assert!((a - alpha).abs() < 0.01, "{m:?} {a}")
        }
        assert!((d.sheen() - 1.).abs() < 0.001);
    }
    /// Light Liquid Glass carries dark ink, and its tint never drops under
    /// 55%, so the ink reads whatever is behind the glass. Dark Liquid Glass
    /// holds the same promise for its pale ink.
    #[test]
    fn glass_ink_reads_on_any_backdrop() {
        let light = Material::LightLiquidGlass;
        let dark = Material::DarkLiquidGlass;
        assert_eq!(light.ink(), 0x0a0a0d);
        assert_eq!(dark.ink(), 0xf4f4f6);
        let backdrops = [
            0x000000, 0xffffff, 0x808080, 0xff0000, 0x00ff00, 0x0000ff, 0xffff00, 0x17113d,
            0xf6f8fc, 0xf08a3c, 0x07060d, 0xfff3cf,
        ];
        for intensity in [0., 0.25, 0.62, 1.] {
            for frost in [0., 0.3, 1.] {
                assert!(light.tint_alpha(intensity, frost) >= 0.55);
                assert!(dark.tint_alpha(intensity, frost) >= 0.55);
                for backdrop in backdrops {
                    let (l, d) = (
                        light.ink_contrast(backdrop, intensity, frost),
                        dark.ink_contrast(backdrop, intensity, frost),
                    );
                    assert!(l >= 4.5, "light {backdrop:06x} {intensity} {frost} {l}");
                    assert!(d >= 4.5, "dark {backdrop:06x} {intensity} {frost} {d}");
                    // The wrong ink would fail on the same sheet.
                    assert!(
                        crate::accent::contrast(0xf4f4f6, light.over(backdrop, intensity, frost))
                            < l
                    )
                }
            }
        }
        // The worst case for dark ink is a black backdrop at full intensity
        // with no frost: the 55% floor alone carries it.
        let worst = light.ink_contrast(0, 1., 0.);
        assert!((4.5..7.).contains(&worst), "{worst}");
        assert_eq!(light.over(0xffffff, 1., 0.), 0xfbfbfd);
        // Standard Liquid Glass is a thin smoke. It reads over dark and
        // mid-tone backdrops. Over a white one it needs more tint.
        let glass = Material::LiquidGlass;
        for backdrop in [0x000000, 0x17113d, 0x4330a6, 0x808080] {
            assert!(glass.ink_contrast(backdrop, 0.62, 0.3) >= 4.5)
        }
        assert!(glass.ink_contrast(0xffffff, 0.62, 0.3) < 4.5);
        assert!(glass.ink_contrast(0xffffff, 0., 1.) > glass.ink_contrast(0xffffff, 1., 0.));
        // More intensity shows more desktop. More frost shows less.
        for m in [glass, light, dark] {
            assert!(m.tint_alpha(1., 0.3) <= m.tint_alpha(0., 0.3));
            assert!(m.tint_alpha(0.5, 1.) >= m.tint_alpha(0.5, 0.))
        }
    }
}
