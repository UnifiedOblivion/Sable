# Music players in Ask

Ask plays, searches for and adds music in the player you already use. What Sable knows about each player is a single row in `crates/platform-win/src/players.rs` — there is no player-specific code.

## How Ask controls a player

Sable tries these methods in order:

1. **Windows media session.** Play, pause, next, previous, shuffle, repeat and seeking go through the player’s Windows media session wherever it supports them.
2. **The player’s own link (`link`).** Opens search results directly inside that app without starting playback.
3. **The player’s window (`hands/player.rs`).** Uses known control IDs in `parts` where available, or falls back to standard window controls (a search box, a button that plays the matching title, or a switch named Shuffle).
4. **The player’s website (`site`).** Opens results in your browser when the app isn’t installed or has no other way to search.

After each step, Sable checks the result. If nothing can be started automatically, Ask tells you what it couldn’t find or start and leaves the page open.

Sable doesn’t use player web APIs and doesn’t require API keys — Spotify and TIDAL don’t allow assistants to use theirs. The only external request is Apple’s public search, used when Apple Music’s own search finds no clear match. You can turn this off under **Song lookup** in **Settings → Ask**; it sends only the song name, artist (if named) and your PC’s country (`acts/players/lookup.rs`).

## What works where

| Player | Play, pause, next | Shuffle, repeat, seek | Search | Play a song by name | Playlists, add |
| --- | --- | --- | --- | --- | --- |
| Apple Music | Media session | Player bar | App window | App window | App window |
| Spotify | Media session | Media session | `spotify:search:` | Only when a matching Play button is visible | Opens a visible playlist; can’t add |
| YouTube Music | Browser or web app session | As the browser allows | Website | As above | As above |
| TIDAL, Deezer, Amazon Music | Media session (where supported) | As supported | App window, else website | As above | As above |
| Media Player, foobar2000, MusicBee, Winamp, iTunes | Media session | As supported | App window | As above | As above |
| VLC | Media keys (no session) | No | App window | As above | As above |

For every player other than Apple Music, this table reflects their documentation and Sable’s general window controls; those players haven’t been tested directly.

## Apple Music control IDs

These are internal automation IDs from Apple Music’s window. They stay the same across languages, though Apple can change them in any update. Collected on 23 December 2026 from three open-source projects that automate Apple Music, and not yet checked in the app itself: [windows-apple-music-remote](https://github.com/ahmetberber/windows-apple-music-remote) (MIT), [BrimDeck](https://github.com/MoFeng2223/BrimDeck) (Apache-2.0) and [oyenza-studio](https://github.com/lucacadalora/oyenza-studio) (MIT). None of their code is used in Sable.

| Field | ID | Used for |
| --- | --- | --- |
| `bar` | `TransportBar` | Finding playback controls for the current song |
| `play` | `TransportControl_PlayPauseStop` | Starting playback right after launch, before a media session exists |
| `place` | `LCDScrubber`, `Scrubber` (mini player) | Seeking, in seconds |
| `shuffle`, `repeat` | `ShuffleButton`, `RepeatButton` | Reading and changing shuffle and repeat state |
| `marks` | `F5E7`, `E8EE`, `E8ED` | Repeat button glyphs (off, all, one) from the Windows icon font — **unverified**; falls back to the button’s label in ten languages |
| `menu` | `ActionButton` | Current song menu, including Favorite |
| `search`, `go` | `TextBox`, `QueryButton` | Searching |
| `playlist` | contains `IKIND:ePlaylist` | Sidebar playlists |
| `queue` | starts with `PlayQueueListView` | Up Next queue (ignored as search results) |
| `page` | `PlayButtonElement`, `PlayButton` | Playing a whole album, artist or playlist page |
| `away` | `Light Dismiss` | Closing an open menu |
| `remove` | empty | Removing a song from a playlist (ID unknown; Undo after adding stays disabled until known) |

Menu entries aren’t matched by fixed labels. “Play” is the first item containing the song title that isn’t “next”, and “Add to Playlist” is the item that opens your list of playlists.

## Adding a new player

1. Add a row with the player’s display name, spoken aliases, and how Windows identifies it (package prefix or executable names).
2. Add a `link` or `site` template with `{}` for the query only if the maker documents one.
3. Leave `parts` empty unless you have inspected the app’s automation IDs directly (for example with Accessibility Insights for Windows). Set `menus` only when a row’s last button opens a menu for that single song.
4. `every_row_can_be_used` validates the row. If you add control IDs, mirror them in the test stand-in (`hands/player/player.cs`) and run `cargo test -p platform-win hands::player`.
