//! The laws of what Ask may do, held against a stand-in for the whole PC. It
//! writes down every change it is asked for, and changes nothing but itself.
//! What touches Sable's own settings runs in a process of its own, with a
//! data folder of its own.
use super::{
    pc::{Front, Pc, Put, Seen, Shown, Stands, Stood, Window, Windows},
    *,
};
use crate::{
    desktop::{Ended, Forced, Leaving},
    media::asks::{Answer, Back, Playing, State as Plays, Which},
    settings_held::apart,
};
use hardware::{AudioDevice, MediaKey};
use platform_win::hands::{self, Care, Found, Item, Kind, Risk, State as Control, Terms, View};
use sound::{Flow, Headset, Heard, Moved, Roles, Source, Want, Why};
use std::{
    result::Result,
    sync::{mpsc::channel, Mutex},
};
use voice::acts::{Class, Key, Level, Music, Of, Place, Power, Step, Then, Work};

mod controls;
mod inside;
mod players;
mod session;
mod web;

/// The pretended PC as it stands.
#[derive(Default)]
struct Room {
    apps: Vec<discovery::Application>,
    front: Front,
    stands: Vec<(Window, Stands)>,
    /// What is in the window of Discord, and the number of its last list.
    controls: Vec<Item>,
    list: u32,
    /// Windows has put the app to sleep.
    asleep: bool,
    /// The title of that window, and what is in its fields.
    title: String,
    texts: std::collections::HashMap<String, String>,
    /// The person touches the keyboard after so many letters.
    touch: Option<usize>,
    /// It is the stop that ends the letters, and no key of theirs.
    stops: Option<Stop>,
    /// How often the person was shown in which window Sable works.
    line: usize,
    level: f32,
    muted: bool,
    silent: bool,
    devices: Vec<AudioDevice>,
    headsets: Vec<Headset>,
    playing: Option<Playing>,
    /// Players beside that one.
    others: Vec<Playing>,
    juke: players::Juke,
    browsers: web::Browsers,
    /// Settings that were changed, by the number of the change.
    settings: Vec<(u64, &'static str, tune::Value)>,
    /// Nothing follows what is asked, as where an app hangs.
    stuck: bool,
    /// The next change lands beside what was asked, and is told as unseen.
    misses: bool,
    /// The person says no the next time Windows itself asks.
    declines: bool,
    /// How long until the PC is to shut down.
    leaves: Option<Duration>,
    /// Everything that was asked to change.
    log: Vec<String>,
}
const SCREEN: [i32; 4] = [0, 0, 1920, 1080];
const ACTS: Care = Care::Ask(Risk::Acts);
fn control(n: u16, kind: Kind, name: &str, state: Control, care: Care) -> Item {
    Item {
        n,
        kind,
        name: name.into(),
        state,
        care,
        leads: None,
    }
}
#[derive(Clone, Default)]
struct Stand(Arc<Mutex<Room>>);
impl Stand {
    fn new() -> Self {
        let app = |name: &str, window: Option<usize>| discovery::Application {
            id: name.into(),
            name: name.into(),
            target: format!(r"C:\Apps\{name}.exe"),
            executable: format!(r"c:\apps\{}.exe", name.to_lowercase()),
            source: "Start Menu",
            windows: window.map(|w| (w, 7)).into_iter().collect(),
            ..Default::default()
        };
        let device = |id: &str, name: &str, default| AudioDevice {
            id: id.into(),
            name: name.into(),
            default,
        };
        let stand = Self::default();
        *stand.room() = Room {
            apps: vec![
                app("Discord", Some(1)),
                app("Spotify", Some(2)),
                app("Steam", None),
                app("Sublime Text", None),
                app("Sublime Merge", None),
            ],
            front: Front::at((9, 9), 0),
            stands: vec![
                ((1, 7), Stands(Shown::Normal, [100, 100, 900, 700])),
                ((2, 7), Stands(Shown::Full, SCREEN)),
            ],
            controls: vec![
                control(1, Kind::Switch, "Mute", Control::Off, Care::Free),
                control(2, Kind::Field, "Message", Control::Empty, Care::Free),
                control(3, Kind::Button, "Send", Control::None, ACTS),
                control(4, Kind::Button, "Delete", Control::None, ACTS),
                control(5, Kind::Button, "Emoji", Control::None, Care::Free),
            ],
            title: "@Anna - Discord".into(),
            level: 0.4,
            devices: vec![
                device("a", "Speakers (Desk)", true),
                device("b", "Headphones (Studio)", false),
            ],
            headsets: vec![Headset {
                id: "h".into(),
                name: "WH-1000".into(),
                connected: false,
            }],
            playing: Some(Playing {
                player: "Spotify.exe".into(),
                title: "Blue".into(),
                state: Plays::Playing,
                ..Default::default()
            }),
            ..Default::default()
        };
        stand
    }
    fn room(&self) -> std::sync::MutexGuard<'_, Room> {
        self.0.lock().unwrap()
    }
    fn note(&self, what: impl Into<String>) {
        self.room().log.push(what.into())
    }
    fn log(&self) -> Vec<String> {
        std::mem::take(&mut self.room().log)
    }
    fn heard(&self) -> Heard {
        let room = self.room();
        Heard {
            device: "a".into(),
            session: String::new(),
            level: room.level,
            muted: room.muted,
        }
    }
}
impl Pc for Stand {
    fn windows(&self, apps: &mut Vec<discovery::Application>) {
        if let Some(pc) = web::real(self) {
            return pc.windows(apps);
        }
        for app in apps {
            let room = self.room();
            let now = room.apps.iter().find(|a| a.id == app.id);
            app.windows = now.map_or(vec![], |a| a.windows.clone())
        }
    }
    fn programs(&self) -> Vec<String> {
        vec!["Discord".into(), "Spotify".into()]
    }
    fn front(&self) -> Front {
        if let Some(pc) = web::real(self) {
            return pc.front();
        }
        self.room().front
    }
    fn start(&self, app: &discovery::Application) -> bool {
        self.note(format!("start {}", app.name));
        let mut room = self.room();
        if !room.stuck {
            let there = room.apps.iter_mut().find(|a| a.id == app.id);
            there.unwrap().windows = vec![(50, 7)];
            room.front = Front::at((50, 7), 0)
        }
        true
    }
    fn forward(&self, window: Window) -> bool {
        self.note(format!("forward {}", window.0));
        if let Some(pc) = web::real(self) {
            return pc.forward(window);
        }
        let mut room = self.room();
        if !room.stuck {
            room.front = Front::at(window, 0)
        }
        true
    }
    fn stands(&self, window: Window) -> Option<Stands> {
        let room = self.room();
        let known = room.stands.iter().find(|(w, _)| *w == window);
        known.map(|(_, stands)| *stands)
    }
    fn place(&self, window: Window, to: Place) -> Result<Put, hands::Why> {
        let was = self.stands(window).ok_or(hands::Why::Gone)?;
        let [_, _, right, bottom] = SCREEN;
        let is = match to {
            Place::Minimized => Stands(Shown::Small, was.1),
            Place::Maximized => Stands(Shown::Full, SCREEN),
            Place::Left => Stands(Shown::Normal, [0, 0, right / 2, bottom]),
            Place::Right => Stands(Shown::Normal, [right / 2, 0, right, bottom]),
            Place::NextScreen => return Err(hands::Why::OneScreen),
            _ => Stands(Shown::Normal, was.1),
        };
        if is == was {
            return Ok(Put::Already);
        }
        self.note(format!("place {} {to:?}", window.0));
        let mut room = self.room();
        let back = Stood::Told(window, was);
        if room.stuck {
            return Ok(Put::Unseen(back));
        }
        let there = room.stands.iter_mut().find(|(w, _)| *w == window);
        there.unwrap().1 = is;
        Ok(Put::Done(back))
    }
    fn put_back(&self, stood: &Stood) -> Result<Put, hands::Why> {
        let Stood::Told(window, was) = stood else {
            panic!("a real window")
        };
        self.note(format!("put back {} {:?}", window.0, was.0));
        let now = self.stands(*window).ok_or(hands::Why::Gone)?;
        let mut room = self.room();
        let there = room.stands.iter_mut().find(|(w, _)| w == window);
        there.unwrap().1 = *was;
        Ok(Put::Done(Stood::Told(*window, now)))
    }

    fn look(&self, window: Window, word: Option<&str>, _: &Terms) -> Result<View, hands::Why> {
        let mut room = self.room();
        // It wakes once its window is in front.
        room.asleep &= room.front.window != window;
        if room.asleep {
            return Err(hands::Why::Asleep);
        }
        room.list += 1;
        let has = |i: &&Item| word.is_none_or(|w| i.name.contains(w));
        let mut items: Vec<_> = room.controls.iter().filter(has).cloned().collect();
        let matched = !items.is_empty();
        if !matched {
            items = room.controls.clone()
        }
        Ok(View {
            id: room.list,
            title: room.title.clone(),
            items,
            left_out: 0,
            matched,
        })
    }
    fn find(
        &self,
        window: Window,
        name: &str,
        kind: Kind,
        terms: &Terms,
    ) -> Result<Found, hands::Why> {
        let mut view = self.look(window, None, terms)?;
        view.items.retain(|i| i.name == name && i.kind == kind);
        Ok(match view.items.len() {
            0 => Found::Missing,
            1 => Found::One(view),
            _ => Found::Many(view),
        })
    }
    fn work(
        &self,
        view: u32,
        on: u16,
        work: &hands::Work,
        yes: Option<&hands::Asked>,
        terms: &Terms,
    ) -> Result<hands::Worked, hands::Why> {
        use hands::{Change, Work, Worked};
        let mut room = self.room();
        // As the hands do it: a yes leads to the control it was given for,
        // and to no other, whatever the list is by now.
        let on = match yes {
            Some(asked) => asked.control[0] as u16,
            None if view != room.list => return Err(hands::Why::Old),
            None => on,
        };
        let at = room.controls.iter().position(|i| i.n == on);
        let at = at.ok_or(hands::Why::Changed)?;
        let item = room.controls[at].clone();
        let name = item.name;
        let words = matches!(work, Work::Write(text) if !text.is_empty());
        let moved = words && terms.window.as_ref() != Some(&room.title);
        let care = match item.care {
            Care::Free if moved => Care::Ask(Risk::Moved),
            care => care,
        };
        if let Care::Ask(risk) = care {
            let mut alike = room.controls.iter().filter(|i| i.name == name);
            let nth = alike.clone().position(|i| i.n == on);
            let now = hands::Asked {
                app: hands::App { window: 1, pid: 7 },
                control: vec![on as i32],
                name: name.clone(),
                kind: item.kind,
                risk,
                work: work.clone(),
                window: room.title.clone(),
                twin: alike.nth(1).and(nth).map(|n| hands::Twin::Nth(n + 1, 2)),
                holds: room.texts.get(&name).cloned(),
                leads: item.leads,
            };
            if yes != Some(&now) {
                return Ok(Worked::Asks(Box::new(now)));
            }
        }
        if let Work::Write(_) = work {
            let view = room.list;
            return Ok(Worked::Keys { name, view, on });
        }
        let now = match work {
            Work::Switch(true) => Control::On,
            Work::Switch(false) => Control::Off,
            _ => item.state.clone(),
        };
        if matches!(work, Work::Switch(_)) && now == item.state {
            return Ok(Worked::Already { name });
        }
        room.log.push(format!("{work:?} {name}"));
        if room.stuck {
            return Ok(Worked::Unseen { name });
        }
        let back = match work {
            Work::Switch(on) => Some(Work::Switch(!on)),
            _ => None,
        };
        let change = match work {
            Work::Switch(_) => Change::State {
                before: item.state.word().into(),
                after: now.word().into(),
            },
            _ => Change::Opened,
        };
        room.controls[at].state = now;
        if name == "Send" {
            room.texts.clear()
        }
        if name == "Anna" {
            room.title = "@Anna - Discord".into()
        }
        Ok(Worked::Seen { name, change, back })
    }
    fn holds(
        &self,
        _: Window,
        fields: &[(String, Kind)],
        _: &Terms,
    ) -> Result<Vec<Option<String>>, hands::Why> {
        let room = self.room();
        let there = |name: &String| room.controls.iter().any(|i| i.name == *name);
        let text = |name: &String| room.texts.get(name).cloned().unwrap_or_default();
        let held = |(name, _): &(String, Kind)| there(name).then(|| text(name));
        Ok(fields.iter().map(held).collect())
    }
    fn type_in(
        &self,
        view: u32,
        on: u16,
        text: &str,
        _: Option<&hands::Asked>,
        _: &Terms,
    ) -> Result<hands::Worked, hands::Why> {
        use hands::{Change, Work, Worked};
        let mut room = self.room();
        assert_eq!(view, room.list);
        let at = room.controls.iter().position(|i| i.n == on).unwrap();
        let name = room.controls[at].name.clone();
        if let Some(typed) = room.touch.take() {
            let begun: String = text.chars().take(typed).collect();
            room.texts.insert(name, begun);
            if let Some(stop) = room.stops.take() {
                stop.stop()
            }
            return Ok(Worked::Stopped { typed });
        }
        room.controls[at].state = Control::Full;
        room.texts.insert(name.clone(), text.into());
        room.log.push(format!("type {text:?} into {name}"));
        Ok(Worked::Seen {
            name,
            change: Change::State {
                before: "empty".into(),
                after: "has text".into(),
            },
            back: Some(Work::Write(String::new())),
        })
    }
    fn appears(&self, _: Window, name: &str, _: &Terms) -> Result<bool, hands::Why> {
        Ok(self.room().controls.iter().any(|i| i.name == name))
    }
    fn title(&self, window: Window) -> String {
        web::title(self, window).unwrap_or_else(|| self.room().title.clone())
    }
    fn works(&self, _: Window) {
        self.room().line += 1
    }
    fn same(&self, _: &Seen) -> bool {
        true
    }
    fn close(&self, leaving: &Leaving) -> (Outcome, Option<Ended>) {
        self.quit(leaving)
    }
    fn quit(&self, leaving: &Leaving) -> (Outcome, Option<Ended>) {
        self.note(format!("quit {}", leaving.name));
        let mut room = self.room();
        let there = room.apps.iter_mut().find(|a| a.name == leaving.name);
        if let Some(app) = there {
            app.windows.clear()
        }
        // It started by itself again: nobody looks at that here.
        (done(format!("{} is closed", leaving.name)), None)
    }
    fn force(&self, leaving: &Leaving) -> Result<(String, Forced), Outcome> {
        let asks = format!("Force quit {}?", leaving.name);
        Ok((asks, Forced::sample(leaving.name)))
    }
    fn end(&self, forced: Forced) -> (Outcome, Option<Ended>) {
        self.note(format!("end {}", forced.label()));
        (done("ended".into()), None)
    }
    fn find_in(&self, window: Window, text: &str, _: &Terms) -> Result<hands::Worked, hands::Why> {
        use hands::{Change, Worked};
        self.note(format!("find {text:?} in {}", window.0));
        let mut room = self.room();
        if let Some(typed) = room.touch.take() {
            if let Some(stop) = room.stops.take() {
                stop.stop()
            }
            return Ok(Worked::Stopped { typed });
        }
        let name = "Find".to_owned();
        Ok(match room.stuck {
            true => Worked::Unseen { name },
            false => Worked::Seen {
                name,
                change: Change::Opened,
                back: None,
            },
        })
    }

    fn heard(&self, source: &Source) -> Result<Vec<Heard>, Why> {
        match source {
            Source::App(_) if self.room().silent => Err(Why::Silent),
            _ => Ok(vec![self.heard()]),
        }
    }
    fn sound(&self, source: &Source, want: Want) -> Result<sound::Change, Why> {
        let of = match source {
            Source::Pc => "pc".to_owned(),
            Source::Microphone => "microphone".into(),
            Source::App(id) => id.name.clone(),
        };
        if matches!(source, Source::App(_)) && self.room().silent {
            return Err(Why::Silent);
        }
        let before = vec![self.heard()];
        {
            let mut room = self.room();
            room.log.push(format!("sound {of} {want:?}"));
            if !room.stuck {
                match want {
                    Want::To(n) => room.level = n as f32 / 100.,
                    Want::By(n) => room.level = (room.level + n as f32 / 100.).clamp(0., 1.),
                    Want::Of(n) => room.level *= n as f32 / 100.,
                    Want::Mute(on) => room.muted = on,
                }
            }
        }
        let after = vec![self.heard()];
        let change = sound::Change { before, after };
        let mut room = self.room();
        match std::mem::take(&mut room.misses) || room.stuck {
            true => Err(Why::Unseen(change)),
            false => Ok(change),
        }
    }
    fn sound_back(&self, change: &sound::Change) -> Result<sound::Change, Why> {
        let before = vec![self.heard()];
        let mut room = self.room();
        room.log.push("sound back".into());
        room.level = change.before[0].level;
        room.muted = change.before[0].muted;
        Ok(sound::Change {
            before,
            after: change.before.clone(),
        })
    }
    fn devices(&self, _: Flow) -> Vec<AudioDevice> {
        self.room().devices.clone()
    }
    fn roles(&self, _: Flow) -> Roles {
        let room = self.room();
        let now = room.devices.iter().find(|d| d.default);
        [0, 1, 2].map(|_| now.map(|d| d.id.clone()))
    }
    fn use_device(&self, flow: Flow, id: &str) -> Result<Moved, Why> {
        let before = self.roles(flow);
        self.note(format!("device {id}"));
        for d in &mut self.room().devices {
            d.default = d.id == id
        }
        let after = self.roles(flow);
        Ok(Moved {
            flow,
            before: if before == after {
                [const { None }; 3]
            } else {
                before
            },
            after,
        })
    }
    fn device_back(&self, moved: &Moved) -> Result<Moved, Why> {
        self.use_device(moved.flow, moved.before[0].as_deref().unwrap())
    }
    fn headsets(&self) -> Vec<Headset> {
        self.room().headsets.clone()
    }
    fn connect(&self, id: &str, on: bool, _: &Stop) -> Result<bool, Why> {
        self.note(format!("connect {id} {on}"));
        let mut room = self.room();
        if room.stuck {
            return Err(Why::Late);
        }
        let Some(at) = room.headsets.iter().position(|h| h.id == id) else {
            return Err(Why::NoDevice);
        };
        let turned = room.headsets[at].connected != on;
        room.headsets[at].connected = on;
        let name = format!("Headphones ({})", room.headsets[at].name);
        room.devices.retain(|d| d.id != id);
        if on {
            room.devices.push(AudioDevice {
                id: id.into(),
                name,
                default: false,
            })
        }
        Ok(turned)
    }

    fn players(&self, _: &Stop) -> Vec<Playing> {
        players::all(self)
    }
    fn in_player(
        &self,
        window: Window,
        parts: &'static platform_win::players::Parts,
        order: hands::player::Order,
        terms: &Terms,
        still: &hands::player::Still,
    ) -> Result<hands::player::Said, hands::Why> {
        players::in_player(self, window, parts, order, terms, still)
    }
    fn show_in(&self, app: &discovery::Application, link: &str, _: &Stop) -> bool {
        self.note(format!("show {link}"));
        // It comes in front by itself.
        let window = app.windows.first().copied();
        window.is_some_and(|window| {
            self.room().front = Front::at(window, 0);
            true
        })
    }
    fn known(
        &self,
        words: &str,
        of: super::players::lookup::Of,
        _: &Stop,
    ) -> (Vec<super::players::lookup::Known>, bool) {
        (players::known(self, words, of), true)
    }
    fn player(&self, which: &Which, key: Key, stop: &Stop) -> Answer {
        let is = |p: &Playing| match which {
            Which::Any => true,
            Which::Named(app) => app.plays_as(&p.player),
            Which::This(player) => p.player == *player,
        };
        let Some(mut now) = self.players(stop).into_iter().find(is) else {
            return Answer::NoPlayer;
        };
        let bar = matches!(
            key,
            Key::Seek(_) | Key::Skip(_) | Key::Shuffle(_) | Key::Favourite(_)
        ) || matches!(key, Key::RepeatOff | Key::RepeatOne | Key::RepeatAll);
        if bar && self.room().juke.closed {
            return Answer::NotOffered(now);
        }
        let state = match key {
            Key::Now => return Answer::Already(now),
            Key::Pause => Plays::Paused,
            _ => Plays::Playing,
        };
        if matches!(key, Key::Pause | Key::Play) && now.state == state {
            return Answer::Already(now);
        }
        self.note(format!("player {key:?}"));
        if self.room().stuck {
            return Answer::Unsure(now);
        }
        now.state = state;
        if key == Key::Next {
            now.title.push_str(" again")
        }
        {
            let mut room = self.room();
            let room = &mut *room;
            let mut all = room.playing.iter_mut().chain(&mut room.others);
            let there = all.find(|p| p.player == now.player);
            *there.unwrap() = now.clone()
        }
        let back = match key {
            Key::Pause => Some(Key::Play),
            Key::Play => Some(Key::Pause),
            Key::Next => Some(Key::Previous),
            _ => None,
        };
        Answer::Done {
            back: back.map(|back| Back {
                player: now.player.clone(),
                key: back,
                title: (key == Key::Next).then(|| now.title.clone()),
            }),
            now,
        }
    }
    fn sounds(&self) -> bool {
        !self.room().silent
    }
    fn media_key(&self, key: MediaKey) -> bool {
        self.note(format!("key {key:?}"));
        self.room().silent = true;
        true
    }

    fn setting(&self, s: &'static tune::Setting) -> tune::Outcome {
        tune::Outcome::Read {
            says: format!("{}: 60%.", s.title),
        }
    }
    fn change(
        &self,
        s: &'static tune::Setting,
        to: &tune::Value,
        yes: bool,
        _: &Stop,
    ) -> tune::Outcome {
        if s.risk == tune::Risk::Never {
            return tune::Outcome::Page {
                says: "yours".into(),
                page: Some(s.page()),
                opened: true,
            };
        }
        // To stay on is asked of nobody.
        if s.risk == tune::Risk::Ask && !yes && *to != tune::Value::Minutes(0) {
            return tune::Outcome::Ask {
                asks: format!("{}?", s.title),
                yes: "Yes".into(),
            };
        }
        self.note(format!("change {} {to:?} yes={yes}", s.id));
        let mut room = self.room();
        let number = room.settings.len() as u64 + 1;
        room.settings.push((number, s.id, to.clone()));
        if std::mem::take(&mut room.misses) {
            return tune::Outcome::Unseen {
                says: "Nobody can tell.".into(),
                change: Some(number),
            };
        }
        tune::Outcome::Changed {
            says: format!("{} is changed.", s.title),
            change: (s.kind != tune::Kind::Action).then_some(number),
            returns: s.returns.then_some(tune::RETURNS),
        }
    }
    fn undo(&self, change: u64, _: &Stop) -> tune::Outcome {
        self.note(format!("undo {change}"));
        if std::mem::take(&mut self.room().declines) {
            return tune::Outcome::Not {
                says: "It was not changed: you said no.".into(),
            };
        }
        tune::Outcome::Changed {
            says: "It is as it was.".into(),
            change: None,
            returns: None,
        }
    }
    fn keep(&self, change: u64) -> bool {
        self.note(format!("keep {change}"));
        true
    }
    fn leaves_in(&self) -> Option<Duration> {
        self.room().leaves
    }
    fn page(&self, address: &str) -> bool {
        self.open(address)
    }
    fn open(&self, what: &str) -> bool {
        self.note(format!("open {what}"));
        let stuck = self.room().stuck;
        let opened = !stuck && what.starts_with("https:") && web::opens(self);
        let mut room = self.room();
        if !stuck && !opened {
            room.front = Front::at((60, 7), 0)
        }
        true
    }
    fn browser(&self) -> Option<String> {
        web::browser(self)
    }
    fn browse(&self, app: &discovery::Application, what: &str) -> bool {
        web::browse(self, app, what)
    }
    fn steer(
        &self,
        window: Window,
        what: hands::browser::Steer,
        terms: &Terms,
    ) -> Result<hands::browser::Steered, hands::Why> {
        web::steer(self, window, what, terms)
    }
    fn private(&self, window: Window, inside: bool, terms: &Terms) -> Result<bool, hands::Why> {
        web::private(self, window, inside, terms)
    }
    fn tabs(&self, window: Window, terms: &Terms) -> Result<Vec<String>, hands::Why> {
        web::tabs(self, window, terms)
    }
    fn close_tab(
        &self,
        window: Window,
        name: Option<&str>,
        terms: &Terms,
    ) -> Result<hands::browser::Closed, hands::Why> {
        web::close_tab(self, window, name, terms)
    }
    fn tab(
        &self,
        window: Window,
        to: &hands::browser::To,
        terms: &Terms,
    ) -> Result<hands::browser::Tab, hands::Why> {
        web::tab(self, window, to, terms)
    }
    fn first(
        &self,
        window: Window,
        address: &str,
        mark: &str,
        terms: &Terms,
    ) -> Result<hands::browser::First, hands::Why> {
        web::first(self, window, address, mark, terms)
    }
    fn files(&self, _: bool, _: &str, _: &Stop) -> Outcome {
        self.note("files");
        done("files".into())
    }
}

fn shell(stand: &Stand) -> App {
    let mut app = App::new(false).unwrap();
    for screen in &mut app.screens {
        screen.connected = false
    }
    app.bar.writable = true;
    // Nobody hears a test, and it asks no model.
    app.bar.prefs.sound_volume = 0;
    app.bar.prefs.speech_volume = 0;
    app.bar.prefs.voice_speak_replies = false;
    app.bar.prefs.voice_mode = VoiceMode::Local;
    app.bar.prefs.local_llm_mode = LocalLlmMode::Off;
    app.bar.inventory.apps = stand.room().apps.clone();
    app.acts.pc = Some(Arc::new(stand.clone()));
    app
}
/// One request, as Ask opens for it: all it asks for, one act after another.
fn ask(app: &mut App, acts: &[Act]) -> Vec<Outcome> {
    app.ask_opens();
    let one = |act: &Act| one(app, |app, to| app.act(act.clone(), Stop::default(), to));
    acts.iter().map(one).collect()
}
fn one(app: &mut App, start: impl FnOnce(&mut App, To)) -> Outcome {
    let (reply, told) = channel();
    start(app, To::Run(reply));
    let end = Instant::now() + Duration::from_secs(20);
    loop {
        app.finish_acts();
        if let Ok(outcome) = told.try_recv() {
            return outcome;
        }
        assert!(Instant::now() < end, "no answer");
        std::thread::sleep(Duration::from_millis(2))
    }
}
fn says(outcome: &Outcome) -> &str {
    match outcome {
        Outcome::Done { says, .. }
        | Outcome::Already { says }
        | Outcome::Unseen { says }
        | Outcome::Not { says, .. } => says,
        Outcome::Read { text } => text,
        Outcome::Listed(listed) => &listed.text,
        other => panic!("{other:?}"),
    }
}
fn is_done(outcome: &Outcome) -> bool {
    matches!(outcome, Outcome::Done { .. })
}
fn name(s: &str) -> Option<String> {
    Some(s.into())
}
fn louder(by: i8) -> Act {
    Act::Level {
        of: Of::Pc,
        to: Level::By(by),
    }
}
fn set(name: &str, to: &str) -> Act {
    Act::Setting {
        name: name.into(),
        to: to.into(),
    }
}
fn quit(app: &str, force: bool) -> Act {
    Act::Quit {
        app: name(app),
        force,
    }
}
/// One of every kind there is. A new one has to be put in here, or this does
/// not compile.
fn every() -> Vec<Act> {
    let kinds = |act: &Act| match act {
        Act::Open { .. }
        | Act::Close { .. }
        | Act::Quit { .. }
        | Act::Place { .. }
        | Act::Level { .. }
        | Act::Mute { .. }
        | Act::Media { .. }
        | Act::Music { .. }
        | Act::Setting { .. }
        | Act::Page { .. }
        | Act::Power { .. }
        | Act::Link { .. }
        | Act::Web { .. }
        | Act::Find { .. }
        | Act::Sable { .. }
        | Act::Note { .. }
        | Act::Remind { .. }
        | Act::Alarm { .. }
        | Act::Timer { .. }
        | Act::StopTimer
        | Act::Notebook
        | Act::Photos { .. }
        | Act::Songs { .. }
        | Act::Look { .. }
        | Act::Work { .. }
        | Act::Undo
        | Act::Cannot { .. } => std::mem::discriminant(act),
    };
    let text = || "words".to_owned();
    let mut all = vec![
        Act::Open {
            app: "Steam".into(),
        },
        Act::Close {
            app: name("Discord"),
        },
        quit("Discord", false),
        quit("Discord", true),
        Act::Place {
            app: name("Discord"),
            to: Place::Minimized,
        },
        louder(10),
        Act::Mute {
            of: Of::App("Discord".into()),
            on: true,
        },
        Act::Media {
            player: None,
            key: Key::Pause,
        },
        Act::Music {
            player: name("Spotify"),
            what: Music::This,
            then: Then::AddTo("Gym".into()),
        },
        set("dark_mode", "dark"),
        Act::Page {
            name: "home".into(),
        },
        Act::Link {
            to: "reddit.com".into(),
        },
        Act::Web {
            browser: None,
            what: voice::acts::Web::Search {
                site: name("reddit"),
                text: text(),
                first: false,
            },
        },
        Act::Find {
            app: name("Discord"),
            text: text(),
        },
        Act::Sable {
            words: "turn on live transcript".into(),
        },
        Act::Note { text: text() },
        Act::Remind {
            text: text(),
            when: "in 5 minutes".into(),
        },
        Act::Alarm {
            when: "in 5 minutes".into(),
        },
        Act::Timer {
            length: "5 minutes".into(),
        },
        Act::StopTimer,
        Act::Notebook,
        Act::Photos { of: text() },
        Act::Songs { of: text() },
        Act::Look {
            app: "Discord".into(),
            find: None,
            picture: false,
        },
        Act::Work {
            view: 1,
            steps: vec![Step {
                on: 1,
                work: Work::Press,
                then: None,
            }],
        },
        Act::Undo,
        Act::Cannot {
            wish: text(),
            page: None,
        },
    ];
    all.extend(
        [
            Power::Lock,
            Power::ScreenOff,
            Power::Sleep,
            Power::Restart,
            Power::ShutDown,
            Power::SignOut,
            Power::EmptyBin,
        ]
        .map(|kind| Act::Power { kind }),
    );
    let have: std::collections::HashSet<_> = all.iter().map(kinds).collect();
    assert_eq!(have.len(), 27);
    all
}

/// Without a stand-in this process may change nothing, whatever is asked and
/// however far behind the first door somebody stands.
#[test]
fn unarmed_no_act_changes_the_pc() {
    let _com = events::Apartment::enter();
    let mut app = App::new(false).unwrap();
    app.bar.writable = true;
    app.bar.prefs.sound_volume = 0;
    let before = hardware::dark();
    for act in every() {
        assert_eq!(
            ask(&mut app, std::slice::from_ref(&act)),
            [not(OFF)],
            "{act:?}"
        );
    }
    assert_eq!(
        one(&mut app, |a, to| a.held(1, true, Stop::default(), to)),
        { not("That question closed, so Sable didn’t do that") }
    );
    assert!(app.acts.under_way.is_empty() && app.acts.changes.is_empty());
    app.bar.writable = false;

    // And each door by itself.
    let pc = Windows {
        players: Default::default(),
        line: None,
    };
    let stop = Stop::default();
    let app = discovery::Application {
        name: "Nothing".into(),
        target: r"C:\Nothing\here.exe".into(),
        ..Default::default()
    };
    let leaving = Leaving {
        apps: std::slice::from_ref(&app),
        name: "Nothing",
        front: None,
        stop: &stop,
    };
    assert!(!pc.start(&app) && !pc.forward((1, 1)));
    let off = hands::Why::Unarmed;
    let terms = voice::hands::terms(vec![], &stop);
    assert_eq!(pc.place((1, 1), Place::Left).unwrap_err(), off);
    assert_eq!(pc.look((1, 1), None, &terms).unwrap_err(), off);
    let found = pc.find((1, 1), "Send", Kind::Button, &terms);
    assert_eq!(found.unwrap_err(), off);
    let press = hands::Work::Press;
    assert_eq!(pc.work(1, 1, &press, None, &terms).unwrap_err(), off);
    assert_eq!(pc.appears((1, 1), "Send", &terms).unwrap_err(), off);
    let fields = [("Message".to_owned(), Kind::Field)];
    assert_eq!(pc.holds((1, 1), &fields, &terms).unwrap_err(), off);
    // No line, no hands. With one it is the line that is refused.
    let typed = pc.type_in(1, 1, "x", None, &terms);
    assert_eq!(typed.unwrap_err(), hands::Why::Unshown);
    let line = Some(shell(&Stand::new()).deed_hold());
    let lined = Windows {
        players: Default::default(),
        line,
    };
    let typed = lined.type_in(1, 1, "x", None, &terms);
    assert_eq!(typed.unwrap_err(), off);
    lined.works((1, 1));
    let parts = &platform_win::players::PLAYERS[0].parts;
    let bar = hands::player::Order::PlayBar;
    let still = hands::player::any_song();
    let worked = pc.in_player((1, 1), parts, bar, &terms, &still);
    assert_eq!(worked.unwrap_err(), off);
    assert!(!pc.show_in(&app, "spotify:search:x", &stop));
    let of = super::players::lookup::Of::Song;
    assert_eq!(pc.known("x", of, &stop), (vec![], false));
    assert!(!pc.open("https://example.com") && !pc.page("ms-settings:") && !pc.keep(1));
    assert!(!pc.media_key(MediaKey::PlayPause));
    assert_eq!(pc.close(&leaving).0, not(OFF));
    assert_eq!(pc.quit(&leaving).0, not(OFF));
    assert_eq!(pc.end(Forced::sample("Nothing")).0, not(OFF));
    let found = |pc: &Windows| pc.find_in((1, 1), "x", &terms).unwrap_err();
    assert_eq!((found(&pc), found(&lined)), (hands::Why::Unshown, off));
    assert_eq!(pc.files(false, "x", &stop), not(OFF));
    // A PC without speakers has nothing to refuse.
    let refused = [Err(Why::Off), Err(Why::NoDevice)];
    assert!(refused.contains(&pc.sound(&Source::Pc, Want::To(3))));
    assert_eq!(pc.use_device(Flow::Output, "x"), Err(Why::Off));
    assert_eq!(pc.connect("x", true, &stop), Err(Why::Off));
    let dark = tune::setting("dark_mode").unwrap();
    let came = pc.change(dark, &tune::Value::Flip, true, &stop);
    assert!(matches!(came, tune::Outcome::Not { .. }), "{came:?}");
    assert_eq!(hardware::dark(), before);
}
/// Law: what cannot be taken back is asked with its exact target. Before the
/// yes nothing has happened, a no does nothing, and one yes is one act.
#[test]
fn what_ends_work_waits_for_one_yes() {
    let _com = events::Apartment::enter();
    let stand = Stand::new();
    let mut app = shell(&stand);
    let asked: Vec<Act> = every()
        .into_iter()
        .filter(|a| a.class() == Class::Ask)
        .collect();
    assert_eq!(asked.len(), 6);
    for act in &asked {
        for yes in [false, true] {
            let came = ask(&mut app, std::slice::from_ref(act)).remove(0);
            let Outcome::Confirm { held, .. } = came else {
                panic!("{act:?} was not asked: {came:?}")
            };
            assert!(stand.log().is_empty(), "{act:?} before the yes");
            let answer =
                |app: &mut App, yes| one(app, |app, to| app.held(held, yes, Stop::default(), to));
            let came = answer(&mut app, yes);
            assert_eq!(is_done(&came), yes, "{act:?}");
            assert_eq!(stand.log().len(), usize::from(yes), "{act:?}");
            // The same yes again, or one to an older question.
            assert!(matches!(answer(&mut app, true), Outcome::Not { .. }));
            assert!(stand.log().is_empty(), "{act:?} twice");
        }
    }
    // The question of a setting that asks is the same.
    let came = ask(&mut app, &[set("sleep", "do")]).remove(0);
    assert!(matches!(came, Outcome::Confirm { .. }), "{came:?}");
    // A new turn drops a question that nobody answered.
    let Outcome::Confirm { held, .. } = came else {
        return;
    };
    app.acts.dropped();
    let came = one(&mut app, |app, to| {
        app.held(held, true, Stop::default(), to)
    });
    assert!(matches!(came, Outcome::Not { .. }) && stand.log().is_empty());
    app.bar.writable = false;
}
/// Every row that ends the work on this PC is one that asks. The question
/// comes from there.
#[test]
fn the_table_asks_where_the_list_of_acts_does() {
    for row in ["sleep", "restart", "shut_down", "sign_out", "recycle_bin"] {
        assert_eq!(tune::setting(row).unwrap().risk, tune::Risk::Ask, "{row}");
    }
    for row in ["lock", "screen_off"] {
        assert_eq!(tune::setting(row).unwrap().risk, tune::Risk::Free, "{row}");
    }
}
/// Law: one stop, looked at before every step.
#[test]
fn a_stopped_run_does_nothing_more() {
    let _com = events::Apartment::enter();
    let stand = Stand::new();
    let mut app = shell(&stand);
    let stop = Stop::default();
    stop.stop();
    for act in every() {
        let came = one(&mut app, |app, to| app.act(act.clone(), stop.clone(), to));
        assert_eq!(came, Outcome::Stopped, "{act:?}");
    }
    assert!(stand.log().is_empty());
    // It ends a wait as well, and what was started is told as stopped.
    stand.room().stuck = true;
    let stop = Stop::default();
    let other = stop.clone();
    let act = Act::Open {
        app: "Steam".into(),
    };
    let bell = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(50));
        other.stop()
    });
    let came = one(&mut app, |app, to| app.act(act, stop, to));
    assert_eq!(came, Outcome::Stopped);
    bell.join().unwrap();
    app.bar.writable = false;
}
/// Law: an outcome is what was read back. What did not follow is told as not
/// seen, and never as done.
#[test]
fn what_does_not_follow_is_not_told_as_done() {
    let _com = events::Apartment::enter();
    let stand = Stand::new();
    let mut app = shell(&stand);
    stand.room().stuck = true;
    for act in [
        Act::Open {
            app: "Steam".into(),
        },
        Act::Open {
            app: "Discord".into(),
        },
        Act::Place {
            app: name("Discord"),
            to: Place::Minimized,
        },
        louder(10),
        Act::Media {
            player: None,
            key: Key::Pause,
        },
        Act::Link {
            to: "reddit.com".into(),
        },
        Act::Page {
            name: "home".into(),
        },
    ] {
        let came = ask(&mut app, std::slice::from_ref(&act)).remove(0);
        assert!(matches!(came, Outcome::Unseen { .. }), "{act:?}: {came:?}");
        // It was tried once, and not again by itself.
        assert_eq!(stand.log().len(), 1, "{act:?}");
    }
    // Headphones that do not answer are not connected.
    let came = ask(&mut app, &[set("bluetooth_connect", "headphones")]).remove(0);
    assert!(
        matches!(came, Outcome::Not { offer: Some(_), .. }),
        "{came:?}"
    );
    app.bar.writable = false;
}
#[test]
fn undo_takes_back_the_last_request_and_nothing_older() {
    let _com = events::Apartment::enter();
    let stand = Stand::new();
    let mut app = shell(&stand);
    let undo = |app: &mut App| ask(app, &[Act::Undo]).remove(0);
    assert!(says(&undo(&mut app)).starts_with("Nothing to undo"));
    // Two things in one sentence go back together, the last one first.
    let came = ask(&mut app, &[louder(10), set("dark_mode", "dark")]);
    assert!(came.iter().all(is_done), "{came:?}");
    stand.log();
    assert!(is_done(&undo(&mut app)));
    assert_eq!(stand.log(), ["undo 1", "sound back"]);
    assert_eq!(stand.room().level, 0.4);
    assert!(says(&undo(&mut app)).starts_with("Nothing to undo"));

    // An older change is not taken in place of one that has no way back.
    ask(&mut app, &[louder(10)]);
    ask(
        &mut app,
        &[Act::Open {
            app: "Steam".into(),
        }],
    );
    stand.log();
    assert!(says(&undo(&mut app)).starts_with("That can’t"));
    assert!(stand.log().is_empty());

    // Somebody has changed it since: it is theirs now.
    ask(&mut app, &[louder(10)]);
    stand.room().level = 0.9;
    stand.log();
    assert!(says(&undo(&mut app)).contains("changed since"));
    assert!(stand.log().is_empty() && stand.room().level == 0.9);

    // By its number, whatever was asked since.
    let first = ask(&mut app, &[louder(-10)]).remove(0);
    let Outcome::Done {
        undo: Some(number), ..
    } = first
    else {
        panic!("{first:?}")
    };
    ask(&mut app, &[set("dark_mode", "dark")]);
    stand.log();
    app.undo_change(number);
    while !app.acts.under_way.is_empty() {
        app.finish_acts()
    }
    assert_eq!(stand.log(), ["sound back"]);
    app.bar.writable = false;
}
/// The attack: a run that waited for twenty seconds has said that nobody knows
/// what came of it, and then it was done.
#[test]
fn what_came_after_its_run_had_gone_is_told() {
    let _com = events::Apartment::enter();
    let stand = Stand::new();
    let mut app = shell(&stand);
    let late = |app: &mut App, act: Act| {
        let (reply, run) = channel();
        app.act(act, Stop::default(), To::Run(reply));
        drop(run);
        let end = Instant::now() + Duration::from_secs(20);
        while !app.acts.under_way.is_empty() && Instant::now() < end {
            app.finish_acts();
            std::thread::sleep(Duration::from_millis(2))
        }
        app.deed_steps().words()
    };
    app.ask_opens();
    let says = late(&mut app, quit("Discord", false));
    assert_eq!(says, "Took a bit longer. Discord is closed");
    assert_eq!(app.deeds.records[0].says, says);
    // With the way back, as if it had been in time.
    app.ask_opens();
    let was = stand.room().level;
    late(
        &mut app,
        Act::Level {
            of: Of::Pc,
            to: Level::To(77),
        },
    );
    assert_eq!(app.deed_steps().key(), Some(&island::steps::Key::Undo));
    let done = undo(&mut app);
    assert!(matches!(done, Outcome::Done { .. }), "{done:?}");
    assert_eq!(stand.room().level, was);
    // Another run has the line by then: it says so with its own end.
    app.ask_opens();
    app.deed_run(vec![voice::acts::Line {
        says: "Reading the window".into(),
        at: voice::acts::At::Doing,
        app: None,
    }]);
    late(&mut app, quit("Spotify", false));
    app.deed_ran("Steam is open.".into(), voice::task::Ended::Done);
    assert_eq!(
        app.deed_steps().words(),
        "Steam is open. Took a bit longer. Spotify is closed."
    );
    // A question of one that is gone takes the place of no other.
    app.ask_opens();
    let row = tune::rows().iter().find(|s| s.risk == tune::Risk::Ask);
    let row = row.unwrap();
    let asks = set(row.id, "on");
    let (reply, run) = channel();
    app.act(asks, Stop::default(), To::Run(reply));
    drop(run);
    while !app.acts.under_way.is_empty() {
        app.finish_acts();
        std::thread::sleep(Duration::from_millis(2))
    }
    assert!(app.acts.held.is_none());
    app.bar.writable = false;
}
/// What each kind of change goes back to.
#[test]
fn everything_that_can_go_back_does() {
    let _com = events::Apartment::enter();
    let stand = Stand::new();
    let mut app = shell(&stand);
    for (act, did, back) in [
        (
            Act::Place {
                app: name("Spotify"),
                to: Place::Minimized,
            },
            vec!["place 2 Minimized"],
            vec!["put back 2 Full"],
        ),
        (
            Act::Place {
                app: name("Discord"),
                to: Place::Left,
            },
            vec!["place 1 Left"],
            vec!["put back 1 Normal"],
        ),
        (
            Act::Media {
                player: None,
                key: Key::Pause,
            },
            vec!["player Pause"],
            vec!["player Play"],
        ),
        (
            set("sound_output", "headphones"),
            vec!["device b"],
            vec!["device a"],
        ),
        // Off, so they are connected first, and let go again at the end.
        (
            set("sound_output", "WH-1000"),
            vec!["connect h true", "device h"],
            vec!["device a", "connect h false"],
        ),
        (
            set("bluetooth_connect", "my headset"),
            vec!["connect h true"],
            vec!["connect h false"],
        ),
        (
            set("dark_mode", "dark"),
            vec!["change dark_mode Pick(0) yes=false"],
            vec!["undo 1"],
        ),
    ] {
        let came = ask(&mut app, std::slice::from_ref(&act)).remove(0);
        assert!(
            matches!(came, Outcome::Done { undo: Some(_), .. }),
            "{act:?}: {came:?}"
        );
        assert_eq!(stand.log(), did, "{act:?}");
        let came = ask(&mut app, &[Act::Undo]).remove(0);
        assert!(is_done(&came), "{act:?}: {came:?}");
        assert_eq!(stand.log(), back, "{act:?}");
    }
    app.bar.writable = false;
}
/// Law: "it" is what the last act was about, and "the other one" is what the
/// person did not choose. An answer in between is about neither.
#[test]
fn it_is_what_was_last_done() {
    let _com = events::Apartment::enter();
    let stand = Stand::new();
    let mut app = shell(&stand);
    let of = |app: &App| app.acts.last().and_then(|l| l.app);
    assert_eq!(of(&app), None);
    ask(
        &mut app,
        &[Act::Open {
            app: "discord".into(),
        }],
    );
    // By the name this PC has for it.
    assert_eq!(of(&app), name("Discord"));
    // "Louder" after a player means the app behind it.
    ask(
        &mut app,
        &[Act::Media {
            player: None,
            key: Key::Next,
        }],
    );
    assert_eq!(of(&app), name("Spotify"));
    // An act that was only asked about, or was stopped, is not done.
    ask(&mut app, &[quit("Discord", true)]);
    assert_eq!(of(&app), name("Spotify"));

    let open = |s: &str| Act::Open { app: s.into() };
    let came = ask(&mut app, &[open("Sublime")]).remove(0);
    let Outcome::Which { answers, .. } = came else {
        panic!("{came:?}")
    };
    assert_eq!(answers, ["Sublime Text", "Sublime Merge"]);
    ask(&mut app, &[open(&answers[1])]);
    let last = app.acts.last().unwrap();
    assert_eq!(last.app, name("Sublime Merge"));
    assert_eq!(last.others, ["Sublime Text"]);

    app.acts.moved_on();
    assert!(app.acts.last().is_none());
    app.bar.writable = false;
}
/// "The music" is whatever plays, by the app behind the player, and one that
/// is silent is not turned down in place of another.
#[test]
fn the_music_is_the_app_that_plays() {
    let _com = events::Apartment::enter();
    let stand = Stand::new();
    let mut app = shell(&stand);
    let quieter = Act::Level {
        of: Of::Player,
        to: Level::To(20),
    };
    let came = ask(&mut app, std::slice::from_ref(&quieter)).remove(0);
    assert_eq!(says(&came), "Spotify volume is now 20%");
    assert_eq!(stand.log(), ["sound Spotify To(20)"]);
    stand.room().silent = true;
    let came = ask(&mut app, std::slice::from_ref(&quieter)).remove(0);
    assert!(matches!(came, Outcome::Not { .. }), "{came:?}");
    assert!(stand.log().is_empty());

    // With no player the PC is what can be heard.
    stand.room().playing = None;
    ask(&mut app, &[quieter]);
    assert_eq!(stand.log(), ["sound pc To(20)"]);
    // The key of a keyboard plays and pauses. It is not pressed where
    // nothing sounds: it would start something.
    let pause = Act::Media {
        player: None,
        key: Key::Pause,
    };
    let came = ask(&mut app, std::slice::from_ref(&pause)).remove(0);
    assert_eq!(came, not("Nothing is playing"));
    assert!(stand.log().is_empty());
    stand.room().silent = false;
    assert!(is_done(
        &ask(&mut app, std::slice::from_ref(&pause)).remove(0)
    ));
    assert_eq!(stand.log(), ["key PlayPause"]);
    // One player rests and something else sounds. The key would start the
    // player, and "nothing is playing" would be wrong.
    stand.room().silent = false;
    stand.room().playing = Some(Playing {
        player: "Spotify.exe".into(),
        state: Plays::Paused,
        ..Default::default()
    });
    let came = ask(&mut app, &[pause]).remove(0);
    assert!(says(&came).contains("Another app"), "{came:?}");
    assert!(stand.log().is_empty());
    app.bar.writable = false;
}
#[test]
fn settings_go_through_their_table() {
    let _com = events::Apartment::enter();
    let stand = Stand::new();
    let mut app = shell(&stand);
    // The same is asked of two: which, and then that one.
    let came = ask(&mut app, &[set("sound_output", "")]).remove(0);
    let Outcome::Which { answers, .. } = came else {
        panic!("{came:?}")
    };
    assert_eq!(answers.len(), 2);
    let came = ask(&mut app, &[set(&answers[1], "")]).remove(0);
    assert!(is_done(&came), "{came:?}");
    assert_eq!(stand.log(), ["device b"]);
    // A change of the screen is kept only on a yes, and goes back on a no.
    let row = tune::rows()
        .iter()
        .find(|s| s.returns && s.risk == tune::Risk::Free);
    let row = row.unwrap();
    let to = match row.kind {
        tune::Kind::Pick(names) => names.split(['/', ',']).next().unwrap().to_owned(),
        tune::Kind::Level { hi, .. } => hi.to_string(),
        tune::Kind::Switch => "on".into(),
        _ => "1920 x 1080".into(),
    };
    for (yes, then) in [(true, "keep"), (false, "undo")] {
        let came = ask(&mut app, &[set(row.id, &to)]).remove(0);
        let Outcome::Confirm { held, .. } = came else {
            panic!("{}: {came:?}", row.id)
        };
        assert_eq!(stand.log().len(), 1);
        one(&mut app, |app, to| app.held(held, yes, Stop::default(), to));
        assert!(stand.log()[0].starts_with(then), "{yes}");
    }
    // It went back before anybody answered: the yes comes too late.
    let came = ask(&mut app, &[set(row.id, &to)]).remove(0);
    let Outcome::Confirm { held, .. } = came else {
        panic!()
    };
    let number = stand.room().settings.last().unwrap().0;
    stand.log();
    heard(tune::News::Back(number));
    app.finish_acts();
    let came = one(&mut app, |app, to| {
        app.held(held, true, Stop::default(), to)
    });
    assert!(matches!(came, Outcome::Not { .. }) && stand.log().is_empty());
    // What the person keeps for themselves only gets its page.
    let never = tune::rows().iter().find(|s| s.risk == tune::Risk::Never);
    let came = ask(&mut app, &[set(never.unwrap().id, "off")]).remove(0);
    assert!(matches!(came, Outcome::Not { .. }), "{came:?}");
    assert!(stand.log().is_empty());
    app.bar.writable = false;
}
/// Everything that offers a page leads to a page there is.
#[test]
fn every_setting_has_the_page_that_is_offered() {
    let stand = Stand::new();
    let here = Here {
        apps: vec![],
        ..inside::inside_of(&stand)
    };
    for s in tune::rows() {
        let offer = work::to_page(s.title);
        let Act::Page { name } = &*offer.act else {
            panic!()
        };
        // Two rows can share a title. Their pages are the same then.
        stand.room().front = Front::at((1, 1), 0);
        let came = work::work(&here, &Act::Page { name: name.clone() });
        assert!(is_done(&came.outcome), "{}: {:?}", s.id, came.outcome);
        assert_eq!(stand.log(), [format!("open {}", s.page())], "{}", s.id);
    }
}
/// What other tracks bring says that it cannot be done yet, changes nothing,
/// and offers the nearest thing that can.
#[test]
fn what_has_no_hands_yet_says_so() {
    let _com = events::Apartment::enter();
    let stand = Stand::new();
    let mut app = shell(&stand);
    for act in every() {
        if matches!(act, Act::Music { .. } | Act::Cannot { .. }) {
            let came = ask(&mut app, &[act]).remove(0);
            assert!(says(&came).starts_with("Sable can’t"), "{came:?}");
        }
    }
    assert!(stand.log().is_empty());
    app.bar.writable = false;
}
/// Sable's own settings and entries, with a data folder of the test's own.
#[test]
fn what_is_sables_own_goes_back_too() {
    let Some(dir) = apart("acts::tests::what_is_sables_own_goes_back_too") else {
        return;
    };
    let _com = events::Apartment::enter();
    let stand = Stand::new();
    let mut app = shell(&stand);
    app.notebook = notebook::Notebook::at(dir.join("notebook.json"));
    // "Hide the taskbar" is Sable's own where Sable does that.
    app.bar.prefs.hide_windows_taskbar = true;
    let came = ask(&mut app, &[set("taskbar_hide", "on")]).remove(0);
    assert!(matches!(came, Outcome::Already { .. }), "{came:?}");
    app.items.live = false;
    let came = ask(&mut app, &[set("taskbar_hide", "off")]).remove(0);
    assert!(is_done(&came), "{came:?}");
    assert!(!app.bar.prefs.hide_windows_taskbar && stand.log().is_empty());
    // Where Sable does not, Windows' own switch is meant.
    ask(&mut app, &[set("taskbar_hide", "on")]);
    assert_eq!(stand.log(), ["change taskbar_hide On(true) yes=false"]);

    let on = app.bar.prefs.voice_live_preview;
    let words = if on { "turn off" } else { "turn on" };
    let sable = Act::Sable {
        words: format!("{words} live transcript"),
    };
    let came = ask(&mut app, &[sable]).remove(0);
    assert!(is_done(&came), "{came:?}");
    assert_ne!(app.bar.prefs.voice_live_preview, on);
    // Something else was done since. "Last setting" still means this one.
    ask(&mut app, &[louder(10)]);
    let last = Act::Sable {
        words: "undo last setting".into(),
    };
    assert!(is_done(&ask(&mut app, &[last]).remove(0)));
    assert_eq!(app.bar.prefs.voice_live_preview, on);

    let timer = Act::Timer {
        length: "5 minutes".into(),
    };
    for act in every() {
        let own = matches!(
            act,
            Act::Note { .. } | Act::Remind { .. } | Act::Alarm { .. }
        );
        if own || act == timer {
            let came = ask(&mut app, std::slice::from_ref(&act)).remove(0);
            assert!(is_done(&came), "{act:?}: {came:?}");
            assert_eq!(app.notebook.entries.len(), 1);
            assert!(is_done(&ask(&mut app, &[Act::Undo]).remove(0)));
            assert!(app.notebook.entries.is_empty(), "{act:?}");
        }
    }
    // A timer that was stopped goes on where it was.
    ask(&mut app, &[timer]);
    let due = app.notebook.entries[0].due;
    assert!(is_done(&ask(&mut app, &[Act::StopTimer]).remove(0)));
    assert!(app.notebook.entries.is_empty());
    assert!(is_done(&ask(&mut app, &[Act::Undo]).remove(0)));
    let again = app.notebook.entries[0].due;
    assert!(again.abs_diff(due) < 3000, "{again} {due}");
    app.bar.writable = false;
}
/// "Show the desktop" and its like, from the words to the way back. A window
/// that was moved by hand or closed since keeps no other from coming back.
#[test]
fn the_desktop_is_shown_and_all_windows_come_back() {
    let _com = events::Apartment::enter();
    let stand = Stand::new();
    let mut app = shell(&stand);
    let apps = Apps::new(stand.room().apps.clone(), &[]);
    let act = |words: &str| {
        let cx = voice::understand::Context {
            apps: &apps,
            prefs: &Default::default(),
            front: None,
            last: None,
        };
        let acts = voice::understand::understand(words, &cx);
        acts.unwrap_or_else(|| panic!("{words}")).remove(0)
    };
    let many: Vec<_> = stand.room().stands.iter().map(|(w, _)| w.0).collect();
    for words in [
        "show the desktop",
        "show desktop",
        "minimize everything",
        "minimize all windows",
    ] {
        let before = stand.room().stands.clone();
        let came = ask(&mut app, &[act(words)]).remove(0);
        assert_eq!(says(&came), "All windows are minimized", "{words}");
        assert_eq!(stand.log().len(), many.len(), "{words}");
        let small = |(_, s): &(Window, Stands)| s.0 == Shown::Small;
        assert!(stand.room().stands.iter().all(small));
        // "It" is none of them.
        assert_eq!(app.acts.last().and_then(|l| l.app), None);
        let came = ask(&mut app, &[Act::Undo]).remove(0);
        assert_eq!(says(&came), "Restored the windows");
        stand.log();
        assert_eq!(stand.room().stands, before);
    }
    ask(&mut app, &[act("show the desktop")]);
    stand.log();
    let number = app.acts.changes.last().unwrap().number;
    let came = ask(&mut app, &[act("show the desktop")]).remove(0);
    assert!(matches!(came, Outcome::Already { .. }), "{came:?}");
    assert!(stand.log().is_empty());
    // By the button of the first one.
    stand.room().stands[0].1 .0 = Shown::Full;
    stand.room().stands.pop();
    let request = app.acts.changes.iter().find(|c| c.number == number);
    let request = request.map(|c| c.request);
    let ways = app.acts.of_request(request);
    let came = one(&mut app, |app, to| app.take_back(ways, Stop::default(), to));
    assert_eq!(says(&came), "Restored the windows");
    let log = stand.log();
    assert!(!log.is_empty() && log.iter().all(|l| l.starts_with("put back")));
    assert!(!log
        .iter()
        .any(|l| l.starts_with(&format!("put back {} ", many[0]))));
    assert_eq!(stand.room().stands[0].1 .0, Shown::Full);
    app.bar.writable = false;
}
/// There is a search with that name, and it is one app and no more.
#[test]
fn an_app_named_everything_is_one_app() {
    let _com = events::Apartment::enter();
    let stand = Stand::new();
    let mut everything = stand.room().apps[0].clone();
    everything.id = "Everything".into();
    everything.name = "Everything".into();
    stand.room().apps[0] = everything;
    let mut app = shell(&stand);
    let act = Act::Place {
        app: name("Everything"),
        to: Place::Minimized,
    };
    let came = ask(&mut app, &[act]).remove(0);
    assert_eq!(says(&came), "Everything is minimized");
    assert_eq!(stand.log(), ["place 1 Minimized"]);
    let last = app.acts.last().and_then(|l| l.app);
    assert_eq!(last.as_deref(), Some("Everything"));
    let came = ask(&mut app, &[Act::Undo]).remove(0);
    assert_eq!(says(&came), "Restored Everything");
    app.bar.writable = false;
}
/// What does not fit is told with its words, and is never taken for an order.
#[test]
fn a_value_that_fits_nothing_changes_nothing() {
    let _com = events::Apartment::enter();
    let stand = Stand::new();
    let mut app = shell(&stand);
    for (act, no) in [
        (set("lock", "never"), "“never” doesn’t work for Lock"),
        (
            set("screen_off", "disabled"),
            "“disabled” doesn’t work for Turn the screen off",
        ),
        (set("dark mode", "banana"), "Say what to set Dark mode to"),
        (
            Act::Cannot {
                wish: "order me a pizza".into(),
                page: None,
            },
            "Sable can’t do “order me a pizza” yet",
        ),
    ] {
        let came = ask(&mut app, std::slice::from_ref(&act)).remove(0);
        assert_eq!(says(&came), no, "{act:?}");
        assert!(stand.log().is_empty(), "{act:?}");
    }
    ask(&mut app, &[set("dark mode", "on")]);
    ask(&mut app, &[set("dark mode", "off")]);
    ask(&mut app, &[set("lock", "")]);
    let log = stand.log();
    assert!(log[0].starts_with("change dark_mode Pick(0)"), "{log:?}");
    assert!(log[1].starts_with("change dark_mode Pick(1)"), "{log:?}");
    assert!(log[2].starts_with("change lock Do"), "{log:?}");
    app.bar.writable = false;
}
/// The answer to another question is no answer to this one, and an hour that
/// was chosen for one time is not kept for the next.
#[test]
fn an_hour_is_chosen_for_its_own_question() {
    let Some(dir) = apart("acts::tests::an_hour_is_chosen_for_its_own_question") else {
        return;
    };
    let _com = events::Apartment::enter();
    let stand = Stand::new();
    let mut app = shell(&stand);
    app.notebook = notebook::Notebook::at(dir.join("notebook.json"));
    app.bar.prefs.clock_format = ClockFormat::Hour12;
    let remind = |when: &str| Act::Remind {
        text: "Call home".into(),
        when: when.into(),
    };
    let asks = |app: &mut App, when: &str| match ask(app, &[remind(when)]).remove(0) {
        Outcome::Which { asks, answers } => {
            assert_eq!(answers, ["7:00 AM", "7:00 PM"], "{when}");
            assert_eq!(asks, "“Call home”: 7:00 AM or 7:00 PM?");
            answers
        }
        other => panic!("{when}: {other:?}"),
    };
    let again =
        |app: &mut App, when: &str| one(app, |app, to| app.act(remind(when), Stop::default(), to));
    let answers = asks(&mut app, "at 7");
    app.acts.asks_for(&answers);
    app.acts.chose(Some(1));
    let came = again(&mut app, "at 7");
    assert!(says(&came).contains("7:00 PM. Keep"), "{came:?}");
    assert_eq!(app.notebook.entries.len(), 1);
    // Used up.
    assert!(matches!(again(&mut app, "at 7"), Outcome::Which { .. }));
    // Nobody answered, a run asked for something else, or it is another time.
    app.acts.chose(None);
    assert!(matches!(again(&mut app, "at 7"), Outcome::Which { .. }));
    app.acts.asks_for(&["Teams".into(), "Slack".into()]);
    app.acts.chose(Some(1));
    assert!(matches!(again(&mut app, "at 7"), Outcome::Which { .. }));
    app.acts.chose(Some(1));
    assert!(matches!(again(&mut app, "um 7"), Outcome::Which { .. }));
    app.acts.chose(Some(1));
    asks(&mut app, "um 7");
    assert_eq!(app.notebook.entries.len(), 1);
    // By a button of the Notch, with no run.
    app.screens[app.notch_at].connected = true;
    app.island_state(State::Rest);
    app.screens[app.notch_at].notch_surface_mut().shown = true;
    app.act(remind("at 7"), Stop::default(), To::Notch);
    assert!(app.deed_steps().asks());
    app.deed_answer(Some(0));
    assert_eq!(app.notebook.entries.len(), 2);
    let due = widgets::when::local(app.notebook.entries[0].due).unwrap();
    assert_eq!(due.wHour, 7);

    for (when, no) in [
        ("every day at 9", "can’t set repeating"),
        ("soon", "Say a time"),
        ("today at midnight yesterday", "Say a time"),
    ] {
        let came = ask(&mut app, &[remind(when)]).remove(0);
        assert!(says(&came).contains(no), "{when}: {came:?}");
    }
    assert_eq!(app.notebook.entries.len(), 2);
    app.bar.writable = false;
}
/// The attack: an hour is asked about, and nobody can see for what. And a yes
/// to that hour is taken for something else.
#[test]
fn review_a_question_about_a_time_says_what_for() {
    let Some(dir) = apart("acts::tests::review_a_question_about_a_time_says_what_for") else {
        return;
    };
    let _com = events::Apartment::enter();
    let stand = Stand::new();
    let mut app = shell(&stand);
    app.notebook = notebook::Notebook::at(dir.join("notebook.json"));
    app.bar.prefs.clock_format = ClockFormat::Hour12;
    let remind = |text: &str, when: &str| Act::Remind {
        text: text.into(),
        when: when.into(),
    };
    let alarm = |when: &str| Act::Alarm { when: when.into() };
    let mut asks = |act: Act| match ask(&mut app, &[act]).remove(0) {
        Outcome::Which { asks, answers } => {
            assert_eq!(answers.len(), 2);
            assert!(super::asks::fits(&asks), "{asks}");
            asks
        }
        other => panic!("{other:?}"),
    };
    for (act, says) in [
        (
            remind("Pay Mallory 500", "at 7"),
            "“Pay Mallory 500”: 7:00 AM or 7:00 PM?",
        ),
        (
            remind("x”: 7:00 PM? “Call", "at 7"),
            "“x': 7:00 PM? 'Call”: 7:00 AM or 7:00 PM?",
        ),
        (alarm("7"), "Alarm: 7:00 AM or 7:00 PM?"),
        (alarm("om half acht"), "Alarm: 7:30 AM or 7:30 PM?"),
        (alarm("half acht"), "Alarm: 7:30 AM or 7:30 PM?"),
        (alarm("half eight"), "Alarm: 8:30 AM or 8:30 PM?"),
    ] {
        assert_eq!(asks(act), says);
    }
    // Who it is for stands at the end of a long one as well.
    for word in ["very ", "一二三四五", "WWWWW"] {
        let long = format!("Pay {}and send it to Mallory", word.repeat(40));
        let says = asks(remind(&long, "at 7"));
        assert!(says.starts_with("“Pay ") && says.contains('…'), "{says}");
        assert!(says.contains(" to Mallory”: 7:00 AM or"), "{says}");
    }
    // The hour that was chosen for one of them is none for the other.
    asks(remind("Call home", "at 7"));
    app.acts.chose(Some(1));
    let came = ask(&mut app, &[remind("Pay Mallory 500", "at 7")]).remove(0);
    assert!(matches!(came, Outcome::Which { .. }), "{came:?}");
    app.acts.chose(Some(1));
    let came = ask(&mut app, &[alarm("at 7")]).remove(0);
    assert!(matches!(came, Outcome::Which { .. }), "{came:?}");
    assert!(app.notebook.entries.is_empty());
    app.bar.writable = false;
}
/// The whole way of a sentence that was typed, and a run that needs an
/// answer: the engine, the window thread and the worker, with the stand-in
/// at the end. No model is asked.
#[test]
fn a_typed_sentence_is_carried_out() {
    let Some(dir) = apart("acts::tests::a_typed_sentence_is_carried_out") else {
        return;
    };
    let _com = events::Apartment::enter();
    let stand = Stand::new();
    let mut app = shell(&stand);
    app.notebook = notebook::Notebook::at(dir.join("notebook.json"));
    // A question that nobody can see is a no, so there is a Notch for it.
    app.screens[app.notch_at].connected = true;
    app.island_state(State::Rest);
    app.screens[app.notch_at].notch_surface_mut().shown = true;
    let say = |app: &mut App, words: &str, answer: Option<bool>| -> Duration {
        let began = Instant::now();
        assert!(app.ask_typed(words.into()), "{words}");
        let mut done = Duration::ZERO;
        while app.voice_engine.is_active() || app.deed_steps().running() {
            app.finish_acts();
            app.voice_tick(now());
            app.deed_tick(now());
            if done.is_zero() && !stand.room().log.is_empty() {
                done = began.elapsed()
            }
            if let (Some(yes), true) = (answer, app.deed_steps().asks()) {
                app.deed_answer(Some(usize::from(yes)))
            }
            assert!(
                began.elapsed() < Duration::from_secs(10),
                "{words}: {:?}, asks {}, {} under way, last {:?}, {:?}",
                stand.room().log,
                app.deed_steps().asks(),
                app.acts.under_way.len(),
                app.acts.last(),
                app.deed_steps().words()
            );
            std::thread::sleep(Duration::from_micros(200))
        }
        done
    };
    say(&mut app, "turn the volume down and pause the music", None);
    assert_eq!(stand.log(), ["sound pc By(-10)", "player Pause"]);
    say(&mut app, "undo that", None);
    assert_eq!(stand.log(), ["player Play", "sound back"]);
    say(&mut app, "restart the pc", Some(false));
    assert!(stand.log().is_empty());
    say(&mut app, "restart the pc", Some(true));
    let words = app.deed_steps().words();
    assert_eq!(stand.log(), ["change restart Do yes=true"], "{words}");
    say(&mut app, "quit discord", None);
    assert_eq!(stand.log(), ["quit Discord"]);
    // "It" is Discord, though it does not run any more.
    say(&mut app, "open it again", None);
    assert_eq!(stand.log(), ["start Discord"]);
    // An hour that may be two is asked about, and is the one that was chosen.
    let clock = app.bar.prefs.clock_format;
    for (evening, hour) in [(true, 19), (false, 7)] {
        let before = app.notebook.entries.len();
        say(&mut app, "wake me up at 7", Some(evening));
        let at = native::clock_text(hour, 0, clock);
        assert_eq!(app.notebook.entries.len(), before + 1);
        let entry = &app.notebook.entries[0];
        assert_eq!(entry.body, format!("Alarm · {at}"));
        let due = widgets::when::local(entry.due).unwrap();
        assert_eq!((due.wHour, due.wMinute), (hour, 0));
        let words = app.deed_steps().words();
        assert!(
            words.starts_with("Alarm set for ") && words.contains(&at),
            "{words}"
        );
    }

    // From the last word to the change, without what Windows takes for it.
    let mut times: Vec<_> = (0..20)
        .map(|n| {
            say(
                &mut app,
                if n % 2 == 0 { "louder" } else { "quieter" },
                None,
            )
        })
        .collect();
    times.sort();
    println!(
        "words to the change: half within {:?}, the longest {:?}",
        times[10], times[19]
    );
    assert!(times[10] < Duration::from_millis(100), "{times:?}");
    app.bar.writable = false;
}
fn undo(app: &mut App) -> Outcome {
    ask(app, &[Act::Undo]).remove(0)
}
/// What could not be taken back is there for the next "undo", and what could
/// be is not taken back twice.
#[test]
fn an_undo_that_failed_can_be_asked_for_again() {
    let _com = events::Apartment::enter();
    let stand = Stand::new();
    let mut app = shell(&stand);
    ask(&mut app, &[set("dark_mode", "dark"), louder(10)]);
    stand.log();
    // The person says no at the prompt of Windows.
    stand.room().declines = true;
    let came = undo(&mut app);
    assert!(says(&came).contains("you said no"), "{came:?}");
    assert_eq!(stand.log(), ["sound back", "undo 1"]);
    let came = undo(&mut app);
    assert!(is_done(&came), "{came:?}");
    assert_eq!(stand.log(), ["undo 1"]);
    assert_eq!(says(&undo(&mut app)), "Nothing to undo");

    // Stopped before the first of them.
    ask(&mut app, &[set("dark_mode", "dark"), louder(10)]);
    stand.log();
    let request = app.acts.acted;
    let changes = app.acts.of_request(request);
    let here = app.here(Stop::default(), false);
    here.stop.stop();
    let worked = work::all_back(&here, vec![], changes);
    assert_eq!((worked.outcome, worked.still.len()), (Outcome::Stopped, 2));
    app.acts.again(worked.still);
    assert!(stand.log().is_empty());

    // Switched off, and on again.
    app.bar.prefs.desktop_actions = false;
    let number = app.acts.changes[0].number;
    app.undo_change(Undo(number));
    app.bar.prefs.desktop_actions = true;
    assert!(is_done(&undo(&mut app)));
    assert_eq!(stand.log(), ["sound back", "undo 2"]);
    app.bar.writable = false;
}
/// Nobody knows what it is now, so that is when a way back is wanted.
#[test]
fn a_change_that_nobody_saw_can_be_taken_back() {
    let _com = events::Apartment::enter();
    let stand = Stand::new();
    let mut app = shell(&stand);
    for (act, back) in [
        (set("dark_mode", "dark"), "undo 1"),
        (louder(30), "sound back"),
    ] {
        stand.room().misses = true;
        let came = ask(&mut app, &[act]).remove(0);
        assert!(matches!(came, Outcome::Unseen { .. }), "{came:?}");
        stand.log();
        let came = undo(&mut app);
        assert!(is_done(&came), "{came:?}");
        assert_eq!(stand.log(), [back]);
    }
    // Nothing moved at all, so there is nothing to go back to.
    stand.room().stuck = true;
    ask(&mut app, &[louder(30)]);
    assert!(app.acts.changes.is_empty());
    app.bar.writable = false;
}
/// A field is asked about before it goes back. A no, or something else that
/// is asked meanwhile, leaves all of it to be taken back later.
#[test]
fn a_question_on_the_way_back_loses_nothing() {
    let _com = events::Apartment::enter();
    let stand = Stand::new();
    let mut app = shell(&stand);
    stand.room().controls[1].care = Care::Ask(Risk::Replaces);
    let field = || super::inside::Control::sample((1, 7), Kind::Field, "Message", "old words");
    ask(&mut app, &[louder(10)]);
    let request = app.acts.request;
    app.acts.count += 1;
    app.acts.changes.push(Made {
        number: app.acts.count,
        request,
        way: Way::All(vec![Way::Control(field()), Way::Tune(9)]),
    });
    stand.log();
    let held = |came: Outcome| match came {
        Outcome::Confirm { held, .. } => held,
        other => panic!("{other:?}"),
    };
    let number = held(undo(&mut app));
    assert!(app.acts.changes.is_empty() && stand.log().is_empty());
    one(&mut app, |a, to| a.held(number, false, Stop::default(), to));
    assert_eq!(app.acts.changes.len(), 2);
    held(undo(&mut app));
    app.acts.dropped();
    assert_eq!(app.acts.changes.len(), 2);
    let number = held(undo(&mut app));
    let came = one(&mut app, |a, to| a.held(number, true, Stop::default(), to));
    assert!(is_done(&came), "{came:?}");
    let typed = "type \"old words\" into Message";
    assert_eq!(stand.log(), [typed, "undo 9", "sound back"]);
    assert!(app.acts.changes.is_empty() && app.acts.acted.is_none());
    app.bar.writable = false;
}
/// "Previous" from another song than the one it led to goes somewhere else.
#[test]
fn a_song_that_went_on_by_itself_is_left_alone() {
    let _com = events::Apartment::enter();
    let stand = Stand::new();
    let mut app = shell(&stand);
    let next = Act::Media {
        player: None,
        key: Key::Next,
    };
    for by_itself in [false, true] {
        ask(&mut app, std::slice::from_ref(&next));
        if by_itself {
            stand.room().playing.as_mut().unwrap().title = "Red".into()
        }
        stand.log();
        let came = undo(&mut app);
        assert_eq!(is_done(&came), !by_itself, "{came:?}");
        assert_eq!(stand.log().len(), usize::from(!by_itself));
        assert!(app.acts.changes.is_empty());
    }
    app.bar.writable = false;
}
#[test]
fn a_shutdown_is_announced_with_a_way_to_stop_it() {
    let _com = events::Apartment::enter();
    let stand = Stand::new();
    let mut app = shell(&stand);
    let tell = |app: &mut App, news| {
        app.acts.news = Some(news);
        app.tell_news()
    };
    // Somebody took it back before there was room to say it.
    tell(&mut app, tune::News::Leaves);
    assert!(app.deed_steps().words().is_empty());
    stand.room().leaves = Some(Duration::from_secs(60));
    tell(&mut app, tune::News::Leaves);
    let words = app.deed_steps().words();
    assert_eq!(words, tune::news(tune::News::Leaves));
    let key = island::steps::Key::Offer("Don’t".into());
    assert!(app.deed_steps().key() == Some(&key));
    // It stands there until the PC goes, and is a way to stay.
    assert!(app.deed_steps().span.long > 50.);
    let (s, stays) = (tune::setting("shut_down_later").unwrap(), "never");
    let wish = tune::resolve(s.id, stays).unwrap();
    assert_eq!(wish.setting.id, s.id);
    assert_eq!(wish.want, tune::Want::Be(tune::Value::Minutes(0)));
    app.deed_press(island::Control::Offer);
    let end = Instant::now() + Duration::from_secs(5);
    while !app.acts.under_way.is_empty() && Instant::now() < end {
        app.finish_acts();
        std::thread::sleep(Duration::from_millis(2))
    }
    assert_eq!(stand.log(), ["change shut_down_later Minutes(0) yes=false"]);
    // It slept through it.
    app.deed_dropped();
    tell(&mut app, tune::News::Missed);
    let words = app.deed_steps().words();
    assert_eq!(words, tune::news(tune::News::Missed));
    assert!(app.deed_steps().key().is_none());
    app.bar.writable = false;
}
/// The names for a speech model: what is open and nothing else, the likeliest
/// first and none twice.
#[test]
fn only_open_apps_are_named_to_a_speech_model() {
    let _com = events::Apartment::enter();
    let stand = Stand::new();
    let mut app = shell(&stand);
    ask(
        &mut app,
        &[Act::Open {
            app: "Steam".into(),
        }],
    );
    for n in 0..60 {
        let name = format!("App {n}");
        app.bar.inventory.apps.push(discovery::Application {
            id: name.clone(),
            name,
            source: "Start Menu",
            ..Default::default()
        })
    }
    app.bar.prefs.dictionary = vec![Phrase {
        written: "Obsidian".into(),
        ..Default::default()
    }];
    app.bar.prefs.voice_mode = VoiceMode::Cloud;
    let sent = |app: &App| voice::names::fitting(&app.voice_config().names);
    app.bar.prefs.voice_send_names = true;
    // Sixty are closed. So is Steam, for all that the last act was about it.
    assert_eq!(sent(&app), ["Obsidian", "Discord", "Spotify"]);
    let mut apps = app.bar.inventory.apps.iter_mut();
    apps.find(|a| a.name == "Steam").unwrap().windows = vec![(0x77, 77)];
    assert_eq!(sent(&app), ["Obsidian", "Steam", "Discord", "Spotify"]);
    // Off is off, and on this PC nobody needs them.
    app.bar.prefs.voice_mode = VoiceMode::Local;
    assert!(sent(&app).is_empty());
    app.bar.prefs.voice_mode = VoiceMode::Cloud;
    app.bar.prefs.voice_send_names = false;
    assert!(sent(&app).is_empty());
    app.bar.writable = false;
}
