//! The picture of the Top Notch in Settings. What plays, the timer, the
//! controls and the favourites are the user's. Sessions, files, tray apps
//! and what is said are made up.
use super::*;
use crate::events::hub_tile;
use crate::widgets::sample::{cover, Set};
use avatar::Mood;
use island::{ConnectorCard, Control, Countdown, HubIcon, HubTile, LivePreview, Player};
use island::{ShelfItem, TrayApp};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A film: how many frames, and how many a second.
const FRAMES: usize = 36;
pub const PACE: f32 = 24.;
/// How many seconds a voice speaks before the first of them.
const LEAD_IN: f32 = 1.2;
/// How finely the picture is searched for the places that take a click.
const FINE: usize = 2;

/// What the Notch is doing.
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
pub enum Scene {
    #[default]
    Rest,
    /// At rest, with an agent that waits.
    Ears,
    Glance,
    Listening,
    Thinking,
    Speaking,
    Searching,
    Recording,
    Lookup,
    Write,
    Open,
}
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(default)]
pub struct Shot {
    pub scene: Scene,
    /// The view of an open panel, and whether the player and the favourites
    /// have been turned round.
    pub tab: usize,
    pub turned: bool,
    /// The pointer is on it.
    pub near: bool,
    pub player: Option<Track>,
    /// Seconds left on a timer, and how many it started with.
    pub timer: Option<(u32, u32)>,
    /// How each control stands now.
    pub controls: Vec<(ControlId, String)>,
    pub hub: Vec<HubItem>,
    /// Names and icons of the Dock's items among the favourites.
    pub pins: Vec<Pin>,
    pub widgets: Vec<(WidgetKind, u8)>,
    /// The voice's lane alone, drawn in this way.
    pub lane: Option<VoiceVisual>,
    /// The frames of what moves, under the picture.
    pub film: bool,
}
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct Track {
    title: String,
    #[serde(default)]
    artist: String,
    playing: bool,
}
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct Pin {
    id: String,
    name: String,
    /// A PNG as a data address.
    icon: Option<String>,
}
/// The picture a data address holds.
pub fn picture_at(address: &str) -> Option<Image> {
    decode_png(&crate::editor_host::base64_decode(address)?)
}
/// A part of the picture that moves, and where under the picture the first
/// of its frames starts.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Strip {
    at: [f32; 4],
    from: f32,
}
pub struct Still {
    pub image: Image,
    pub size: (f32, f32),
    /// Where a click does something, by name.
    pub spots: BTreeMap<String, [f32; 4]>,
    pub frames: usize,
    pub strips: Vec<Strip>,
}
/// A picture and the boxes in it that move. With none it is a picture alone.
pub struct Reel {
    pub size: (f32, f32),
    pub scale: f32,
    pub moves: Vec<[f32; 4]>,
}
impl Reel {
    /// Draw `of` once, and under it the frames of each box, with a `step`
    /// between one and the next.
    pub fn shoot<T>(
        self,
        r: &Renderer,
        of: &mut T,
        draw: impl Fn(&Canvas, &T),
        step: impl Fn(&mut T),
    ) -> Option<Still> {
        let (w, h) = self.size;
        let frames = if self.moves.is_empty() { 0 } else { FRAMES };
        let mut tall = h;
        let strip = |at: [f32; 4]| {
            let from = tall;
            tall += at[3] * frames as f32;
            Strip { at, from }
        };
        let strips: Vec<_> = self.moves.into_iter().map(strip).collect();
        let image = r.snapshot(w, tall, self.scale, |c| {
            // One box of it, laid at `y` in the picture.
            let lay = |of: &T, [x, top, w, h]: [f32; 4], y: f32| {
                c.clip(0., y, w, h, || c.local(-x, y - top, 1., || draw(c, of)))
            };
            lay(of, [0., 0., w, h], 0.);
            for i in 0..frames {
                for strip in &strips {
                    lay(of, strip.at, strip.from + strip.at[3] * i as f32)
                }
                step(of)
            }
        });
        Some(Still {
            image: image.ok()?,
            size: self.size,
            spots: BTreeMap::new(),
            frames,
            strips,
        })
    }
}

/// Speech as the analyser hears it: three formants that wander, in
/// syllables.
pub fn speech(t: f32) -> ([f32; 28], f32) {
    let syllable = (t * 11.).sin().max(0.).powf(0.6);
    let loud = 0.9 * syllable * (0.55 + 0.45 * (t * 2.3).sin().abs());
    let bands = std::array::from_fn(|i| {
        let x = (i as f32 + 0.5) / 28.;
        let near = |c: f32, r: f32| (-((x - c) / r).powi(2)).exp();
        let voice = near(0.2 + 0.06 * (t * 3.).sin(), 0.1)
            + 0.8 * near(0.46 + 0.1 * (t * 2.1).cos(), 0.1)
            + 0.5 * near(0.74, 0.09);
        (loud * voice * (0.8 + 0.2 * (i as f32 * 2.1 + t * 9.).sin())).clamp(0., 1.)
    });
    (bands, (loud * 0.72).clamp(0., 1.))
}
/// Move on by `seconds`, and speak meanwhile where there is a voice.
fn play(n: &mut Island, clock: &mut f32, seconds: f32) {
    let to = *clock + seconds;
    let voice = matches!(n.mood, Mood::Listening | Mood::Speaking) && !n.recording;
    while *clock < to {
        if voice {
            let (bands, level) = speech(*clock);
            (n.spectrum, n.energy) = (Some(bands), Some(level))
        }
        n.update(1. / 60., false);
        *clock += 1. / 60.
    }
}
fn said(label: &str, text: &str, interim: &str, style: &str) -> LivePreview {
    LivePreview {
        label: label.into(),
        text: text.into(),
        interim: interim.into(),
        style: style.into(),
        streaming: label == "Live dictation",
    }
}
/// Set the scene for a voice.
fn speak(n: &mut Island, scene: Scene, p: &Preferences) {
    n.state = State::Active;
    n.elapsed = 18.;
    let style = n.style_label;
    let preview = match scene {
        Scene::Thinking => {
            n.mood = Mood::Thinking;
            n.asking = true;
            said("Voice Ask", "Where can I change my shortcuts?", "", style)
        }
        Scene::Searching => {
            n.mood = Mood::Searching;
            n.asking = true;
            said("Web Ask", "What changed in the latest release?", "", style)
        }
        Scene::Speaking => {
            n.mood = Mood::Speaking;
            n.asking = true;
            said(
                "Assistant reply",
                "They are in Voice & Assistant.",
                "",
                style,
            )
        }
        Scene::Recording => {
            (n.recording, n.elapsed) = (true, 14.);
            return;
        }
        Scene::Lookup => {
            n.mood = Mood::Searching;
            n.asking = true;
            n.connector = Some(ConnectorCard::Read(vec![
                (Brand::GitHub, "GitHub".into()),
                (Brand::Context7, "Context7".into()),
            ]));
            LivePreview {
                streaming: true,
                ..said(
                    "Voice Ask",
                    "Two open pull requests touch the release notes.",
                    "",
                    style,
                )
            }
        }
        Scene::Write => {
            n.mood = Mood::Idle;
            n.asking = true;
            n.connector = Some(ConnectorCard::Write {
                brand: Brand::Slack,
                name: "Slack".into(),
                summary: "Send message to #sable-releases".into(),
            });
            said(
                "Assistant reply",
                "The release notes are ready for review.",
                "",
                style,
            )
        }
        _ => said(
            "Live dictation",
            "Send the design review to the team",
            "before Friday",
            style,
        ),
    };
    let hidden = p.screen_context_excluded_apps.iter().any(|a| a == "code");
    n.context_badge = match p.screen_context_mode {
        ScreenContextMode::Off => "",
        _ if hidden => "Protected",
        _ => "VS Code",
    }
    .into();
    if p.voice_live_preview || n.connector.is_some() {
        n.fallback_hint = voice::local::label_and_fallback(p).1;
        n.live_preview = Some(preview)
    }
}
/// A favourite of the user's, with what the page knows of it.
fn tile(item: &HubItem, shot: &Shot) -> HubTile {
    let state = |id| {
        shot.controls
            .iter()
            .find(|c| c.0 == id)
            .map(|c| c.1.clone())
    };
    hub_tile(item, state, |id| {
        let pin = shot.pins.iter().find(|p| p.id == id);
        let icon = pin.and_then(|p| picture_at(p.icon.as_deref()?));
        (
            pin.map(|p| p.name.clone()),
            icon.map_or(HubIcon::Glyph(Glyph::External), |i| {
                HubIcon::Image(i.into())
            }),
        )
    })
}
fn shelf() -> Vec<ShelfItem> {
    [
        ("Shot", "Poster", Glyph::Camera),
        ("Clip", "First take", Glyph::Film),
        ("File", "Outline", Glyph::File),
        ("Note", "Colors", Glyph::Memo),
        ("Shot", "Palette", Glyph::Camera),
    ]
    .into_iter()
    .zip(1..)
    .map(|((tag, title, glyph), id)| ShelfItem {
        id,
        tag,
        title: title.into(),
        thumb: matches!(tag, "Shot" | "Clip").then(cover),
        glyph,
        pile: false,
        detail: if tag == "Clip" {
            "0:14".into()
        } else {
            String::new()
        },
    })
    .collect()
}
fn tray() -> Vec<TrayApp> {
    ["Cloud sync", "Audio tools", "Messages", "Backup"]
        .map(|name| TrayApp {
            name: name.into(),
            status: "System tray".into(),
            icon: None,
        })
        .into()
}

/// The Notch in one scene, as it has come to rest there.
fn set_up(r: &Renderer, set: &Set, hue: u32, shot: &Shot) -> Island {
    let p = &set.prefs;
    let mut n = Island::default();
    App::style_island(&mut n, p, hue);
    n.readout = weather::readout(
        p,
        set.weather.as_ref(),
        native::clock_text(set.now.wHour, set.now.wMinute, p.clock_format),
        native::date_text(&set.now),
    );
    let placed = |place: fn(&Placement) -> bool| -> Vec<_> {
        let stands = |id| shot.controls.iter().find(|c| c.0 == id);
        let ids = p.placed(place).into_iter().filter_map(stands);
        ids.map(|(id, v)| (settings::slot(*id), id.label().into(), v.clone()))
            .collect()
    };
    (n.controls, n.drawer) = (placed(|c| c.notch), placed(|c| c.drawer));
    n.hub = shot.hub.iter().map(|item| tile(item, shot)).collect();
    if let Some(track) = &shot.player {
        n.set_player(Player {
            title: track.title.clone(),
            artist: track.artist.clone(),
            rate: if track.playing { 1. } else { 0. },
            duration: 232.,
            position: 91.,
            seek: true,
            buttons: [true; 3],
            ..Default::default()
        })
    }
    if let Some((seconds, total)) = shot.timer.filter(|_| p.notch_timer) {
        n.readout.countdown = Some(Countdown {
            id: 1,
            seconds,
            total,
        })
    }
    if shot.near {
        n.hover.target = Some(Control::Expand)
    }
    match shot.scene {
        Scene::Rest => {}
        Scene::Ears => agents(&mut n, set),
        Scene::Glance => n.state = State::Glance,
        Scene::Open => {
            n.state = State::Expanded;
            n.tab = shot.tab.min(4);
            n.alternate_hub = shot.turned;
            match n.tab {
                0 => {
                    let new = |(kind, face): &(WidgetKind, u8)| {
                        let face = Some(*face);
                        Widget::new(*kind, WidgetSize::Medium, face, &set.sources())
                    };
                    let widgets = shot.widgets.iter().take(HUB_WIDGETS).map(new);
                    n.widgets = widgets.map(|w| hub_widget(&w)).collect()
                }
                1 => n.shelf = shelf(),
                3 => agents(&mut n, set),
                4 => n.tray.rows = tray(),
                _ => {}
            }
        }
        voice => speak(&mut n, voice, p),
    }
    if let Some(visual) = shot.lane {
        n.voice = visual
    }
    // Its words are wrapped once it has the room for them, and take theirs
    // after that.
    n.update(1., true);
    let _ = r.snapshot(1., 1., 1., |c| n.measure_preview(c));
    n.update(1., true);
    n
}
fn agents(n: &mut Island, set: &Set) {
    let now = set.ms / 1000;
    n.agents.now = now;
    if !n.agents.paused {
        n.agents.rows = side::sample::sessions(now, set.prefs.agent_activity).into()
    }
}
/// The boxes that answer a click with something the page can show.
fn spots(n: &Island, (l, t): (f32, f32), (w, h): (f32, f32)) -> BTreeMap<String, [f32; 4]> {
    let mut found: BTreeMap<String, [f32; 4]> = BTreeMap::new();
    for y in (1..h as usize).step_by(FINE).map(|y| y as f32) {
        for x in (1..w as usize).step_by(FINE).map(|x| x as f32) {
            let name = match n.control(l + x, t + y) {
                Some(Control::Tab(i)) => format!("tab{i}"),
                Some(Control::SwitchHub) => "turn".into(),
                Some(Control::VoiceEngine) => "engine".into(),
                Some(Control::VoiceStyle) => "style".into(),
                _ => continue,
            };
            let b = found.entry(name).or_insert([x, y, x, y]);
            *b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)]
        }
    }
    for b in found.values_mut() {
        *b = [b[0], b[1], b[2] - b[0], b[3] - b[1]]
    }
    found
}
/// What stands on the Notch's body, and nothing of the body: the page draws
/// that itself, so that it can open and close there too.
pub fn picture(
    r: &Renderer,
    set: &Set,
    (palette, hue): (Palette, u32),
    shot: &Shot,
    scale: f32,
) -> Option<Still> {
    let mut n = set_up(r, set, hue, shot);
    let (w, h) = n.surface_size();
    let (l, t) = (250. - w / 2., island::GAP * n.float.x);
    let spots = if n.state == State::Expanded {
        spots(&n, (l, t), (w, h))
    } else {
        BTreeMap::new()
    };
    let voice = n.state == State::Active;
    let head = State::Active.size().1.min(h);
    // The lane alone, or the head and the light on the foot under it.
    let (at, moves) = match shot.lane.map(|_| n.lane_box()) {
        Some((x, y, w, h)) => ([x - l, y, w, h], vec![[0., 0., w, h]]),
        None if h > head => (
            [0., 0., w, h],
            vec![[0., 0., w, head], [0., h - 12., w, 12.]],
        ),
        None => ([0., 0., w, h], vec![[0., 0., w, h]]),
    };
    let mut clock = 0.;
    if voice {
        play(&mut n, &mut clock, LEAD_IN)
    }
    let reel = Reel {
        size: (at[2], at[3]),
        scale,
        moves: if voice && shot.film { moves } else { vec![] },
    };
    let draw = |c: &Canvas, (n, _): &(Island, f32)| {
        c.local(-l - at[0], -t - at[1], 1., || n.draw_content(c, palette))
    };
    let still = reel.shoot(r, &mut (n, clock), draw, |(n, clock)| {
        play(n, clock, 1. / PACE)
    })?;
    Some(Still { spots, ..still })
}
