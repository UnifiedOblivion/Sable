# Music players in Ask

Ask plays, shows and adds music in the player a person already has. What Sable knows of each player is one row in `crates/platform-win/src/players.rs`. There is no code for a single player.

## The ways, in their order

1. **What Windows is shown.** Play, pause, next, previous, shuffle, repeat and the place in the song go through the player's media session wherever it allows them.
2. **Its own link**, `link` in the row. It is opened in that app and in no other, and shows what is found. Nothing starts by it.
3. **Its window**, worked by `hands/player.rs`: by the ids in `parts` where the row has them, else by what any window has (a search box, a button that says it plays this title, a switch named Shuffle).
4. **Its site**, `site` in the row, in the browser, where the app is not here or has no other way to search.

Each way ends with a look at what came of it. Where all of them end, Ask says what it could not find and leaves the page open.

Sable uses no web service of a player and has no key for one. Spotify and TIDAL do not let an assistant use theirs. The one address it asks is Apple's public search, for a title in Apple Music that its own search did not find. That is **Song lookup** in the settings of Ask, and it gets the words and the country and nothing else (`acts/players/lookup.rs`).

## What works where

| Player | Play, pause, next | Shuffle, repeat, seek | Search | Play a song by name | Playlists, add |
| --- | --- | --- | --- | --- | --- |
| Apple Music | session | its bar | its window | its window | its window |
| Spotify | session | session | `spotify:search:` | only where a button in its window says so | opens one that is in sight, cannot add |
| YouTube Music | session of the browser or web app | as the browser allows | its site | as above | as above |
| TIDAL, Deezer, Amazon Music | session, where they have one | as they allow | their window, else their site | as above | as above |
| Media Player, foobar2000, MusicBee, Winamp, iTunes | session | as they allow | their window | as above | as above |
| VLC | media keys, as it has no session | no | its window | as above | as above |

For all but Apple Music this is what their documents and the general hands promise. None of them was tried.

## The ids of Apple Music

Names that its programmers gave to the parts of the window. They are the same in every language, and Apple can change them in any version. Read on 23 December 2026 in the sources of three projects that work this window: [windows-apple-music-remote](https://github.com/ahmetberber/windows-apple-music-remote) (MIT), [BrimDeck](https://github.com/MoFeng2223/BrimDeck) (Apache-2.0) and [oyenza-studio](https://github.com/lucacadalora/oyenza-studio) (MIT). No code of theirs is in Sable.

| Field | Id | Used for |
| --- | --- | --- |
| `bar` | `TransportBar` | everything of the song that plays is looked for in here |
| `play` | `TransportControl_PlayPauseStop` | the first song after a start, when there is no session yet |
| `place` | `LCDScrubber`, `Scrubber` in the small player | seek, in seconds |
| `shuffle`, `repeat` | `ShuffleButton`, `RepeatButton` | their state is read before and after |
| `marks` | `F5E7`, `E8EE`, `E8ED` | the picture on the repeat button: off, all, one. **Not proven**, taken from the font of Windows. Where they do not fit the name of the button is read, in ten languages |
| `menu` | `ActionButton` | the menu of the song that plays, with the favorite in it |
| `search`, `go` | `TextBox`, `QueryButton` | search |
| `playlist` | contains `IKIND:ePlaylist` | the playlists at the side |
| `queue` | begins with `PlayQueueListView` | what comes next, which is no result of a search |
| `page` | `PlayButtonElement`, `PlayButton` | plays a whole page |
| `away` | `Light Dismiss` | closes an open menu |
| `remove` | empty | takes a song out of a playlist. Nobody has written it down. Until it is known there is no Undo after adding |

No entry of a menu is found by its words. "Play" is the first entry with the title of the song in it that is no "next", and "Add to Playlist" is the one that opens a list with the person's own playlists.

## A new player

1. Add a row with its name, what people call it, and how Windows knows it: the beginning of its package, or its programs.
2. Give it a `link` or a `site` with `{}` where the words go, only if its maker documents one.
3. Leave `parts` alone unless you have read the ids in the app itself, with Accessibility Insights for Windows for example. Set `menus` only where the last button of a row opens a menu for that one song.
4. `every_row_can_be_used` checks the row. For ids, give the stand-in in `hands/player/player.cs` the same ones, and run `cargo test -p platform-win hands::player`.
