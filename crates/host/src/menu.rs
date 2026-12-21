use platform_win::discovery::Application;
use render::*;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Primary,
    New,
    Admin,
    Location,
    Pin,
    Quit,
    Path,
    Name,
    Alias,
    Settings,
    Paste,
    Hex,
    Rgb,
    Hsl,
    Expression,
    Equation,
    Preferences,
    Suite(usize),
    /// Open Search to pick an app or a folder for the Dock.
    AddApp,
    /// Show another page of the same menu in its place.
    Sub(Page),
    Back,
    /// Add a built-in shortcut or widget by its id, or take it off again.
    AddItem(&'static str),
    AddSpacer,
    AddDivider,
    ToggleClock,
    SetDockWeather(bool),
    SyncTaskbar,
    ToggleTemp,
    ToggleFormat,
    WidgetLayout(DockWidgetStyle),
    MoveClock,
    RefreshWeather,
    DockSettings,
    /// Empty the Recycle Bin. Only the page that asks first offers it.
    ConfirmEmpty,
    /// Take the item under the menu off the Dock.
    Remove,
    Mute,
    AudioSettings,
    /// Previous, play or pause, next: 0, 1, 2.
    Media(usize),
    OpenHub,
    Strip(ControlId, bool),
    SetShortcut(HubAction),
    Category(SearchCategory, Option<search::ShelfType>),
    /// Take a capture: a region, the screen under the pointer, or text.
    Capture(usize),
    /// Start screen recording: 0 a region, 1 the screen under the pointer.
    Record(usize),
    /// Open a screenshot in the on-demand WebView2 annotation editor.
    Annotate,
    /// Open the Notch on its Shelf.
    OpenShelf,
    /// Copy a Shelf item or a pinned capture: its picture, text or file.
    CopyItem,
    /// Copy the text in a picture, reading it first if need be.
    CopyText,
    /// Float a capture above the desktop.
    PinScreen,
    /// Take an item off the Shelf, and delete what the Shelf keeps for it.
    Delete,
    /// Keep a pinned capture on the Shelf.
    ToShelf,
    ClosePin,
    /// Start Voice Ask. Whether it may search follows the web access setting.
    VoiceAsk,
    /// Start Voice Ask with Web Search explicitly enabled.
    VoiceWebSearch,
    /// Open Atelier Settings directly on the Voice page.
    VoiceSettings,
    /// Read a transcript or note aloud via SpeechSynthesizer.
    SpeakItem,
}
/// The pages a Dock menu can show. One replaces another in the same card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Shortcuts,
    Widgets,
    ConfirmEmpty,
}
use std::borrow::Cow;
use Action::*;
pub const WIDTH: f32 = 304.;
/// Tint of a reading close to its limit.
const ROSE: u32 = 0xe87c86;
/// Tint of an action that closes or quits: pale on a dark card and deep on
/// a pale one, so its name reads on both.
fn rose(skin: Palette) -> u32 {
    if skin.light {
        0x9c1730
    } else {
        0xf08a94
    }
}
pub const PAD: f32 = 20.;
/// The tile index a Dock menu carries when it was opened on the Dock
/// itself and not on one of its tiles.
pub const CHROME: usize = usize::MAX;
thread_local! {
    /// What menus and cards are drawn with: the Popups surface's look.
    pub static SKIN: std::cell::Cell<Palette> = const { std::cell::Cell::new(POPUP) };
}
/// What a row shows at its trailing end.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Trail {
    #[default]
    None,
    /// The row opens another page.
    More,
    /// The row names something that is on.
    On,
}
pub struct Item {
    pub action: Action,
    label: Cow<'static, str>,
    icon: Glyph,
    key: &'static str,
    divider: bool,
    trail: Trail,
    /// The row destroys something: it is drawn in rose.
    danger: bool,
    /// What it destroys cannot be had back, so it asks to be pressed twice.
    twice: bool,
}
impl Item {
    pub(super) fn new(
        action: Action,
        label: impl Into<Cow<'static, str>>,
        icon: Glyph,
        key: &'static str,
    ) -> Self {
        Self {
            action,
            label: label.into(),
            icon,
            key,
            divider: false,
            trail: Trail::None,
            danger: action == Quit,
            twice: false,
        }
    }
    /// The name to draw, and the shortcut named in brackets at its end.
    /// The label itself keeps both, for a screen reader.
    fn split(&self) -> (&str, &str) {
        let shortcut = matches!(self.action, Suite(_) | Capture(_) | Record(_) | VoiceAsk);
        match self
            .label
            .strip_suffix(')')
            .and_then(|l| l.rsplit_once(" ("))
        {
            Some((name, keys)) if shortcut => (name, keys),
            _ => (&self.label, self.key),
        }
    }
    pub(super) fn group(mut self) -> Self {
        self.divider = true;
        self
    }
    fn more(mut self) -> Self {
        self.trail = Trail::More;
        self
    }
    pub(super) fn on(mut self, on: bool) -> Self {
        if on {
            self.trail = Trail::On
        }
        self
    }
    fn danger(mut self) -> Self {
        self.danger = true;
        self
    }
    fn twice(mut self, twice: bool) -> Self {
        self.twice = twice;
        self
    }
    pub fn label(&self) -> &str {
        &self.label
    }
    pub fn checked(&self) -> bool {
        self.trail == Trail::On
    }
    pub fn destructive(&self) -> bool {
        self.danger
    }
}
/// The row every Dock menu ends with.
pub fn add_app() -> Item {
    Item::new(AddApp, "Add App…", Glyph::Plus, "").group()
}
fn back() -> Item {
    Item::new(Back, "Back", Glyph::Left, "")
}
fn remove(label: &'static str) -> Item {
    Item::new(Remove, label, Glyph::Pin, "")
}
// Keep the action available on the background even when both instruments
// are hidden. The target state matches the label if Settings changes mid-menu.
fn weather_visibility(visible: bool) -> Item {
    Item::new(
        SetDockWeather(!visible),
        if visible {
            "Hide Weather"
        } else {
            "Show Weather"
        },
        if visible {
            Glyph::CloudOff
        } else {
            Glyph::Cloud
        },
        "",
    )
}
/// Right-click on the clock or weather.
pub fn utility_items(p: &render::Preferences) -> Vec<Item> {
    let mut rows = Vec::new();
    if p.show_weather {
        rows.push(Item::new(
            ToggleTemp,
            if p.temperature_unit == TemperatureUnit::Fahrenheit {
                "Switch to °C"
            } else {
                "Switch to °F"
            },
            Glyph::Degrees,
            "",
        ));
        rows.push(Item::new(
            RefreshWeather,
            "Refresh Weather",
            Glyph::Restart,
            "",
        ));
    }
    rows.push(weather_visibility(p.show_weather));
    rows.push(
        Item::new(
            ToggleFormat,
            if p.clock_format == ClockFormat::Hour12 {
                "Switch to 24-hour"
            } else {
                "Switch to 12-hour"
            },
            Glyph::Clock,
            "",
        )
        .group(),
    );
    let left = p.clock_position == ClockPosition::Right;
    rows.push(Item::new(
        MoveClock,
        if left {
            "Move Clock Left"
        } else {
            "Move Clock Right"
        },
        if left { Glyph::Left } else { Glyph::Right },
        "",
    ));
    if p.show_clock || p.show_weather {
        use DockWidgetStyle::*;
        for (layout, label, glyph) in [
            (Integrated, "Integrated", Glyph::Hub),
            (Separate, "Separate", Glyph::Grid),
            (Compact, "Compact", Glyph::Spacer),
            (Dial, "Dial", Glyph::Hub),
        ] {
            let row =
                Item::new(WidgetLayout(layout), label, glyph, "").on(p.dock_widget_style == layout);
            rows.push(if layout == Integrated {
                row.group()
            } else {
                row
            });
        }
    }
    rows.push(Item::new(DockSettings, "Dock Settings…", Glyph::Gear, "").group());
    rows
}
pub fn surface_items(p: &render::Preferences) -> Vec<Item> {
    vec![
        Item::new(AddApp, "Add App…", Glyph::Plus, ""),
        Item::new(Sub(Page::Shortcuts), "Add Shortcut", Glyph::FolderOpen, "").more(),
        Item::new(Sub(Page::Widgets), "Add Widget", Glyph::Sliders, "").more(),
        Item::new(AddSpacer, "Add Spacer", Glyph::Spacer, "").group(),
        Item::new(AddDivider, "Add Divider", Glyph::Divider, ""),
        Item::new(ToggleClock, "Show Clock", Glyph::Clock, "")
            .on(p.show_clock)
            .group(),
        weather_visibility(p.show_weather),
        Item::new(SyncTaskbar, "Sync Windows Taskbar", Glyph::Display, "").group(),
        Item::new(DockSettings, "Dock Settings…", Glyph::Gear, ""),
    ]
}
/// Every built-in shortcut, ticked where the Dock already holds it.
pub fn shortcut_items(present: impl Fn(&str) -> bool) -> Vec<Item> {
    let mut rows = vec![back()];
    for (n, s) in platform_win::shortcuts::ALL.iter().enumerate() {
        let icon = match s.id {
            platform_win::shortcuts::RECYCLE_BIN => Glyph::Trash,
            platform_win::shortcuts::THIS_PC => Glyph::Display,
            platform_win::shortcuts::SHOW_DESKTOP => Glyph::Display,
            "shortcut:control-panel" => Glyph::Sliders,
            "shortcut:settings" => Glyph::Gear,
            _ => Glyph::Folder,
        };
        let row = Item::new(AddItem(s.id), s.name, icon, "").on(present(s.id));
        rows.push(if n == 0 { row.group() } else { row })
    }
    rows
}
/// The widgets a Dock can hold, by id, name and glyph.
pub const WIDGETS: [(&str, &str, Glyph); 3] = [
    (dock::VOLUME, "Volume", Glyph::Volume),
    (dock::MEDIA, "Mini Media", Glyph::Play),
    (dock::SYSTEM, "Storage & Network", Glyph::Drive),
];
pub fn widget_items(present: impl Fn(&str) -> bool) -> Vec<Item> {
    let mut rows = vec![back()];
    for (n, (id, name, icon)) in WIDGETS.into_iter().enumerate() {
        let row = Item::new(AddItem(id), name, icon, "").on(present(id));
        rows.push(if n == 0 { row.group() } else { row })
    }
    rows
}
/// The one row that empties the bin, naming how much goes.
pub fn confirm_empty_items(count: &str) -> Vec<Item> {
    vec![
        back(),
        Item::new(ConfirmEmpty, format!("Empty {count}"), Glyph::Trash, "")
            .danger()
            .group(),
    ]
}
/// The menu of a built-in shortcut. `bin` is whether the Recycle Bin holds
/// anything, for the shortcut that is the bin.
pub fn shortcut_menu(name: &'static str, bin: Option<bool>, opens: bool) -> Vec<Item> {
    let mut rows = vec![];
    if opens {
        rows.push(Item::new(
            Primary,
            if bin.is_some() {
                Cow::Borrowed("Open Recycle Bin")
            } else if name == "Show Desktop" {
                Cow::Borrowed(name)
            } else {
                Cow::Owned(format!("Open {name}"))
            },
            Glyph::External,
            "",
        ))
    }
    if bin == Some(true) {
        rows.push(
            Item::new(
                Sub(Page::ConfirmEmpty),
                "Empty Recycle Bin",
                Glyph::Trash,
                "",
            )
            .more(),
        )
    }
    rows.push(remove("Remove from Dock").group());
    rows.push(add_app());
    rows
}
pub fn spacer_menu(divider: bool) -> Vec<Item> {
    vec![
        remove(if divider {
            "Remove Divider"
        } else {
            "Remove Spacer"
        }),
        add_app(),
    ]
}
pub fn volume_menu(muted: bool) -> Vec<Item> {
    vec![
        Item::new(
            Mute,
            if muted { "Unmute" } else { "Mute" },
            if muted { Glyph::Volume } else { Glyph::Mute },
            "",
        ),
        Item::new(AudioSettings, "Audio Settings…", Glyph::Sliders, ""),
        remove("Remove").group(),
        add_app(),
    ]
}
/// The menu of one favourite in the Hub: the tools it can become, a way
/// to take it out, and the way to the rest of the choices.
pub fn hub_shortcut_items(slots: &[HubItem], at: usize) -> Vec<Item> {
    let mut rows = Vec::new();
    let slots: Vec<Option<HubAction>> = slots.iter().map(HubItem::action).collect();
    for &action in HubAction::ALL {
        let glyph = match action {
            HubAction::Search => Glyph::Search,
            HubAction::Dictate => Glyph::Wave,
            HubAction::Ask => Glyph::Reply,
            HubAction::Capture => Glyph::Camera,
            HubAction::ReadText => Glyph::TextScan,
            HubAction::Circle => Glyph::Lasso,
            HubAction::Settings => Glyph::Gear,
            HubAction::Tray => Glyph::Tray,
            HubAction::Agents => Glyph::Agents,
        };
        let active = slots.get(at) == Some(&Some(action));
        let label = if !active && slots.contains(&Some(action)) {
            format!("Swap with {}", action.label())
        } else {
            action.label().into()
        };
        rows.push(Item::new(SetShortcut(action), label, glyph, "").on(active));
    }
    // The last favourite stays: the Hub is never empty.
    if slots.len() > 1 {
        rows.push(remove("Remove from Hub").group());
        rows.push(Item::new(
            Settings,
            "Apps, controls and timers…",
            Glyph::Sliders,
            "",
        ));
    } else {
        rows.push(Item::new(Settings, "Apps, controls and timers…", Glyph::Sliders, "").group());
    }
    rows
}
/// The mark a quick control is shown with, in a menu and in the Hub.
pub fn control_glyph(id: ControlId) -> Glyph {
    use ControlId::*;
    match id {
        Volume => Glyph::Volume,
        OutputDevice => Glyph::Headphones,
        MicMute => Glyph::Mic,
        Brightness => Glyph::Sun,
        DarkMode => Glyph::Moon,
        Ethernet => Glyph::Ethernet,
        Media => Glyph::Play,
        WiFi => Glyph::Wifi,
        Bluetooth => Glyph::Bluetooth,
        Lock => Glyph::Lock,
        DisplayOff => Glyph::DisplayOff,
    }
}
pub fn strip_items(choices: &[ControlId], shown: &[ControlId]) -> Vec<Item> {
    let mut rows: Vec<_> = choices
        .iter()
        .map(|&id| {
            let glyph = control_glyph(id);
            let active = shown.contains(&id);
            let verb = if active {
                "Hide"
            } else if shown.len() >= 3 {
                "Move to front ·"
            } else {
                "Add"
            };
            Item::new(
                Strip(id, !active),
                format!("{verb} {}", id.label()),
                glyph,
                "",
            )
            .on(active)
        })
        .collect();
    rows.push(Item::new(Settings, "Control visibility…", Glyph::Sliders, "").group());
    rows
}

pub fn media_menu(playing: bool) -> Vec<Item> {
    vec![
        Item::new(
            Media(1),
            if playing { "Pause" } else { "Play" },
            if playing { Glyph::Pause } else { Glyph::Play },
            "",
        ),
        Item::new(Media(2), "Next", Glyph::Next, ""),
        Item::new(Media(0), "Previous", Glyph::Prev, ""),
        Item::new(OpenHub, "Open Hub", Glyph::Hub, "").group(),
        remove("Remove").group(),
        add_app(),
    ]
}
pub fn system_menu() -> Vec<Item> {
    vec![remove("Remove"), add_app()]
}
pub fn app_items(a: &Application, dock: bool, pinned: bool) -> Vec<Item> {
    let running = !a.windows.is_empty();
    let mut rows = vec![
        Item::new(
            Primary,
            if running { "Switch to Window" } else { "Open" },
            Glyph::External,
            "Enter",
        ),
        Item::new(New, "New Window", Glyph::Window, "Ctrl Enter"),
    ];
    if a.can_elevate() {
        rows.push(Item::new(Admin, "Run as Administrator", Glyph::Shield, ""))
    }
    let pin = Item::new(
        Pin,
        if pinned {
            "Remove from Dock"
        } else {
            "Pin to Dock"
        },
        Glyph::Pin,
        "",
    );
    let location = Item::new(Location, "Open File Location", Glyph::FolderOpen, "");
    if dock {
        rows.extend([location.group(), pin])
    } else {
        rows.extend([
            pin.group(),
            location,
            Item::new(Path, "Copy Path", Glyph::Copy, "Ctrl Shift C"),
            Item::new(Name, "Copy Name", Glyph::Copy, "Ctrl C"),
            alias(),
        ])
    }
    if running {
        rows.push(
            Item::new(
                Quit,
                if !dock {
                    "Quit App"
                } else if a.windows.len() > 1 {
                    "Quit"
                } else {
                    "Close Window"
                },
                Glyph::Close,
                "",
            )
            .group(),
        )
    }
    rows
}
fn alias() -> Item {
    Item::new(Alias, "Set Search Alias…", Glyph::Keyboard, "Ctrl Shift A")
}
pub fn setting_items(primary: &'static str) -> Vec<Item> {
    let mut rows = vec![];
    if primary != "Open" {
        rows.push(Item::new(
            Primary,
            if primary == "Toggle" {
                "Toggle Control"
            } else {
                "Set Level"
            },
            Glyph::Sliders,
            "Enter",
        ))
    }
    rows.extend([
        Item::new(
            Settings,
            "Open Settings Page",
            Glyph::External,
            if primary == "Open" { "Enter" } else { "Tab" },
        ),
        Item::new(Path, "Copy Settings URI", Glyph::Copy, "Ctrl Shift C").group(),
        alias(),
    ]);
    rows
}
pub fn answer_items(color: bool) -> Vec<Item> {
    let mut rows = if color {
        vec![
            Item::new(Rgb, "Copy RGB", Glyph::Copy, "Enter"),
            Item::new(Hex, "Copy HEX", Glyph::Copy, "Ctrl C"),
            Item::new(Hsl, "Copy HSL", Glyph::Copy, "Ctrl Shift C"),
        ]
    } else {
        vec![
            Item::new(Primary, "Copy Result", Glyph::Copy, "Enter"),
            Item::new(Expression, "Copy Expression", Glyph::Copy, "Ctrl C"),
            Item::new(Equation, "Copy Equation", Glyph::Copy, "Ctrl Shift C"),
        ]
    };
    rows.push(Item::new(Paste, "Paste to Previous App", Glyph::Return, "Ctrl Enter").group());
    rows
}
/// The Voice tile's menu. `keys` name the bound shortcuts for Dictate and Ask.
pub fn voice_items(keys: [&str; 2]) -> Vec<Item> {
    let label = |name: &str, key: &str| {
        if key.is_empty() {
            name.to_owned()
        } else {
            format!("{name} ({key})")
        }
    };
    vec![
        Item::new(Suite(0), label("Dictate", keys[0]), Glyph::Wave, ""),
        Item::new(VoiceAsk, label("Ask Assistant", keys[1]), Glyph::Reply, ""),
        Item::new(VoiceWebSearch, "Ask with Web Search", Glyph::Search, ""),
        Item::new(VoiceSettings, "Voice Settings…", Glyph::Gear, "").group(),
    ]
}
/// The Capture tile's menu. `keys` name the shortcuts that were bound, for
/// region capture, screen capture, OCR text, region record, and screen record:
/// one that another app holds is left out.
pub fn capture_items(keys: [&str; 5]) -> Vec<Item> {
    let label = |name: &str, key: &str| {
        if key.is_empty() {
            name.to_owned()
        } else {
            format!("{name} ({key})")
        }
    };
    vec![
        Item::new(
            Suite(1),
            label("Capture Region", keys[0]),
            Glyph::Camera,
            "",
        ),
        Item::new(
            Capture(1),
            label("Capture Screen", keys[1]),
            Glyph::Display,
            "",
        ),
        Item::new(
            Capture(2),
            label("Capture Text / OCR", keys[2]),
            Glyph::TextScan,
            "",
        ),
        Item::new(Record(0), label("Record Region", keys[3]), Glyph::Video, "").group(),
        Item::new(Record(1), label("Record Screen", keys[4]), Glyph::Video, ""),
        Item::new(OpenShelf, "Open File Shelf", Glyph::Shelf, "").group(),
    ]
}
/// What a Shelf item offers. A picture can be copied, annotated, read and
/// pinned; a text is copied as it is; a file is only pointed at, so taking it
/// off the Shelf deletes nothing.
pub fn shelf_items(kind: artifacts::Kind) -> Vec<Item> {
    use artifacts::Kind::*;
    let mut rows = vec![Item::new(Primary, "Open", Glyph::External, "Enter")];
    if matches!(kind, Shot | Clip | Text | Transcript | Note | File) {
        rows.push(Item::new(CopyItem, "Copy", Glyph::Copy, ""))
    }
    if matches!(kind, Transcript | Note) {
        rows.push(Item::new(SpeakItem, "Speak", Glyph::Volume, ""))
    }
    if kind == Shot {
        rows.extend([
            Item::new(Annotate, "Annotate…", Glyph::Pencil, ""),
            Item::new(CopyText, "Copy Text (OCR)", Glyph::TextScan, ""),
            Item::new(PinScreen, "Pin to Screen", Glyph::Pin, ""),
        ])
    }
    rows.push(Item::new(Location, "Reveal in Explorer", Glyph::FolderOpen, "").group());
    rows.push(
        Item::new(
            Delete,
            if kind == File {
                "Remove from Shelf"
            } else {
                "Delete"
            },
            Glyph::Trash,
            "",
        )
        .danger()
        .twice(kind != File)
        .group(),
    );
    rows
}
/// The menu of a pinned capture.
pub fn pin_items() -> Vec<Item> {
    vec![
        Item::new(CopyItem, "Copy", Glyph::Copy, ""),
        Item::new(Annotate, "Annotate…", Glyph::Pencil, ""),
        Item::new(CopyText, "OCR Text", Glyph::TextScan, ""),
        Item::new(ToShelf, "Save to Shelf", Glyph::Shelf, ""),
        Item::new(ClosePin, "Close", Glyph::Close, "").group(),
    ]
}
pub fn suite_items(i: usize) -> Vec<Item> {
    if i == 0 {
        let key = |a: platform_win::HotkeyAction| a.defaults().first().copied().unwrap_or("");
        use platform_win::HotkeyAction::*;
        return voice_items([key(Dictate), key(Ask)]);
    }
    if i == 1 {
        // With nothing known of what was bound, the shortcuts first tried.
        let key = |a: platform_win::HotkeyAction| a.defaults().first().copied().unwrap_or("");
        use platform_win::HotkeyAction::*;
        return capture_items([
            key(CaptureRegion),
            key(CaptureScreen),
            key(CaptureOcr),
            key(RecordRegion),
            key(RecordScreen),
        ]);
    }
    let mut items = vec![Item::new(
        Suite(i),
        [
            "Preview Voice",
            "Preview Capture",
            "Open Search",
            "Open Settings",
        ][i],
        [Glyph::Wave, Glyph::Camera, Glyph::Search, Glyph::Gear][i],
        "",
    )];
    if i != 2 {
        items.push(Item::new(Suite(2), "Open Search", Glyph::Search, ""))
    }
    items.push(Item::new(Suite(4), "Expand Island", Glyph::Hub, "").group());
    if i != 3 {
        items.push(Item::new(Preferences, "Settings", Glyph::Gear, ""))
    }
    items
}
pub fn generic_items(file: bool) -> Vec<Item> {
    vec![
        Item::new(Primary, "Open", Glyph::External, "Enter"),
        Item::new(Name, "Copy Name", Glyph::Copy, "Ctrl C"),
        if file {
            Item::new(Path, "Copy Path", Glyph::Copy, "Ctrl Shift C")
        } else {
            alias()
        },
    ]
}
pub struct Menu {
    pub rows: Vec<Item>,
    pub x: f32,
    pub y: f32,
    pub selected: usize,
    pub hover: Option<usize>,
    pub pressed: Option<usize>,
    pub reveal: Spring,
    highlight: Spring,
    tint: Spring,
    pub dock: Option<usize>,
    pub count: usize,
    /// The pin slot a new item goes to: where the menu was opened.
    pub slot: usize,
    /// The first page's rows, kept while another page shows.
    root: Option<Vec<Item>>,
    /// A page on its way out that is not the first, until it has gone.
    past: Vec<Item>,
    /// The row that has been pressed once and waits for the second press.
    armed: Option<usize>,
    /// Height of the tallest page. The window is made for it once, and the
    /// card of a shorter page sits on the same lower edge.
    pub room: f32,
    /// A page taking the place of the last: 0 as it starts, 1 once it has.
    turn: Spring,
    /// Which way the page came: 1 on to a page, -1 back to the first.
    way: f32,
    /// How much taller the card of the last page stood, eased to nothing,
    /// so the card's upper edge glides to the new page's height.
    rise: Spring,
}
impl Menu {
    pub fn new(rows: Vec<Item>, dock: Option<usize>, count: usize) -> Self {
        let mut m = Self {
            rows,
            x: 0.,
            y: 0.,
            selected: 0,
            hover: None,
            pressed: None,
            reveal: Spring::default(),
            highlight: Spring::default(),
            tint: Spring::default(),
            dock,
            count,
            slot: usize::MAX,
            root: None,
            past: Vec::new(),
            armed: None,
            room: 0.,
            turn: Spring::new(1.),
            way: 1.,
            rise: Spring::default(),
        };
        m.highlight = Spring::new(m.top(0));
        m.room = m.height();
        m
    }
    /// Height of a page of `rows` in a menu like this one.
    pub fn height_of(&self, rows: &[Item]) -> f32 {
        (if self.dock.is_some() { 8. } else { 34. })
            + rows.len() as f32 * Self::pitch(rows)
            + rows.iter().filter(|r| r.divider).count() as f32 * 9.
            + 8.
    }
    /// Show another page in place of this one, on the same lower edge.
    pub fn page(&mut self, rows: Vec<Item>) {
        let (bottom, was) = (self.y + self.height(), self.height());
        let old = std::mem::replace(&mut self.rows, rows);
        if self.root.is_none() {
            self.root = Some(old);
            self.past.clear()
        } else {
            self.past = old
        }
        self.settle(bottom, was, 1.)
    }
    /// Press row `i`. True when it only asks to be pressed again: what it
    /// destroys cannot be had back, and this was the first press.
    pub fn arm(&mut self, i: usize) -> bool {
        if !self.rows.get(i).is_some_and(|r| r.twice) || self.armed == Some(i) {
            return false;
        }
        self.selected = i;
        self.armed = Some(i);
        true
    }
    /// The rows of the page that is sliding out.
    fn leaving(&self) -> &[Item] {
        match &self.root {
            _ if !self.past.is_empty() => &self.past,
            Some(root) if self.way > 0. => root,
            _ => &[],
        }
    }
    /// Go back to the first page. False when this is the first page.
    pub fn back(&mut self) -> bool {
        let Some(rows) = self.root.take() else {
            return false;
        };
        let (bottom, was) = (self.y + self.height(), self.height());
        self.past = std::mem::replace(&mut self.rows, rows);
        self.settle(bottom, was, -1.);
        true
    }
    /// Stand the new page on the old one's lower edge. Its rows slide in
    /// from the side it leads to, and the card eases from the old height.
    fn settle(&mut self, bottom: f32, was: f32, way: f32) {
        self.y = bottom - self.height();
        self.selected = 0;
        self.hover = None;
        self.pressed = None;
        self.armed = None;
        self.highlight = Spring::new(self.top(0));
        self.turn = Spring::default();
        self.way = way;
        // Carry on from wherever an unfinished turn had the edge.
        self.rise = Spring::new(self.rise.x + was - self.height())
    }
    // Eleven category and Shelf choices fit between the query and the action bar.
    fn pitch(rows: &[Item]) -> f32 {
        if rows
            .first()
            .is_some_and(|r| matches!(r.action, Action::Category(..)))
        {
            32.
        } else {
            34.
        }
    }
    fn top(&self, i: usize) -> f32 {
        self.top_in(&self.rows, i)
    }
    fn top_in(&self, rows: &[Item], i: usize) -> f32 {
        (if self.dock.is_some() { 8. } else { 34. })
            + i as f32 * Self::pitch(rows)
            + rows.iter().take(i + 1).filter(|r| r.divider).count() as f32 * 9.
    }
    pub fn height(&self) -> f32 {
        self.top(self.rows.len()) + 8.
    }
    pub fn hit(&self, x: f32, y: f32) -> Option<usize> {
        if !(self.x + 7. ..self.x + WIDTH - 7.).contains(&x) {
            return None;
        }
        (0..self.rows.len())
            .find(|i| (0. ..Self::pitch(&self.rows)).contains(&(y - self.y - self.top(*i))))
    }
    pub fn navigate(&mut self, d: isize) {
        self.selected = (self.selected as isize + d).rem_euclid(self.rows.len() as isize) as usize;
        self.hover = None
    }
    pub fn update(&mut self, dt: f32, reduce: bool) -> bool {
        let at = self.hover.unwrap_or(self.selected);
        // Leaving a row that waits for its second press lets it go.
        if self.armed.is_some_and(|i| i != at) {
            self.armed = None
        }
        let target = self.top(at);
        let moving = self.reveal.fade(true, 0.13, 0.10, dt, reduce)
            | self.highlight.step(target, 52., dt, reduce)
            | self
                .tint
                .step(if self.hover.is_some() { 1. } else { 0. }, 30., dt, reduce)
            | self.turn.fade(true, 0.21, 0.21, dt, reduce)
            | self.rise.step(0., 27., dt, reduce);
        if self.turn.x >= 1. && !self.past.is_empty() {
            self.past = Vec::new()
        }
        moving
    }
    /// The card's outline as drawn this frame, for the glass behind it.
    pub fn outline(&self) -> Outline {
        let t = self.reveal.x;
        let s = 1. - (1. - t) * 0.035;
        Outline::Round {
            x: self.x + WIDTH * (1. - s) * 0.5,
            y: self.y + 8. * (1. - t) - self.rise.x * s,
            w: WIDTH * s,
            h: (self.height() + self.rise.x) * s,
            r: 18. * s,
        }
    }
    pub fn draw(&self, c: &Canvas) {
        self.draw_accent(c, VIOLET)
    }
    pub fn draw_accent(&self, c: &Canvas, hue: u32) {
        let t = self.reveal.x;
        let s = 1. - (1. - t) * 0.035;
        let skin = SKIN.get().reading_surface();
        // A page that has just taken the last one's place: how far its
        // rows have come, and from which side.
        let (turn, rise) = (self.turn.x, self.rise.x);
        let count = self.rows.len() as f32;
        c.local(
            self.x + WIDTH * (1. - s) * 0.5,
            self.y + 8. * (1. - t),
            s,
            || {
                c.opacity(t);
                let h = self.height();
                c.panel(0., -rise, WIDTH, h + rise, 18., skin);
                let _ink = c.pale_scope(skin.light);
                c.radial(
                    0.,
                    -rise,
                    WIDTH,
                    h + rise,
                    18.,
                    (WIDTH / 2., -rise),
                    (WIDTH * 0.7, 120.),
                    &[(0., WHITE, 0.05), (1., WHITE, 0.)],
                    if skin.focus { 0.25 } else { 1. },
                );
                if self.dock.is_none() {
                    c.text("Actions", 19., 18., 120., 11.5, 1, skin.secondary_ink())
                }
                // While the card's edge is still on its way, nothing is
                // drawn past it.
                let _edge = c.clip_scope(0., -rise, WIDTH, h + rise);
                // The last page leaves as the new one pushes it out. The two
                // stand on one lower edge and never lie over each other.
                let leaving = self.leaving();
                if turn < 1. && !leaving.is_empty() {
                    c.fade(1. - turn, || {
                        c.local(
                            -self.way * WIDTH * turn,
                            h - self.height_of(leaving),
                            1.,
                            || {
                                for (i, item) in leaving.iter().enumerate() {
                                    let top = self.top_in(leaving, i);
                                    self.row(
                                        c,
                                        item,
                                        top,
                                        Self::pitch(leaving),
                                        hue,
                                        skin,
                                        i,
                                        false,
                                    )
                                }
                            },
                        )
                    })
                }
                c.local(self.way * WIDTH * (1. - turn), 0., 1., || {
                    self.plate(c, hue, skin);
                    let pitch = Self::pitch(&self.rows);
                    for (i, item) in self.rows.iter().enumerate() {
                        // Rows arrive one after another, each a few pixels low.
                        let a = (t * (1. + 0.07 * count) - 0.07 * i as f32).clamp(0., 1.);
                        c.fade(a, || {
                            c.local(0., 5. * (1. - a), 1., || {
                                let armed = self.armed == Some(i);
                                self.row(c, item, self.top(i), pitch, hue, skin, i, armed)
                            })
                        })
                    }
                });
                c.opacity(1.)
            },
        )
    }
    /// The plate under the chosen row. It leans the way it travels, so a
    /// long move reads as one piece gliding and not as rows lighting up.
    fn plate(&self, c: &Canvas, hue: u32, skin: Palette) {
        let pitch = Self::pitch(&self.rows);
        let lean = (self.highlight.v * 0.006).clamp(-7., 7.);
        let (x, y) = (7., self.highlight.x + 1. - lean.max(0.));
        let (w, h) = (WIDTH - 14., pitch - 2. + lean.abs());
        let radius = c.pill(pitch - 2.);
        // Over a row that destroys something the plate turns rose, and
        // fills once that row waits for its second press.
        let danger = self.rows.iter().enumerate().find_map(|(i, item)| {
            let near = 1. - ((self.highlight.x - self.top(i)).abs() / pitch).min(1.);
            (item.danger && near > 0.).then_some((self.armed == Some(i), near))
        });
        let (armed, near) = danger.unwrap_or_default();
        c.fade(1. - near, || c.selection(x, y, w, h, radius, hue, skin));
        c.wash(x, y, w, h, radius, self.tint.x * (1. - near));
        if near > 0. {
            let ink = rose(skin);
            c.fill(
                x,
                y,
                w,
                h,
                radius,
                ink,
                if armed { 0.3 } else { 0.15 } * near,
            );
            let edge = if armed || skin.contrast { 0.9 } else { 0.32 };
            c.ring(x, y, w, h, radius, ink, edge * near, c.px)
        }
    }
    /// One row: its mark, its name, and what stands at its end. Marks share
    /// one column 18 wide and everything at the end shares one right edge.
    #[allow(clippy::too_many_arguments)]
    fn row(
        &self,
        c: &Canvas,
        item: &Item,
        top: f32,
        pitch: f32,
        hue: u32,
        skin: Palette,
        i: usize,
        armed: bool,
    ) {
        if item.divider {
            c.linear(
                16.,
                c.snap(top - 5.),
                WIDTH - 32.,
                c.px,
                0.,
                true,
                &[(0., WHITE, 0.03), (0.5, WHITE, 0.17), (1., WHITE, 0.03)],
            )
        }
        let mid = top + pitch / 2.;
        let color = if item.danger && !armed {
            rose(skin)
        } else {
            WHITE
        };
        match item.action {
            WidgetLayout(layout) if layout != DockWidgetStyle::Dial => layout_mark(c, layout, mid),
            WidgetLayout(_) => c.glyph(Glyph::Clock, 19., mid - 9., 18., LIGHT),
            _ => {
                let ink = if item.danger { color } else { LIGHT };
                c.glyph(item.icon, 19., mid - 9., 18., ink)
            }
        }
        let (name, keys) = item.split();
        let name = if armed { "Press again to delete" } else { name };
        let mut right = WIDTH - 17.;
        match item.trail {
            Trail::More => {
                right -= 14.;
                c.glyph(Glyph::Right, right, mid - 8., 16., skin.secondary_ink())
            }
            Trail::On => {
                right -= 18.;
                let ink = if skin.contrast { WHITE } else { hue };
                if !skin.focus {
                    c.fill(right, mid - 9., 18., 18., c.pill(18.), ink, 0.14)
                }
                c.glyph(Glyph::Check, right + 2., mid - 7., 14., ink)
            }
            Trail::None => {}
        }
        if matches!(item.action, Category(..)) {
            // The caps keep their column whether or not a check follows.
            right = super::launcher::keycaps(c, WIDTH - 43., mid - 10., keys)
        } else if i == 0 && self.count > 0 {
            right = super::launcher::keycaps(c, right, mid - 10., &self.count.to_string())
        } else if !keys.is_empty() {
            right = super::launcher::keycaps(c, right, mid - 10., keys)
        }
        c.text(name, 48., mid - 0.5, right - 56., 13., 1, color)
    }
}
/// A small plan of how the clock and weather stand on the Dock.
fn layout_mark(c: &Canvas, layout: DockWidgetStyle, mid: f32) {
    let h = if layout == DockWidgetStyle::Compact {
        7.
    } else {
        13.
    };
    let top = mid - h * 0.5;
    if layout == DockWidgetStyle::Separate {
        for x in [19., 29.] {
            c.fill(x, top, 8., h, 2.5, LIGHT, 0.15);
            c.ring(x, top, 8., h, 2.5, LIGHT, 1., 1.45)
        }
    } else {
        c.fill(19., top, 18., h, 3., LIGHT, 0.15);
        c.ring(19., top, 18., h, 3., LIGHT, 1., 1.45);
        c.line(28., top + 2.5, 28., top + h - 2.5, 1.3, LIGHT, 1.)
    }
}
/// One line of a card: a name, what it reads, and a bar where the reading
/// is a share of something.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub label: String,
    pub value: String,
    pub bar: Option<f32>,
}
/// Seven even columns. Unoccupied dates stay blank, so a neighbouring
/// month never competes with today. Labels are shaped once per hover.
struct Month {
    offset: usize,
    today: usize,
    start: usize,
    time: String,
    year: String,
    days: Vec<String>,
}
impl Month {
    fn rows(&self) -> usize {
        (self.days.len() + self.offset).div_ceil(7)
    }
    fn draw(&self, c: &Canvas, month: &str, ink: u32) {
        let warm = if c.is_pale() { 0xb22c20 } else { 0xff776b };
        c.text(month, 19., 24., 141., 17., 1, WHITE);
        c.text(&self.year, 20., 44., 70., 11.5, 1, ink);
        c.text_right(&self.time, 160., 29., 124., 19., 1, WHITE);
        c.fill(18., c.snap(60.), WIDTH - 36., c.px, 0., WHITE, 0.12);
        let width = (WIDTH - 38.) / 7.;
        let x = |d: usize| 19. + width * (d % 7) as f32;
        for col in 0..7 {
            let day = (self.start + col) % 7;
            let title = ["Su", "Mo", "Tu", "We", "Th", "Fr", "Sa"][day];
            c.text_center(title, x(col), 77., width, 10.5, 1, ink);
        }
        for (i, label) in self.days.iter().enumerate() {
            let d = i + self.offset;
            let y = 101. + (d / 7) as f32 * 26.;
            let x = x(d);
            let today = i + 1 == self.today;
            let weekend = matches!((d + self.start) % 7, 0 | 6);
            if today {
                c.dot(x + width / 2., y, 11.6, warm, 1.);
                let text = if c.is_pale() { WHITE } else { 0x171314 };
                c.inked(false, || c.text_center(label, x, y, width, 12., 1, text));
            } else {
                c.text_center(
                    label,
                    x,
                    y,
                    width,
                    12.,
                    1,
                    if weekend { ink } else { WHITE },
                );
            }
        }
    }
}
/// A card hung above a Dock instrument. It takes no pointer or focus.
pub struct Card {
    pub weather: Option<crate::weather::Face>,
    calendar: Option<Month>,
    pub title: String,
    pub lines: Vec<Line>,
    pub x: f32,
    pub y: f32,
    pub reveal: Spring,
    /// The display and the tile it hangs above.
    pub at: (usize, usize),
}
impl Card {
    pub fn new(title: &str, lines: Vec<Line>, at: (usize, usize)) -> Self {
        Self {
            title: title.into(),
            weather: None,
            calendar: None,
            lines,
            x: 0.,
            y: 0.,
            reveal: Spring::default(),
            at,
        }
    }
    pub fn calendar(
        date: windows::Win32::Foundation::SYSTEMTIME,
        time: &str,
        units: MeasurementSystem,
        at: usize,
    ) -> Self {
        let year = date.wYear;
        let month = date.wMonth.clamp(1, 12) as usize;
        let leap =
            year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
        let count = match month {
            2 => 28 + usize::from(leap),
            4 | 6 | 9 | 11 => 30,
            _ => 31,
        };
        let today = (date.wDay as usize).clamp(1, count);
        let start = usize::from(units == MeasurementSystem::Metric);
        let offset = (date.wDayOfWeek as usize + 42 - (today - 1) - start) % 7;
        let name = [
            "January",
            "February",
            "March",
            "April",
            "May",
            "June",
            "July",
            "August",
            "September",
            "October",
            "November",
            "December",
        ][month - 1];
        let mut card = Self::new(name, vec![], (at, CHROME));
        card.calendar = Some(Month {
            offset,
            today,
            start,
            time: time.into(),
            year: format!("{year}"),
            days: (1..=count).map(|d| d.to_string()).collect(),
        });
        card
    }
    fn row(line: &Line) -> f32 {
        if line.bar.is_some() {
            36.
        } else {
            26.
        }
    }
    pub fn height(&self) -> f32 {
        if let Some(m) = &self.calendar {
            return 100. + m.rows() as f32 * 26.;
        }
        if self.weather.is_some() {
            return crate::weather::HEIGHT;
        }
        self.header() + self.lines.iter().map(Self::row).sum::<f32>() + 10.
    }
    fn header(&self) -> f32 {
        38.
    }
    pub fn outline(&self) -> Outline {
        let t = self.reveal.x;
        let s = 1. - (1. - t) * 0.035;
        Outline::Round {
            x: self.x + WIDTH * (1. - s) * 0.5,
            y: self.y + 8. * (1. - t),
            w: WIDTH * s,
            h: self.height() * s,
            r: 18. * s,
        }
    }
    pub fn draw(&self, c: &Canvas, hue: u32) {
        let t = self.reveal.x;
        let s = 1. - (1. - t) * 0.035;
        let skin = SKIN.get().reading_surface();
        c.local(
            self.x + WIDTH * (1. - s) * 0.5,
            self.y + 8. * (1. - t),
            s,
            || {
                c.opacity(t);
                let h = self.height();
                c.panel(0., 0., WIDTH, h, 18., skin);
                let _ink = c.pale_scope(skin.light);
                c.radial(
                    0.,
                    0.,
                    WIDTH,
                    h,
                    18.,
                    (WIDTH / 2., 0.),
                    (WIDTH * 0.7, 120.),
                    &[(0., WHITE, 0.05), (1., WHITE, 0.)],
                    1.,
                );
                if let Some(month) = &self.calendar {
                    month.draw(c, &self.title, skin.secondary_ink());
                    c.opacity(1.);
                    return;
                } else if let Some(face) = &self.weather {
                    face.draw(c, self, skin);
                    c.opacity(1.);
                    return;
                } else {
                    c.text(&self.title, 19., 19., 260., 10.5, 1, skin.secondary_ink());
                }
                c.linear(
                    16.,
                    c.snap(self.header() - 5.),
                    WIDTH - 32.,
                    c.px,
                    0.,
                    true,
                    &[(0., WHITE, 0.03), (0.5, WHITE, 0.17), (1., WHITE, 0.03)],
                );
                let mut y = self.header();
                for line in &self.lines {
                    c.text(&line.label, 19., y + 11., 120., 12.5, 1, WHITE);
                    c.text_right(&line.value, WIDTH - 189., y + 11., 170., 12., 0, LIGHT);
                    if let Some(used) = line.bar {
                        let used = used.clamp(0., 1.);
                        let w = WIDTH - 38.;
                        c.fill(19., y + 24., w, 4., 2., WHITE, 0.1);
                        // A drive nearly full reads in rose. Each bar runs
                        // out to its reading as the card arrives.
                        let ink = if used > 0.9 { ROSE } else { hue };
                        let run = w * used * (0.5 + 0.5 * t);
                        c.fill(19., y + 24., run.max(4.), 4., 2., ink, 0.95)
                    }
                    y += Self::row(line)
                }
                c.opacity(1.)
            },
        )
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn actions(items: Vec<Item>) -> Vec<Action> {
        items.into_iter().map(|i| i.action).collect()
    }
    #[test]
    fn calendars_follow_regional_weeks_and_leap_days() {
        use windows::Win32::Foundation::SYSTEMTIME;
        let date = SYSTEMTIME {
            wYear: 2024,
            wMonth: 2,
            wDay: 29,
            wDayOfWeek: 4,
            ..Default::default()
        };
        for (units, offset) in [(MeasurementSystem::Us, 4), (MeasurementSystem::Metric, 3)] {
            let month = Card::calendar(date, "12:11", units, 0).calendar.unwrap();
            assert_eq!(
                (month.offset, month.days.len(), month.rows()),
                (offset, 29, 5)
            );
        }
        let long = SYSTEMTIME {
            wYear: 2026,
            wMonth: 8,
            wDay: 1,
            wDayOfWeek: 6,
            ..Default::default()
        };
        assert_eq!(
            Card::calendar(long, "11:00 PM", MeasurementSystem::Us, 0)
                .calendar
                .unwrap()
                .rows(),
            6
        );
    }
    #[test]
    fn widget_layout_marks_only_the_active_choice() {
        use DockWidgetStyle::*;
        for style in [Integrated, Separate, Compact, Dial] {
            let rows = utility_items(&render::Preferences {
                show_weather: true,
                show_clock: true,
                dock_widget_style: style,
                ..Default::default()
            });
            assert_eq!(
                rows.iter()
                    .filter(|i| matches!(i.action, WidgetLayout(_)))
                    .count(),
                4
            );
            assert_eq!(
                rows.iter()
                    .filter(|i| i.checked())
                    .map(|i| i.action)
                    .collect::<Vec<_>>(),
                [WidgetLayout(style)]
            );
        }
    }
    #[test]
    fn shortcut_menu_distinguishes_new_actions_and_swaps() {
        let mut slots: Vec<HubItem> = HubAction::DEFAULTS.map(HubItem::Action).into();
        // A favourite that is no tool can become one, and none is checked.
        slots.push(HubItem::Timer(15));
        let timer = hub_shortcut_items(&slots, 4);
        assert!(timer.iter().all(|i| !i.checked()));
        assert!(timer.iter().any(|i| i.action == Remove));
        assert!(hub_shortcut_items(&slots[..1], 0)
            .iter()
            .all(|i| i.action != Remove));
        let rows = hub_shortcut_items(&slots, 1);
        assert_eq!(
            rows.iter().find(|i| i.checked()).unwrap().action,
            SetShortcut(HubAction::Dictate)
        );
        assert!(rows
            .iter()
            .any(|i| i.action == SetShortcut(HubAction::Search) && i.label == "Swap with Search"));
        assert!(rows
            .iter()
            .any(|i| i.action == SetShortcut(HubAction::Circle) && i.label == "Circle"));
    }
    /// The Dock's own menu, its pages and each item's menu offer exactly
    /// what they should, and every one of them ends on Add App.
    #[test]
    fn dock_menus() {
        let mut prefs = render::Preferences {
            show_clock: true,
            show_weather: true,
            ..Default::default()
        };
        assert_eq!(
            actions(surface_items(&prefs)),
            [
                AddApp,
                Sub(Page::Shortcuts),
                Sub(Page::Widgets),
                AddSpacer,
                AddDivider,
                ToggleClock,
                SetDockWeather(false),
                SyncTaskbar,
                DockSettings
            ]
        );
        let labels: Vec<_> = surface_items(&prefs)
            .iter()
            .map(|i| i.label().to_owned())
            .collect();
        assert_eq!(
            labels,
            [
                "Add App…",
                "Add Shortcut",
                "Add Widget",
                "Add Spacer",
                "Add Divider",
                "Show Clock",
                "Hide Weather",
                "Sync Windows Taskbar",
                "Dock Settings…"
            ]
        );
        assert!(surface_items(&prefs)[5].checked());
        prefs.show_clock = false;
        assert!(!surface_items(&prefs)[5].checked());
        // Every stored shortcut and widget has a row, after Back.
        let shortcuts = shortcut_items(|id| id == platform_win::shortcuts::RECYCLE_BIN);
        assert_eq!(shortcuts[0].action, Back);
        assert_eq!(
            actions(shortcut_items(|_| false))[1..],
            platform_win::storage::SHORTCUTS.map(AddItem)
        );
        assert!(shortcuts[1].checked() && !shortcuts[2].checked());
        assert_eq!(shortcuts[1].label(), "Recycle Bin");
        let widgets = widget_items(|id| id == dock::MEDIA);
        assert_eq!(
            actions(widget_items(|_| false))[1..],
            platform_win::storage::WIDGETS.map(AddItem)
        );
        assert!(widgets[2].checked() && !widgets[1].checked());
        // The bin offers emptying only while it holds something, and the
        // row that empties is a page away, in rose, naming the count.
        assert_eq!(
            actions(shortcut_menu("Recycle Bin", Some(true), true)),
            [Primary, Sub(Page::ConfirmEmpty), Remove, AddApp]
        );
        assert_eq!(
            actions(shortcut_menu("Recycle Bin", Some(false), true)),
            [Primary, Remove, AddApp]
        );
        let confirm = confirm_empty_items("24 items");
        assert_eq!(actions(confirm_empty_items("1 item")), [Back, ConfirmEmpty]);
        assert!(confirm[1].danger && confirm[1].label() == "Empty 24 items");
        assert_eq!(
            shortcut_menu("Downloads", None, true)[0].label(),
            "Open Downloads"
        );
        // A folder kept on the excluded drive cannot be opened.
        assert_eq!(
            actions(shortcut_menu("Documents", None, false)),
            [Remove, AddApp]
        );
        assert_eq!(actions(spacer_menu(true)), [Remove, AddApp]);
        assert_eq!(
            actions(volume_menu(false)),
            [Mute, AudioSettings, Remove, AddApp]
        );
        assert_eq!(volume_menu(true)[0].label(), "Unmute");
        assert_eq!(
            actions(media_menu(true)),
            [Media(1), Media(2), Media(0), OpenHub, Remove, AddApp]
        );
        assert_eq!(media_menu(true)[0].label(), "Pause");
        assert_eq!(media_menu(false)[0].label(), "Play");
        assert_eq!(actions(system_menu()), [Remove, AddApp]);
        // A page takes the first one's place on the same lower edge, and
        // Back restores it.
        let mut m = Menu::new(surface_items(&prefs), Some(CHROME), 0);
        m.y = 100.;
        let (bottom, tall) = (m.y + m.height(), m.height());
        m.page(widget_items(|_| false));
        assert_eq!(m.y + m.height(), bottom);
        assert!(m.height() < tall && m.rows[0].action == Back);
        assert!(m.back() && !m.back());
        assert_eq!((m.y, m.height()), (100., tall));
        assert_eq!(m.height_of(&m.rows), m.height());
        let card = Card::new(
            "Storage",
            vec![
                Line {
                    label: "Ethernet 2".into(),
                    value: "2.5 Gbps".into(),
                    bar: None,
                },
                Line {
                    label: "C:".into(),
                    value: "120 GB free".into(),
                    bar: Some(0.5),
                },
            ],
            (0, 4),
        );
        assert_eq!(card.height(), 38. + 26. + 36. + 10.)
    }
    /// The Capture tile, a Shelf item and a pinned capture each offer
    /// exactly their own rows, under the names the shell uses for them.
    #[test]
    fn capture_shelf_and_pin_menus() {
        let labels = |items: &[Item]| -> Vec<String> {
            items.iter().map(|i| i.label().to_owned()).collect()
        };
        let capture = capture_items([
            "Ctrl+Alt+4",
            "Ctrl+Alt+3",
            "Ctrl+Alt+2",
            "Ctrl+Alt+5",
            "Ctrl+Alt+6",
        ]);
        assert_eq!(
            labels(&capture),
            [
                "Capture Region (Ctrl+Alt+4)",
                "Capture Screen (Ctrl+Alt+3)",
                "Capture Text / OCR (Ctrl+Alt+2)",
                "Record Region (Ctrl+Alt+5)",
                "Record Screen (Ctrl+Alt+6)",
                "Open File Shelf"
            ]
        );
        assert_eq!(
            actions(capture),
            [
                Suite(1),
                Capture(1),
                Capture(2),
                Record(0),
                Record(1),
                OpenShelf
            ]
        );
        // The tile's own menu names the flagship shortcuts first tried.
        assert_eq!(
            labels(&suite_items(1)),
            labels(&capture_items([
                "Ctrl+Shift+4",
                "Ctrl+Shift+3",
                "Ctrl+Shift+2",
                "Ctrl+Shift+5",
                "Ctrl+Shift+6",
            ]))
        );
        assert_eq!(
            labels(&suite_items(0)),
            labels(&voice_items(["Ctrl+Win", "Ctrl+Win+Shift"]))
        );
        // A shortcut another app holds is not promised.
        assert_eq!(
            labels(&capture_items(["", "Ctrl+Alt+3", "", "", "Ctrl+Alt+6"]))[..5],
            [
                "Capture Region",
                "Capture Screen (Ctrl+Alt+3)",
                "Capture Text / OCR",
                "Record Region",
                "Record Screen (Ctrl+Alt+6)"
            ]
        );
        let shot = shelf_items(artifacts::Kind::Shot);
        assert_eq!(
            labels(&shot),
            [
                "Open",
                "Copy",
                "Annotate…",
                "Copy Text (OCR)",
                "Pin to Screen",
                "Reveal in Explorer",
                "Delete"
            ]
        );
        assert_eq!(
            actions(shelf_items(artifacts::Kind::Shot)),
            [Primary, CopyItem, Annotate, CopyText, PinScreen, Location, Delete]
        );
        assert!(shot[6].destructive() && !shot[5].destructive());
        assert_eq!(
            actions(shelf_items(artifacts::Kind::Clip)),
            [Primary, CopyItem, Location, Delete]
        );
        assert_eq!(
            actions(shelf_items(artifacts::Kind::Text)),
            [Primary, CopyItem, Location, Delete]
        );
        // A file is only pointed at: nothing reads or pins it, and taking
        // it off the Shelf says so.
        let file = shelf_items(artifacts::Kind::File);
        assert_eq!(
            labels(&file),
            ["Open", "Copy", "Reveal in Explorer", "Remove from Shelf"]
        );
        assert_eq!(
            actions(shelf_items(artifacts::Kind::Note)),
            [Primary, CopyItem, SpeakItem, Location, Delete]
        );
        assert_eq!(
            actions(shelf_items(artifacts::Kind::Transcript)),
            [Primary, CopyItem, SpeakItem, Location, Delete]
        );
        let voice = voice_items(["Ctrl+Alt+D", "Ctrl+Alt+A"]);
        assert_eq!(
            labels(&voice),
            [
                "Dictate (Ctrl+Alt+D)",
                "Ask Assistant (Ctrl+Alt+A)",
                "Ask with Web Search",
                "Voice Settings…",
            ]
        );
        assert_eq!(
            actions(voice),
            [Suite(0), VoiceAsk, VoiceWebSearch, VoiceSettings]
        );
        let pin = pin_items();
        assert_eq!(
            labels(&pin),
            ["Copy", "Annotate…", "OCR Text", "Save to Shelf", "Close"]
        );
        assert_eq!(
            actions(pin),
            [CopyItem, Annotate, CopyText, ToShelf, ClosePin]
        )
    }
    /// What cannot be had back is pressed twice, and moving away forgets
    /// the first press. A file only leaves the Shelf, so it asks once.
    #[test]
    fn deleting_asks_for_a_second_press() {
        let mut m = Menu::new(shelf_items(artifacts::Kind::Shot), Some(CHROME), 0);
        let last = m.rows.len() - 1;
        assert!(!m.arm(0));
        assert!(m.arm(last));
        assert_eq!(m.selected, last);
        m.update(1., true);
        assert!(!m.arm(last));
        m.navigate(-1);
        m.update(1., true);
        assert!(m.arm(last));
        let mut m = Menu::new(shelf_items(artifacts::Kind::File), Some(CHROME), 0);
        assert!(!m.arm(m.rows.len() - 1));
    }
    /// A shortcut in brackets is drawn as caps, and a plain word is not.
    #[test]
    fn labels_part_into_a_name_and_its_keys() {
        let rows = capture_items(["Ctrl+Alt+4", "", "", "", ""]);
        assert_eq!(rows[0].split(), ("Capture Region", "Ctrl+Alt+4"));
        assert_eq!(rows[1].split(), ("Capture Screen", ""));
        let shot = shelf_items(artifacts::Kind::Shot);
        assert_eq!(shot[3].split(), ("Copy Text (OCR)", ""));
    }
    /// The page that leaves is kept only while it can still be seen.
    #[test]
    fn pages_slide_and_then_let_go_of_the_last() {
        let prefs = render::Preferences::default();
        let mut m = Menu::new(surface_items(&prefs), Some(CHROME), 0);
        let rows = m.rows.len();
        m.page(widget_items(|_| false));
        assert_eq!(m.leaving().len(), rows);
        while m.update(1. / 60., false) {}
        assert!(m.back());
        assert_eq!(m.leaving().len(), WIDGETS.len() + 1);
        while m.update(1. / 60., false) {}
        assert!(m.leaving().is_empty() && m.past.capacity() == 0);
    }
    #[test]
    fn action_sets() {
        let mut a = Application {
            target: "C:/Work/App.exe".into(),
            ..Default::default()
        };
        assert_eq!(
            actions(app_items(&a, true, true)),
            [Primary, New, Admin, Location, Pin]
        );
        a.windows.push((1, 2));
        assert_eq!(
            actions(app_items(&a, true, true)),
            [Primary, New, Admin, Location, Pin, Quit]
        );
        assert_eq!(
            actions(app_items(&a, false, false)),
            [Primary, New, Admin, Pin, Location, Path, Name, Alias, Quit]
        );
        a.source = "MSIX";
        for dock in [false, true] {
            assert!(!actions(app_items(&a, dock, true)).contains(&Admin))
        }
        assert_eq!(
            actions(setting_items("Toggle")),
            [Primary, Settings, Path, Alias]
        );
        assert_eq!(actions(setting_items("Open")), [Settings, Path, Alias]);
        assert_eq!(actions(answer_items(true)), [Rgb, Hex, Hsl, Paste]);
        assert_eq!(
            actions(answer_items(false)),
            [Primary, Expression, Equation, Paste]
        );
        for i in 0..4 {
            assert!(actions(suite_items(i)).contains(&Suite(i)))
        }
    }
}
