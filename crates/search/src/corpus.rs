use super::*;
#[derive(Default, serde::Serialize, Debug)]
pub struct Grade {
    pub correct: usize,
    pub total: usize,
}
impl Grade {
    pub fn passes(&self, percent: usize) -> bool {
        self.total > 0 && self.correct * 100 >= self.total * percent
    }
}
#[derive(Default, serde::Serialize, Debug)]
pub struct Results {
    pub alias: Grade,
    pub app: Grade,
    pub settings: Grade,
    pub acronym: Grade,
    pub typo: Grade,
    pub races: usize,
    pub wrong: usize,
}
pub fn corpus(s: &mut Search) -> Results {
    let mut result = Results::default();
    let data = s.catalog.load_full();
    // The fixed rows: apps, controls, settings and commands. Files and the
    // artifacts after them come and go, and are graded by tests of their own.
    for e in data
        .rows
        .iter()
        .take_while(|e| e.kind != Kind::File && !e.kind.artifact())
    {
        let mut check = |q: &str, n: usize, grade: &mut Grade| {
            s.query(q);
            grade.total += 1;
            grade.correct += usize::from(s.hits.iter().take(n).any(|h| h.id == e.id));
            let g = s.generation;
            if g.is_multiple_of(2) {
                s.navigate(1)
            }
            let bound = s.enter();
            let late = Hit {
                id: (e.id + 1000) % 10000,
                score: 3000,
            };
            s.merge(g - 1, &[late]);
            s.merge(g, &[late]);
            result.races += 1;
            result.wrong += usize::from(s.enter() != bound);
        };
        if !e.alias.is_empty() {
            check(&e.alias, 1, &mut result.alias)
        }
        if e.kind == Kind::App {
            check(&e.title, 1, &mut result.app)
        }
        if e.kind == Kind::Settings {
            check(&e.title, 1, &mut result.settings)
        }
        if e.kind == Kind::App && e.initials.len() > 1 {
            check(&e.initials, 3, &mut result.acronym)
        }
        if e.key.len() >= 6 && e.key.is_ascii() {
            let mut q = e.key.to_string();
            let pos = (e.id as usize * 17 + 1) % q.len();
            match e.id % 3 {
                0 => {
                    q.remove(pos);
                }
                1 => q.insert(pos, 'x'),
                _ => q.replace_range(pos..pos + 1, "z"),
            }
            check(&q, 3, &mut result.typo)
        }
    }
    result
}
#[test]
fn relevance() {
    let mut s = Search::new(CatalogSnapshot::synthetic());
    assert_eq!(s.snapshot.rows.len(), 10000);
    assert!(
        s.snapshot
            .rows
            .iter()
            .filter(|e| e.kind == Kind::Settings)
            .count()
            >= 220
    );
    let r = corpus(&mut s);
    assert!(
        r.alias.passes(100)
            && r.app.passes(99)
            && r.settings.passes(98)
            && r.acronym.passes(95)
            && r.typo.passes(90)
            && r.races >= 500
            && r.wrong == 0,
        "{r:?}"
    );
}
