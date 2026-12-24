//! A song goes into one of the person's playlists. Nothing here can take it
//! out again, so it goes in only where three things are certain: that it is
//! this song, that it is this list, and that it is not in there yet. Where one
//! of them is not, the person is asked, with the song and the list by name.
use super::*;

/// What came of a song that was put into a list.
enum Landed {
    There(Row),
    /// The list was read, and it is not in there yet.
    Missing,
    /// The player asks the person something about it.
    Asks,
    /// It was gone or stuck before anybody could look.
    Lost(Why),
}
/// "“Blue Harbour” by The Lanterns", of what plays.
fn it(now: &Playing) -> String {
    called(&now.title, &now.artist)
}
/// Whether two titles by somebody are written alike, as one player does.
fn exactly(now: &Playing, title: &str, by: Option<&str>) -> bool {
    now.title == title && now.artist == by.unwrap_or_default()
}
/// Whether the player still plays the song of this title. Asked while its
/// menu is open: Windows is told of the next song a moment after the bar has
/// it, so a bar that had the title and has it no more says no as well.
pub(super) fn still(here: &Here, id: &AppId, title: &str, by: Option<&str>) -> Still {
    let (pc, stop) = (here.pc.clone(), here.stop.clone());
    let which = Which::Named(id.clone());
    let (title, by) = (title.to_owned(), by.map(str::to_owned));
    let had = std::sync::atomic::AtomicBool::new(false);
    Arc::new(move |bar: &[String]| {
        let Answer::Already(now) = pc.player(&which, Key::Now, &stop) else {
            return false;
        };
        let has = bar.iter().any(|text| text.contains(&title));
        let gone = had.fetch_or(has, SeqCst) && !has;
        now.title == title && by.as_ref().is_none_or(|by| now.artist == *by) && !gone
    })
}
/// What plays now, for somebody who meant the song of this title. Windows can
/// still be told of that one.
pub(super) fn instead(now: Option<Playing>, title: &str) -> String {
    match now.filter(|now| !now.title.is_empty() && now.title != title) {
        Some(now) => format!("{} is playing now", it(&now)),
        None => "Another song is playing now".into(),
    }
}

impl At<'_> {
    /// "This song" is the one that is heard. A song that only rests in this
    /// player is it where nothing else plays.
    fn this(&self) -> Result<Playing, Not> {
        let now = self.now().filter(|now| !now.title.is_empty());
        if let Some(now) = now.as_ref().filter(|now| now.state == State::Playing) {
            return Ok(now.clone());
        }
        let mut all = self.here.pc.players(&self.here.stop).into_iter();
        let heard = |p: &Playing| p.state == State::Playing && !self.id.plays_as(&p.player);
        if let Some(other) = all.find(heard) {
            return Err(self.not(self.elsewhere(&other)));
        }
        now.ok_or_else(|| self.not(format!("Nothing is playing in {}", self.name)))
    }
    fn elsewhere(&self, other: &Playing) -> String {
        let there = AppId::of_player(&other.player, self.here.known().entries()).name;
        let what = match other.title.is_empty() {
            true => "Something".into(),
            false => it(other),
        };
        let name = &self.name;
        format!("{what} is playing in {there}, not {name}. Say the song’s name to add it in {name}")
    }
    /// A question with this one song and this one list in it. A yes is to
    /// them and to nothing else.
    fn sure(&self, asks: String, song: &Row, list: &str, unread: bool) -> Worked {
        let act = Act::Music {
            player: Some(self.name.clone()),
            what: Music::Song {
                title: song.title().to_owned(),
                by: Some(song.by().to_owned()).filter(|by| !by.is_empty()),
            },
            then: Then::AddTo(list.to_owned()),
        };
        work::question(asks, "Add".into(), work::Held::Music(act, unread))
    }

    pub(super) fn add(&self, what: &Music, list: &str) -> Result<Worked, Not> {
        let mut this = None;
        let (title, by) = match what {
            Music::This => {
                let now = this.insert(self.this()?);
                (now.title.clone(), Some(now.artist.clone()))
            }
            Music::Song { title, by } => (title.clone(), by.clone()),
            Music::Words(words) => (words.clone(), None),
            _ => return Ok(not("Sable can only add one song at a time to a playlist").into()),
        };
        let by = by.filter(|by| !by.trim().is_empty());
        self.open()?;
        let (all, whole) = self.lists()?;
        // Over a question about the list, "this" stays the song it is now.
        let meant_song = Music::Song {
            title: title.clone(),
            by: by.clone(),
        };
        let asks_with = if this.is_some() { &meant_song } else { what };
        let Some(i) = self.list(list, &all, whole, asks_with)? else {
            return Err(self.no_list(list, &all, whole));
        };
        let name = &all[i];
        let twins = || {
            let says = format!("Two playlists are named {}. Rename one first", quoted(name));
            self.not(says)
        };
        // The menu it goes through has nothing but the name.
        if all.iter().filter(|l| *l == name).count() > 1 {
            return Err(twins());
        }
        if let Some(now) = this.as_ref().filter(|now| now.state != State::Playing) {
            // It rests, and something is heard that shows Windows no song.
            if self.here.pc.sounds() {
                let asks = format!(
                    "{} is paused in {}, and another app is playing sound. Add it to {}?",
                    it(now),
                    self.name,
                    quoted(name)
                );
                let song = plain(&title, by.as_deref());
                return Ok(self.sure(asks, &song, name, false));
            }
        }
        // One that was named and is the very song that plays needs no search.
        let this = this.or_else(|| self.now().filter(|now| exactly(now, &title, by.as_deref())));

        let (there, whole) = self.songs(i, name, this.is_none())?;
        let already = |song: &str| {
            let _ = self.order(Order::Home);
            Ok(already(&format!("{} is already in {}", quoted(song), quoted(name))).into())
        };
        let (row, song) = match &this {
            Some(now) => (None, plain(&now.title, by.as_deref())),
            None => {
                // With both its names it can be known there, and nothing has
                // to be searched for.
                if let (Fit::One(k), true) = (
                    self.meant(&there, &title, by.as_deref(), Of::Song),
                    by.is_some(),
                ) {
                    return already(there[k].title());
                }
                let (row, k) = match self.agreed {
                    true => self.find_that(&title, by.as_deref(), name)?,
                    false => self.find(&title, by.as_deref(), Of::Song, true)?,
                };
                (Some(k), row)
            }
        };
        let whose = called(song.title(), song.by());
        let is = |same: fn(Tune, Tune) -> bool| there.iter().any(|r| same(of(r), of(&song)));
        if is(pick::very_same) {
            return already(song.title());
        }
        // What was not seen is not missing. And what cannot be seen to its end
        // any more, before nobody waits for it, is not begun: a yes has all of
        // the time again.
        let maybe = is(pick::same) || is(pick::may_be);
        let late = self.left() < ADDS;
        if !self.unread && (!whole || maybe) || late {
            let _ = self.order(Order::Home);
            let list = quoted(name);
            let asks = if self.unread || whole && !maybe {
                format!("Add {whose} to {list} in {}?", self.name)
            } else if whole {
                format!(
                    "{list} in {} may already have {whose}. Add it anyway?",
                    self.name
                )
            } else {
                format!(
                    "Couldn’t read all of {list} in {}. Add {whose} anyway?",
                    self.name
                )
            };
            return Ok(self.sure(asks, &song, name, true));
        }

        let order = Order::Add {
            row,
            list: name.clone(),
        };
        let still = match &this {
            Some(now) => still(self.here, &self.id, &now.title, Some(&now.artist)),
            None => any_song(),
        };
        match self.order_for(order, &still)? {
            Said::Done => {}
            Said::Lost(Lost::Twins) => return Err(twins()),
            Said::Lost(Lost::Song) => {
                let now = instead(self.now(), song.title());
                let says = format!("{now}, so Sable didn’t add {whose} to {}", quoted(name));
                return Err(self.not(says));
            }
            _ => {
                let says = format!("Couldn’t add {whose} to {} in {}", quoted(name), self.name);
                return Err(self.not(says));
            }
        }
        let other = (0..all.len()).find(|o| *o != i);
        let landed = self.lands(i, other, &song);
        if self.here.stop.stopped() {
            let mut stopped = Worked::from(Outcome::Stopped);
            stopped.left = Some(format!("Tried to add {whose} to {}", quoted(name)));
            return Ok(stopped);
        }
        let asked = format!("Asked {} to add {whose} to {}", self.name, quoted(name));
        let row = match landed {
            Landed::There(row) => row,
            // They have to see its question, so it stays as it is.
            Landed::Asks => return Err(self.asks()),
            Landed::Missing => {
                let _ = self.order(Order::Home);
                let says = format!("{asked}, but couldn’t confirm it’s there");
                return Ok(unseen(says).into());
            }
            Landed::Lost(why) => {
                let how = match why {
                    Why::Gone => "it closed",
                    Why::Hangs => "it stopped responding",
                    _ => "you were using it",
                };
                let says = format!("{asked}, but {how} before Sable could confirm it’s there");
                let mut worked = Worked::from(unseen(says));
                worked.touched = why == Why::Taken;
                return Ok(worked);
            }
        };
        let _ = self.order(Order::Home);
        let back = self
            .window
            .get()
            .filter(|_| !self.known.parts.remove.is_empty());
        let back = back.map(|window| {
            Way::Window(Undoing::Added {
                window,
                app: self.name.clone(),
                parts: &self.known.parts,
                list: name.clone(),
                row,
            })
        });
        let says = format!("Added {whose} to {} in {}", quoted(name), self.name);
        Ok(Worked::from(done(says)).with(back))
    }
    /// The songs of one of the lists, and whether these are all of them. New
    /// ones stand at its end, which is read in any case. `searches`: the song
    /// has to be found after that.
    fn songs(&self, i: usize, name: &str, searches: bool) -> Result<(Vec<Row>, bool), Not> {
        // Who has said yes does not wait for all of it once more.
        if !self.unread {
            self.here
                .says(&format!("Reading {}…", quoted(name)), &self.name)
        }
        if self.order(Order::Open(i))? != Said::Done {
            return Ok((vec![], false));
        }
        let after = if searches { SEARCHES + ADDS } else { ADDS };
        let time = READS.min(self.left().saturating_sub(after));
        let all = (!self.unread).then_some(time);
        let (rows, mut whole) = match self.order(Order::Songs { all, until: None })? {
            Said::Rows { rows, whole, .. } => (rows, whole),
            _ => (vec![], false),
        };
        // The head of an empty list is a row. More of them, and no song among
        // them, are rows that nobody here can read.
        whole &= rows.len() < 2 || rows.iter().any(Row::song);
        Ok((rows, whole))
    }
    /// The new song as it stands in the list now. `other` is any other list.
    fn lands(&self, i: usize, other: Option<usize>, song: &Row) -> Landed {
        let end = Instant::now() + LANDS;
        let ask = |order: Order| match self.window.get() {
            Some(window) if !self.here.stop.stopped() => {
                let (parts, terms) = (&self.known.parts, self.terms());
                self.here
                    .pc
                    .in_player(window, parts, order, &terms, &any_song())
            }
            _ => Err(Why::Gone),
        };
        let lost = |why: Why| match why {
            Why::Gone | Why::Hangs | Why::Taken => Landed::Lost(why),
            _ => Landed::Missing,
        };
        let mut fresh = false;
        loop {
            // It can take its time before it asks whether a song may stand in
            // there twice.
            match ask(Order::Asks) {
                Ok(Said::There { asks: true, .. }) => return Landed::Asks,
                Err(why @ (Why::Gone | Why::Hangs)) => return Landed::Lost(why),
                _ => {}
            }
            let rows = match ask(Order::Open(i)) {
                Ok(Said::Done) => ask(Order::Songs {
                    all: None,
                    until: None,
                }),
                other => other,
            };
            match rows {
                Ok(Said::Rows { rows, .. }) => {
                    let mut rows = rows.into_iter().rev();
                    if let Some(row) = rows.find(|r| pick::same(of(r), of(song))) {
                        return Landed::There(row);
                    }
                }
                Err(why) => return lost(why),
                Ok(_) => {}
            }
            if fresh && Instant::now() >= end || self.left().is_zero() {
                return Landed::Missing;
            }
            // Some pages are only new once they were left.
            if !std::mem::replace(&mut fresh, true) {
                let _ = ask(other.map_or(Order::Home, Order::Open));
            }
            if self.here.stop.wait(LOOK) {
                return Landed::Missing;
            }
        }
    }
}
