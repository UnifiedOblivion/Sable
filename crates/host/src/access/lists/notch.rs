//! The Top Notch as a list: its resting line, its tabs and what they hold,
//! and what the voice hears, thinks and answers.
use super::*;
// The Notch has a control of the same name.
use crate::access::Level as Range;
use crate::steps::files::says;
use island::{ConnectorCard, Control, Errand};

pub fn notch_list(n: &Island, frame: Frame) -> Tree {
    let mut list = List::new(Part::Pane, "Notch", frame);
    let found = spots(frame.area(), (6., 6.), |x, y| n.control(x, y));
    // A screen reader goes through it as the eye does: the tabs, the words,
    // what can be done, and last the way out.
    let rank = |k: Control| match k {
        Control::Tab(_) => 0,
        // What can be done about the line comes first on it. Under a
        // question or a list it is the way out, and the safe answer leads.
        Control::StopRun | Control::Undo | Control::Offer if n.state != State::Steps => 0,
        Control::StopRun | Control::Dismiss | Control::Steps if n.state == State::Steps => 2,
        Control::Settings | Control::Close if n.state == State::Expanded => 2,
        _ => 1,
    };
    for s in found.iter().filter(|s| rank(s.what) == 0) {
        add(&mut list, n, s)
    }
    words(&mut list, n);
    for turn in 1..=2 {
        for s in found.iter().filter(|s| rank(s.what) == turn) {
            add(&mut list, n, s)
        }
    }
    list.finish()
}
/// The line the resting Notch shows, in words.
fn resting(n: &Island) -> String {
    let r = &n.readout;
    let left = r.countdown.map(|c| format!("{} left", clock(c.seconds)));
    let agent = n.agent_ear().map(|s| {
        let name = if s.main_signal() == Some(s.state) {
            agent_name(s)
        } else {
            s.children
                .iter()
                .find(|c| c.state == s.state && !c.title.is_empty())
                .map_or("Sub-agent", |c| c.title.as_str())
        };
        format!("{name} {}", agent_state(s.state).to_lowercase())
    });
    let track = if n.playing {
        n.player.title.as_str()
    } else {
        ""
    };
    let recording = if n.recording {
        "Recording the screen"
    } else {
        ""
    };
    let errand = match n.errand {
        Some(Errand::Update(share)) => format!("Update {share}% downloaded"),
        Some(Errand::LowBattery(left)) => format!("Battery low, {left}%"),
        Some(of) => says::sign(of),
        None => String::new(),
    };
    let deed = n.steps.words();
    joined([
        "Notch",
        n.notice.as_deref().unwrap_or(&deed),
        &r.time,
        &r.date,
        &r.temp,
        r.sky.map_or("", widgets::weather_face::condition),
        recording,
        left.as_deref().unwrap_or_default(),
        &errand,
        agent.as_deref().unwrap_or_default(),
        track,
    ])
}
fn clock(seconds: u32) -> String {
    side::remaining(seconds as u64 * 1000)
}
/// What the Notch says and shows, apart from its controls.
fn words(list: &mut List, n: &Island) {
    let (w, h) = n.surface_size();
    let left = 250. - w / 2.;
    match n.state {
        State::Rest => {}
        State::Steps => {
            let head = n.bar.x;
            list.text(0, "deed", &n.steps.words(), (left, 0., w, head));
            if n.steps.hears() {
                list.text(0, "hears", "Listening for your answer", (left, 0., w, head))
            }
            if n.steps.asks() {
                return;
            }
            for (i, (step, at)) in n.listed_steps().enumerate() {
                let said = joined([step.says.as_str(), step.mark.word(), &step.far]);
                list.text(0, &format!("step {i}"), &said, at)
            }
        }
        State::Glance => {
            let notice = n.notice.as_deref().unwrap_or_default();
            list.text(0, "notice", notice, (left, 0., w, h));
        }
        State::Active => {
            let head = n.size.1.x;
            let state = if n.recording {
                "Recording the screen"
            } else {
                n.mood_label(n.mood)
            };
            list.text(0, "state", state, (left, 0., w, head));
            let below = (left, head, w, (h - head).max(0.));
            if n.is_reply() {
                let asked = format!("You asked, {}", n.reply_question);
                let asked = if n.reply_question.is_empty() {
                    ""
                } else {
                    &asked
                };
                list.text(0, "question", asked, below);
            }
            if let Some(p) = &n.live_preview {
                list.text(0, "words", &p.combined(), below);
                list.text(0, "status", &n.answer_status, below)
            }
            if let Some(ConnectorCard::Write { name, summary, .. }) = &n.connector {
                list.text(
                    0,
                    "write",
                    &joined([name.as_str(), summary.as_str()]),
                    below,
                )
            }
        }
        State::Expanded => {
            // What stands under the signs, inside the sides of the panel.
            let body = (40., 46., 420., (h - 60.).max(0.));
            match n.tab {
                0 if !n.shortcuts_visible() || n.strip_visible() => {
                    let p = &n.player;
                    let track = joined([p.title.as_str(), p.artist.as_str()]);
                    list.text(0, "track", &track, body)
                }
                1 if n.shelf.is_empty() => {
                    let empty = "Drop files here, or capture a region";
                    list.text(0, "empty", empty, body)
                }
                3 if n.agents.approval.is_some() => {
                    if let Some(a) = &n.agents.approval {
                        list.text(0, "request", &a.words, body)
                    }
                }
                3 if n.agents.rows.is_empty() => {
                    let empty = if n.agents.paused {
                        "Monitoring is paused"
                    } else {
                        "No active agents"
                    };
                    list.text(0, "empty", empty, body)
                }
                4 if !n.tray.power => list.text(0, "tray", n.tray.status, body),
                _ => {}
            }
        }
    }
}
/// One control: its name, what it is, and how it stands.
fn add(list: &mut List, n: &Island, s: &Spot<Control>) {
    use Control::*;
    let what = What::Notch(s.what);
    let mut button = |group: Option<&str>, name: &str| {
        let parent = group.map_or(0, |g| list.group(Part::Group, g));
        let at = list.items.len();
        list.spot(parent, Part::Button, what, name.into(), s);
        at
    };
    match s.what {
        Expand => {
            let i = button(None, &resting(n));
            list.items[i].open = Some(false)
        }
        Steps => {
            let open = n.state == State::Steps;
            let name = if open {
                "Close steps".into()
            } else {
                resting(n)
            };
            let i = button(None, &name);
            list.items[i].open = Some(open)
        }
        Jobs => {
            let name = n.errand.map_or_else(String::new, says::sign);
            button(None, &name);
        }
        StopRun => {
            let i = button(None, "Stop");
            if !n.steps.files {
                list.items[i].keys = "Esc".into()
            }
        }
        Undo => {
            button(None, "Undo");
        }
        Offer => {
            let Some(island::steps::Key::Offer(name)) = n.steps.key() else {
                return;
            };
            button(None, name);
        }
        Answer(i) => match &n.steps.ask {
            Some(island::steps::Ask::May { no, yes }) => {
                let at = button(None, if i == 0 { no } else { yes });
                if i == 0 {
                    list.items[at].help = "Selected if you don’t respond".into();
                    list.items[at].keys = "Esc".into()
                }
            }
            Some(island::steps::Ask::Which(answers)) => {
                let Some(answer) = answers.get(i) else {
                    return;
                };
                let all = answers.len() as i32;
                let at = button(None, &answer.name);
                list.items[at].place = Some((i as i32 + 1, all));
                list.items[at].keys = (i + 1).to_string()
            }
            None => {}
        },
        Dismiss => {
            let name = match n.steps.files {
                true => says::LATER,
                false => "None of these",
            };
            let i = button(None, name);
            list.items[i].keys = "Esc".into()
        }
        StopTimer(_) => {
            let i = button(None, "Stop timer");
            let left = n.readout.countdown.map(|c| clock(c.seconds));
            list.items[i].help = left.map_or_else(String::new, |l| format!("{l} left"))
        }
        Tab(i) => {
            let tabs = list.group(Part::Tabs, "Tabs");
            let e = list.spot(tabs, Part::Tab, what, Island::tab_name(i).into(), s);
            e.chosen = Some(n.tab == i);
            e.place = Some((i as i32 + 1, 5))
        }
        TrayItem(i, menu) => {
            let Some(row) = n.tray.rows.get(i) else {
                return;
            };
            let icons = list.group(Part::Group, "Tray icons");
            let name = if menu {
                format!("{} menu", row.name)
            } else {
                row.name.clone()
            };
            let e = list.spot(icons, Part::Button, what, name, s);
            if menu {
                e.open = Some(false)
            } else {
                e.help = row.status.clone()
            }
        }
        HiddenIcons => {
            button(None, "Hidden icons");
        }
        PowerOptions => {
            let i = button(None, "Power");
            list.items[i].open = Some(n.tray.power)
        }
        PowerChoice(i) => {
            let Some((name, effect, _, _)) = island::POWER.get(i) else {
                return;
            };
            let armed = n.tray.armed == Some(i);
            let name = if armed {
                format!("{name}, press again to confirm")
            } else {
                (*name).into()
            };
            let at = button(Some("Power options"), &name);
            list.items[at].help = (*effect).into()
        }
        TrayPage | AgentPage => {
            button(None, "Next page");
        }
        History(true) => {
            button(None, "Earlier");
        }
        History(false) => {
            button(None, "Latest");
        }
        FollowUp => {
            button(None, "Follow up");
        }
        AskHistory => {
            button(None, "History");
        }
        Source(i) => {
            let site = n.sources.get(i).map_or("", |s| s.0.as_str());
            button(Some("Sources"), site);
        }
        Dispatch => {
            button(None, "Dispatch");
        }
        FocusAgent(i) => {
            let Some(a) = n.agents.rows.get(i) else {
                return;
            };
            let rows = list.group(Part::List, "Agents");
            let signal = a.main_signal();
            let name = joined([
                agent_name(a),
                agent_state(signal.unwrap_or(Status::Waiting)),
            ]);
            let e = list.spot(rows, Part::ListItem, what, name, s);
            // The row may move as others come and go.
            e.id = number(&format!("agent {}", a.id));
            let detail = if signal == Some(a.state) {
                a.detail.as_str()
            } else {
                ""
            };
            let kids = a
                .children
                .iter()
                .flat_map(|c| [c.title.as_str(), agent_state(c.state)]);
            e.help = joined(
                [a.harness.label(), a.project.as_str(), detail]
                    .into_iter()
                    .chain(kids),
            );
            e.place = Some((i as i32 + 1, n.agents.rows.len() as i32))
        }
        Review(action) => {
            let Some(a) = &n.agents.approval else { return };
            let at = button(None, action.name());
            list.items[at].id = number(&format!("review {:?} {action:?}", a.session.request()));
            list.items[at].enabled = a.enabled(action);
            list.items[at].help = a.words.clone();
        }
        Decision(i, yes) => {
            let Some(a) = n.agents.rows.get(i) else {
                return;
            };
            let rows = list.group(Part::List, "Agents");
            let name = if yes { "Approve" } else { "Deny" };
            let e = list.spot(rows, Part::Button, what, name.into(), s);
            e.id = number(&format!("agent {} {yes}", a.id));
            e.help = joined([
                agent_name(a),
                a.pending_prompt.as_deref().unwrap_or_default(),
            ])
        }
        Close => {
            let (name, keys) = match n.state {
                State::Active if n.recording => ("Discard recording", ""),
                State::Active if n.is_reply() => ("Close answer", ""),
                State::Active => ("Cancel", "Esc"),
                _ => ("Close", "Esc"),
            };
            let i = button(None, name);
            list.items[i].keys = keys.into()
        }
        Accept => {
            let name = if n.is_reply() {
                "Copy answer"
            } else if n.recording {
                "Stop and save"
            } else {
                "Finish"
            };
            button(None, name);
        }
        EditApply => {
            button(None, "Apply");
        }
        EditCopy => {
            button(None, "Copy");
        }
        EditCancel => {
            let i = button(None, "Cancel");
            list.items[i].keys = "Esc".into()
        }
        EditCompare => {
            let before = n
                .live_preview
                .as_ref()
                .is_some_and(|p| p.label == "Original");
            let i = button(None, "Show original text");
            list.items[i].on = Some(before)
        }
        VoiceEngine => {
            let i = button(None, "Voice engine");
            list.items[i].value = Some(n.engine_label.into())
        }
        VoiceStyle => {
            let i = button(None, "Writing style");
            list.items[i].value = Some(match &n.live_preview {
                Some(p) if n.state == State::Active => p.style.clone(),
                _ => n.style_label.into(),
            })
        }
        CircleReference => {
            button(None, "Circle");
        }
        ChooseStyle(style) => {
            let now = n.live_preview.as_ref().map_or("", |p| p.style.as_str());
            let i = button(Some("Writing style"), style.label());
            list.items[i].chosen = Some(now == style.label())
        }
        WriteDecision(yes) => {
            button(None, if yes { "Approve" } else { "Cancel" });
        }
        Media(i) => {
            let name = match i {
                0 => "Previous",
                1 if n.playing => "Pause",
                1 => "Play",
                _ => "Next",
            };
            button(Some("Player"), name);
        }
        HubShortcut(i) => {
            let Some(tile) = n.hub.get(i) else { return };
            let at = button(Some("Favorites"), &tile.label);
            list.items[at].on = tile.on
        }
        SwitchHub => {
            let name = if n.shortcuts_visible() {
                "Player"
            } else {
                "Shortcuts"
            };
            button(None, name);
        }
        Scrub => {
            let player = list.group(Part::Group, "Player");
            let most = n.player.duration.max(1.) as f64;
            let e = list.spot(player, Part::Slider, what, "Position".into(), s);
            e.level = Some(Range {
                now: (n.progress as f64 * most).round(),
                most,
                step: 5.,
            });
            let part = |v: f32| clock(v.max(0.) as u32);
            e.value = Some(format!(
                "{} of {}",
                part(n.progress * n.player.duration),
                part(n.player.duration)
            ))
        }
        Quick(i) => {
            let Some((_, name, value)) = n.quick(i) else {
                return;
            };
            // The icon end of a level opens it in Search. The level itself is
            // the slider beside it.
            let level = i < 3 && percent(value).is_some();
            let name = if level {
                format!("{name} in Search")
            } else {
                name.clone()
            };
            let at = button(Some("Quick controls"), &name);
            let e = &mut list.items[at];
            match value.as_str() {
                "On" => e.on = Some(true),
                "Off" => e.on = Some(false),
                "" => {}
                _ if level => {}
                word => e.value = Some(word.into()),
            }
        }
        Level(i) => {
            let Some((_, name, value)) = n.quick(i) else {
                return;
            };
            let controls = list.group(Part::Group, "Quick controls");
            let e = list.spot(controls, Part::Slider, what, name.clone(), s);
            e.value = Some(value.clone());
            e.level = n.shown(i).map(|v| Range {
                now: (v as f64 * 100.).round(),
                most: 100.,
                step: 5.,
            })
        }
        CustomizeStrip => {
            button(Some("Quick controls"), "Add quick controls");
        }
        Command(i) => {
            let name = match i {
                0 => "Start dictation",
                1 => "Open Search",
                _ if n.player.title.is_empty() => "Hub shortcuts",
                _ => "Now playing",
            };
            button(Some("Commands"), name);
        }
        Settings => {
            button(None, "Settings");
        }
        Widget(i) => {
            let Some(w) = n.widgets.get(i) else { return };
            let at = button(Some("Widgets"), w.name);
            list.items[at].value = (!w.words.is_empty()).then(|| w.words.clone())
        }
        Item(i) => {
            let Some(item) = n.shelf.get(i) else { return };
            let cells = list.group(Part::List, "Shelf");
            let name = joined([item.title.as_str(), item.tag, item.detail.as_str()]);
            let e = list.spot(cells, Part::ListItem, what, name, s);
            e.id = number(&format!("shelf {}", item.id));
            e.open = Some(false);
            e.place = Some((i as i32 + 1, n.shelf.len().min(island::SHELF) as i32))
        }
    }
}
