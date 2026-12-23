//! What a widget shows, the faces it can wear and where it stands. The same
//! kinds appear on the Dock, in the Notch's Hub and on the desktop.
use crate::screens::MonitorKey;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

macro_rules! kinds {
    ($name:ident: $first:ident $(,$other:ident)*) => {
        #[derive(Clone,Copy,Debug,Default,Serialize,Deserialize,PartialEq,Eq,PartialOrd,Ord,Hash)]
        pub enum $name { #[default] $first, $($other),* }
        impl $name { pub const ALL: &'static [Self] = &[Self::$first, $(Self::$other),*]; }
    }
}
kinds!(WidgetKind: Clock, Weather, Calendar, Timer, Media, System, Battery, Storage, Agents, Notes);
kinds!(WidgetSize: Small, Medium, Large);

impl WidgetKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Clock => "Clock",
            Self::Weather => "Weather",
            Self::Calendar => "Calendar",
            Self::Timer => "Focus timer",
            Self::Media => "Now playing",
            Self::System => "System",
            Self::Battery => "Battery",
            Self::Storage => "Storage",
            Self::Agents => "Agents",
            Self::Notes => "Notes",
        }
    }
    /// The faces it can wear. The first is what it wears untouched. Settings
    /// and the file name a face by its place here, so a new one goes last.
    pub fn faces(self) -> &'static [&'static str] {
        match self {
            Self::Clock => &["Digits", "Dial", "Flip", "Points"],
            Self::Weather => &["Scene", "Hours", "Gauge"],
            Self::Calendar => &["Month", "Week", "Agenda"],
            Self::Timer => &["Ring", "Ticks", "Points"],
            Self::Media => &["Cover", "Wave", "Record"],
            Self::System => &["Rings", "Bars", "Trace"],
            Self::Battery => &["Cell", "Ring", "Ticks"],
            Self::Storage => &["Bars", "Rings", "Map"],
            Self::Agents => &["List", "Grid"],
            Self::Notes => &["List", "Card"],
        }
    }
    /// Whether the Dock has room for it as an instrument.
    pub fn on_dock(self) -> bool {
        matches!(
            self,
            Self::Clock | Self::Weather | Self::Timer | Self::Media | Self::System | Self::Battery
        )
    }
    /// Whether the Notch's Hub can hold it as a tile.
    pub fn on_hub(self) -> bool {
        !matches!(self, Self::Media | Self::Agents)
    }
}

/// The most widgets the Hub shows at once, and the most the desktop holds.
pub const HUB_WIDGETS: usize = 3;
pub const DESK_WIDGETS: usize = 16;

/// A widget standing on the desktop, under every window.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct DeskWidget {
    /// Its own for as long as it stands. Never zero.
    pub id: u32,
    pub kind: WidgetKind,
    pub size: WidgetSize,
    /// A face of its own, or the one every widget of its kind wears.
    pub face: Option<u8>,
    pub screen: MonitorKey,
    /// Its place as a share of the room it has to move in: 0 is the left or
    /// the top of the work area, 1 the right or the foot.
    pub x: f32,
    pub y: f32,
}
impl Default for DeskWidget {
    fn default() -> Self {
        Self {
            id: 0,
            kind: WidgetKind::default(),
            size: WidgetSize::Medium,
            face: None,
            screen: MonitorKey::default(),
            x: 1.,
            y: 0.,
        }
    }
}
impl DeskWidget {
    /// Every widget with an id of its own, a face its kind has and a place on
    /// the display, and no more of them than the desktop holds.
    pub(crate) fn tidy(widgets: &mut Vec<Self>) {
        let mut ids = HashSet::new();
        widgets.truncate(DESK_WIDGETS);
        for w in widgets.iter_mut() {
            let share = |v: f32, or: f32| if v.is_finite() { v.clamp(0., 1.) } else { or };
            w.x = share(w.x, 1.);
            w.y = share(w.y, 0.);
            w.face = w.face.filter(|&f| usize::from(f) < w.kind.faces().len());
            if w.id == 0 || !ids.insert(w.id) {
                w.id = (1..).find(|id| !ids.contains(id)).unwrap_or(1);
                ids.insert(w.id);
            }
        }
    }
}

/// The Dock's instruments from left to right: each once, only those it has
/// room for, and always the weather and the clock, which have switches of
/// their own.
pub(crate) fn tidy_dock(widgets: &mut Vec<WidgetKind>) {
    let mut seen = HashSet::new();
    widgets.retain(|k| k.on_dock() && seen.insert(*k));
    for kind in [WidgetKind::Weather, WidgetKind::Clock] {
        if !widgets.contains(&kind) {
            widgets.push(kind)
        }
    }
}
pub(crate) fn tidy_hub(widgets: &mut Vec<WidgetKind>) {
    let mut seen = HashSet::new();
    widgets.retain(|k| k.on_hub() && seen.insert(*k));
    widgets.truncate(HUB_WIDGETS);
}
pub(crate) fn tidy_faces(faces: &mut BTreeMap<WidgetKind, u8>) {
    faces.retain(|kind, face| *face != 0 && usize::from(*face) < kind.faces().len());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preferences::Preferences;

    #[test]
    fn every_kind_has_faces_and_a_name() {
        for kind in WidgetKind::ALL {
            assert!(kind.faces().len() >= 2, "{kind:?}");
            assert!(!kind.label().is_empty());
        }
    }

    #[test]
    fn widgets_are_tidied_and_survive_the_file() {
        use WidgetKind::*;
        let p = Preferences::restore(
            br#"{"dock_widgets":["Timer","Storage","Timer","Moon","Clock"],
            "hub_widgets":["Media","System","Calendar","System","Notes","Timer"],
            "widget_faces":{"Clock":2,"Weather":9,"System":0},
            "desk_widgets":[{"id":4,"kind":"Clock","face":1,"x":7,"y":-1},{"id":4,"kind":"Notes","face":8},{"kind":"Fly"},{"kind":"Timer"}],
            "show_clock":false}"#,
        );
        assert_eq!(p.dock_widgets, [Timer, Clock, Weather]);
        assert_eq!(p.hub_widgets, [System, Calendar, Notes]);
        assert_eq!((p.face(Clock), p.face(Weather), p.face(System)), (2, 0, 0));
        assert_eq!(p.desk_widgets.len(), 3);
        assert_eq!((p.desk_widgets[0].x, p.desk_widgets[0].y), (1., 0.));
        assert_eq!(p.desk_widgets[1].face, None);
        let mut ids: Vec<_> = p.desk_widgets.iter().map(|w| w.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), 3);
        assert!(!ids.contains(&0) && !p.show_clock);
        assert_eq!(Preferences::restore(&p.merge(b"{}")), p);
    }

    #[test]
    fn a_new_profile_has_the_dock_it_always_had() {
        let p = Preferences::default();
        assert_eq!(p.dock_widgets, [WidgetKind::Weather, WidgetKind::Clock]);
        assert!(p.desk_widgets.is_empty() && p.hub_widgets.is_empty());
    }
}
