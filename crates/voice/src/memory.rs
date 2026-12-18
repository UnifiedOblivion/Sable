//! Ask has a read-only snapshot. Neither transcripts nor model output are a
//! source of free-form automatic memories.
use serde::{Deserialize, Serialize};

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Entry {
    pub id: u64,
    pub body: String,
    /// Comma separated, whole-word triggers. Empty means every eligible Ask.
    pub topics: String,
    pub enabled: bool,
    pub cloud: bool,
    pub automatic: bool,
}

#[derive(Clone, Default)]
pub struct Context(pub Vec<Entry>);
impl std::fmt::Debug for Context {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Context")
            .field("count", &self.0.len())
            .finish()
    }
}

fn words(text: &str) -> String {
    let mut out = " ".to_string();
    for word in text
        .split(|c: char| !c.is_alphanumeric() && !matches!(c, '+' | '#'))
        .filter(|w| !w.is_empty())
    {
        out.push_str(&word.to_lowercase());
        out.push(' ');
    }
    out
}
impl Context {
    /// Match the user's current words only. A specific entry takes priority
    /// over a general one, and the newest entries come first within each tier.
    pub fn select(&self, prompt: &str, cloud: bool) -> Vec<&str> {
        let spoken = words(prompt);
        let mut matches = Vec::new();
        for e in &self.0 {
            if !e.enabled || (cloud && !e.cloud) {
                continue;
            }
            let general = e.topics.trim().is_empty();
            if general
                || e.topics.split(',').any(|key| {
                    let token = words(key);
                    token.len() > 1 && spoken.contains(&token)
                })
            {
                matches.push((general, e.body.as_str()));
            }
        }
        matches.sort_by_key(|p| p.0);
        matches.into_iter().take(6).map(|(_, body)| body).collect()
    }
}

// Only fixed choices cross from speech to the suggestion store. Never retain
// the utterance, or let a model generate a preference or grant permission.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Preference {
    Brief,
    Detailed,
    Bullets,
    Metric,
    Imperial,
    Clock24,
    Clock12,
}
impl Preference {
    pub fn label(self) -> &'static str {
        match self {
            Self::Brief => "I prefer concise answers.",
            Self::Detailed => "I prefer detailed answers.",
            Self::Bullets => "I prefer bullet points.",
            Self::Metric => "I prefer metric units.",
            Self::Imperial => "I prefer imperial units.",
            Self::Clock24 => "I prefer 24-hour time.",
            Self::Clock12 => "I prefer 12-hour time.",
        }
    }
    pub fn opposite(self) -> Option<Self> {
        match self {
            Self::Brief => Some(Self::Detailed),
            Self::Detailed => Some(Self::Brief),
            Self::Bullets => None,
            Self::Metric => Some(Self::Imperial),
            Self::Imperial => Some(Self::Metric),
            Self::Clock24 => Some(Self::Clock12),
            Self::Clock12 => Some(Self::Clock24),
        }
    }
    pub fn detect(s: &str) -> Option<Self> {
        if s.contains('?') && !s.contains('.') {
            return None;
        }
        let (first, rest) = s.trim().split_once(['.', '!']).unwrap_or((s, ""));
        let tail = rest.trim().to_lowercase();
        if !tail.is_empty()
            && (![
                "what ",
                "how ",
                "can you ",
                "could you ",
                "why ",
                "when ",
                "where ",
                "explain ",
                "tell me ",
                "give me ",
                "show me ",
            ]
            .iter()
            .any(|q| tail.starts_with(q))
                || [
                    "instead",
                    "actually",
                    "ignore",
                    "except",
                    "forget",
                    "don't",
                    "only ",
                    "just this",
                    "no longer",
                    "for now",
                ]
                .iter()
                .any(|w| tail.contains(w)))
        {
            return None;
        }
        match first.trim().to_ascii_lowercase().as_str() {
            "i prefer concise answers" | "i prefer short answers" | "i prefer brief replies" => {
                Some(Self::Brief)
            }
            "i prefer detailed answers" | "i prefer detailed replies" => Some(Self::Detailed),
            "i prefer bullet points" | "i prefer answers in bullet points" => Some(Self::Bullets),
            "i prefer metric units" | "i use the metric system" => Some(Self::Metric),
            "i prefer imperial units" | "i use imperial units" => Some(Self::Imperial),
            "i prefer 24-hour time"
            | "i prefer 24 hour time"
            | "i prefer twenty-four hour time" => Some(Self::Clock24),
            "i prefer 12-hour time" | "i prefer 12 hour time" | "i prefer twelve hour time" => {
                Some(Self::Clock12)
            }
            _ => None,
        }
    }
}

/// Explicit text-only Ask route, even when connectors are configured.
pub fn from_memory(text: &str) -> Option<&str> {
    let s = text.trim();
    [
        "using my memories",
        "using my memory",
        "use my memories",
        "use my memory",
    ]
    .into_iter()
    .find_map(|prefix| {
        let (head, tail) = s.split_at_checked(prefix.len())?;
        if !head.eq_ignore_ascii_case(prefix) || !tail.starts_with([' ', ':', ',', '.']) {
            return None;
        }
        let question = tail.trim_start_matches([' ', ',', ':', '.']);
        (!question.is_empty()).then_some(question)
    })
}

/// Explicit requests open an unsaved editor. They never write directly.
pub fn draft(s: &str) -> Option<&str> {
    let s = s.trim();
    ["remember that ", "please remember that "]
        .iter()
        .find_map(|prefix| {
            s.get(..prefix.len())
                .filter(|head| head.eq_ignore_ascii_case(prefix))
                .map(|_| s[prefix.len()..].trim())
                .filter(|body| !body.is_empty())
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_positive_durable_preferences() {
        for text in [
            "I prefer short answers?",
            "My phone number is 123",
            "I prefer short answers today.",
            "My patient said I prefer short answers.",
            "I prefer metric units. Actually, forget that.",
            "I prefer short answers, except for work.",
            "I prefer short answers. But not for this.",
            "I prefer my password to be secret",
            "Never remember that it is blue.",
        ] {
            assert_eq!(Preference::detect(text), None);
            assert!(draft(text).is_none());
        }
        assert_eq!(
            Preference::detect("I prefer short answers. How does it work?"),
            Some(Preference::Brief)
        );
        assert_eq!(
            draft("Please remember that I use Rust."),
            Some("I use Rust.")
        );
    }
    #[test]
    fn scoped_private_and_paused_entries() {
        let item = |body: &str, topics: &str, cloud, enabled| Entry {
            body: body.into(),
            topics: topics.into(),
            enabled,
            cloud,
            ..Default::default()
        };
        let mut context = Context(vec![
            item("generic", "", true, true),
            item("private", "project one, SABLE", false, true),
            item("off", "", true, false),
            item("on", "sable", true, true),
        ]);
        assert_eq!(context.select("Sable!", true), ["on", "generic"]);
        assert_eq!(
            context.select("project-one?", false),
            ["private", "generic"]
        );
        assert_eq!(
            context.select("disable, usable and sables", false),
            ["generic"]
        );
        context.0.push(item("cpp", "C++", true, true));
        assert_eq!(context.select("C# or C?", true), ["generic"]);
        assert_eq!(context.select("C++", true), ["cpp", "generic"]);
        assert!(!format!("{context:?}").contains("private"));
        context
            .0
            .extend((0..15).map(|_| item("another", "", true, true)));
        assert_eq!(context.select("sable", true).len(), 6);
    }
}
