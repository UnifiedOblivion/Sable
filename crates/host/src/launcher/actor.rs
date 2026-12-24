//! Search as the pictures in `scenes` use it: a PC with a few apps and files
//! on it that are nobody's.
use super::*;

/// How large its window is.
pub const ROOM: (f32, f32) = (NARROW + 40., 524.);
/// What lies in the folders, and how many bytes it has.
const FILES: [(&str, &str, u64); 6] = [
    (
        "Shoreline, first draft.pdf",
        "Studio  ›  Field notes",
        2_516_582,
    ),
    ("shoreline-at-dusk.png", "Pictures", 1_849_920),
    ("Shoreline depths.csv", "Studio  ›  Field notes", 38_912),
    ("Shoreline walk.mp4", "Videos", 48_516_582),
    ("shoreline.svg", "Studio  ›  Atlas", 12_800),
    ("Lake house costs.xlsx", "Studio  ›  Lake house", 81_240),
];
impl Launcher {
    /// The field alone, with nothing typed.
    pub fn cast(prefs: &Preferences, hue: u32, apps: &[(String, Arc<Image>)]) -> Self {
        let mut bar = Self::new(true);
        bar.prefs = Preferences {
            search_compact: true,
            ..prefs.clone()
        };
        bar.hue = hue;
        bar.preview = false;
        let mut cache = icons::Cache::new(0, 0, false, None);
        let mut listed = vec![];
        for (i, (name, icon)) in apps.iter().enumerate() {
            let id = format!("app-{i}");
            cache.images.insert(id.clone(), icon.clone());
            listed.push(Application {
                id,
                name: name.clone(),
                target: format!("C:/Program Files/{name}/{name}.exe"),
                source: "Start menu",
                ..Default::default()
            })
        }
        bar.install(Inventory {
            apps: listed,
            ..Default::default()
        });
        bar.icons = Some(cache);
        bar.set("");
        bar.update(1., true);
        bar
    }
    /// Type this, and let the files with it in their names come in.
    pub fn typed(&mut self, query: &str) {
        self.set(query);
        self.reset_blink();
        if query.is_empty() {
            return;
        }
        let now = artifacts::now_ms();
        let named = |name: &str| name.to_lowercase().contains(&query.to_lowercase());
        for (i, (name, place, bytes)) in FILES.iter().enumerate() {
            if named(name) {
                let info = search::FileInfo {
                    bytes: *bytes,
                    modified_ms: Some(now - 2_820_000 * (i * i + 1) as u64),
                };
                let path = format!("C:/{}/{name}", place.replace("  ›  ", "/"));
                let batch = self.search.generation;
                self.search
                    .add_file_with_info(batch, name, &path, place, Some(info))
            }
        }
        self.place_web_row()
    }
}
