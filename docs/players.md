# Music players in Ask

Ask plays, searches for and adds music in the player you already use. What Sable knows about each player is a single row in `crates/platform-win/src/players.rs` — there is no player-specific code.

## How Ask controls a player

Sable tries these methods in order:

1. **Windows media session.** Play, pause, next, previous, shuffle, repeat and seeking go through the player’s Windows media session wherever it supports them.
2. **The player’s own link (`link`).** Opens search results directly inside that app without starting playback.
3. **The player’s window (`hands/player.rs`).** Uses known control IDs in `parts` where available, or falls back to standard window controls (a search box, a button that plays the matching title, or a switch named Shuffle).
4. **The player’s website (`site`).** Opens results in your browser when the app isn’t installed or has no other way to search.

After each step, Sable checks the result. If nothing can be started automatically, Ask tells you what it couldn’t find or start and leaves the page open.

When **Work inside apps** is off in **Settings → Ask**, Sable uses only methods 1, 2 and 4, and tells you when an action stops there. Songs, albums and artists open via Apple Music’s own link when Apple’s public search finds them, or on the player’s website otherwise. Playlists and adding require the app window, so Ask skips both.

Sable doesn’t use player web APIs and doesn’t require API keys — Spotify and TIDAL don’t allow assistants to use theirs. The only external request is Apple’s public search, used when Apple Music’s own search finds no clear match for a song. You can turn this off under **Song lookup** in **Settings → Ask**; it sends only the song name, artist (if named) and your PC’s country (`acts/players/lookup.rs`). Playlist names are never sent there. **Recent actions** in **Settings → Ask** notes whenever a music search was sent to Apple.

## When Ask asks first

- **Names, to play or show.** A name is treated as certain only when it has the same words or sound in the same order, with nothing left over except additions like “feat. …” or “Remastered 2011”. If only one result matches closely and the extra text is in parentheses, such as “Golden Hour (Radio Edit)”, Ask plays it. For a live version, a different number or a longer title, Ask shows up to three choices. A playlist is also certain when it’s the only one with every word you said and its name begins with them: “gym” is “Gym 2025”, but “cleaning” isn’t “Sunday Cleaning”.
- **Names, to add.** Both the song and the playlist need the same words. If they only sound alike, Ask shows the choices. Minor spelling differences are ignored: a leading “the”, “-in’” for “-ing”, “-our” for “-or”, “OK” for “okay”, or digits instead of number words.
- **Adding.** Ask reads the whole playlist first, for up to ten seconds. If the song may already be there (including a version with extra text in parentheses or after a dash), or if the playlist couldn’t be read to the end, Ask prompts you before adding. Confirming adds only the song named in the prompt; if the player returns a different recording when searching again, Ask names it and adds nothing.
- **“This song”.** This means the song you hear. If it’s playing in a different app from the one with the playlist, Ask names both and adds nothing; you can still add it by saying the song’s name.

The rules are in `acts/players/pick.rs`, with 143 example requests in `pick/requests.rs` and `pick/requests/second.rs`.

Right before Sable adds or favorites a song, it checks the title and artist again. If another song has started, it closes the menu, changes nothing and tells you what’s playing now.

## What works where

| Player | Play, pause, next | Shuffle, repeat, seek | Search | Play a song by name | Playlists, add |
| --- | --- | --- | --- | --- | --- |
| Apple Music | Media session | Player bar | App window | App window | App window |
| Spotify | Media session | Media session | `spotify:search:` | Only when a matching Play button is visible | Opens a visible playlist; can’t add |
| YouTube Music | Browser or web app session | As the browser allows | Website | As above | As above |
| TIDAL, Deezer, Amazon Music | Media session (where supported) | As supported | App window, else website | As above | As above |
| Media Player, foobar2000, MusicBee, Winamp, iTunes | Media session | As supported | App window | As above | As above |
| VLC | Media keys (no session) | No | App window | As above | As above |

In Apple Music for Windows (1.1795.15106.0, tested 25 December 2026), reading playlists, shuffle, repeat, seeking, searching and playing a song by name all worked, including while minimized (playing by name takes 3 to 4 seconds and leaves the window in the background; opening a song’s menu briefly shows a minimized window without taking focus, then minimizes it again). Adding a song to a playlist, marking a favorite, launching from closed, opening albums or artists by link, and playing a playlist or album haven’t been tested yet. Every other player in this table reflects its documentation and Sable’s general window controls and hasn’t been tested directly.

## Apple Music control IDs

These are internal automation IDs from Apple Music’s window. They stay the same across languages, though Apple can change them in any update. Collected on 23 December 2026 from three open-source projects that automate Apple Music — [windows-apple-music-remote](https://github.com/ahmetberber/windows-apple-music-remote) (MIT), [BrimDeck](https://github.com/MoFeng2223/BrimDeck) (Apache-2.0) and [oyenza-studio](https://github.com/lucacadalora/oyenza-studio) (MIT) — and checked on 25 December 2026 in Apple Music 1.1795.15106.0 for reading playlists, shuffle, repeat, seeking, searching and playing a song by name (adding to playlists, favorites, starting from closed, and album, artist or playlist playback haven’t been tried yet). None of their code is used in Sable.

| Field | ID | Used for |
| --- | --- | --- |
| `bar` | `TransportBar` | Finding playback controls for the current song |
| `play` | `TransportControl_PlayPauseStop` | Starting playback right after launch, before a media session exists |
| `place` | `LCDScrubber`, `Scrubber` (mini player) | Seeking, in seconds |
| `shuffle`, `repeat` | `ShuffleButton`, `RepeatButton` | Reading and changing shuffle and repeat state |
| `marks` | `F5E7`, `E8EE`, `E8ED` | Repeat button glyphs (off, all, one) from the Windows icon font; couldn’t be read in Apple Music 1.1795.15106.0, so Sable uses the button’s label in ten languages |
| `menu` | `ActionButton` | Current song menu, including Favorite |
| `favourite` | empty | The Favorite switch in that menu (ID unknown; found by its name until then) |
| `search`, `go` | `TextBox`, `QueryButton` | Searching |
| `playlist` | contains `IKIND:ePlaylist` | Sidebar playlists |
| `queue` | starts with `PlayQueueListView` | Up Next queue (ignored as search results) |
| `song` | `TrackLockupShelfContent` | Identifying a song row in search results that doesn’t show a duration |
| `page` | `PlayButtonElement`, `PlayButton` | Playing a whole album, artist or playlist page |
| `awake` | `true` | Menus only open while the window isn’t minimized (Sable shows a minimized window briefly without taking focus, then minimizes it again) |
| `away` | `Light Dismiss` | Closing an open menu; absent in Apple Music 1.1795.15106.0, where menus open in their own window (`Microsoft.UI.Content.PopupWindowSiteBridge`) and Sable closes them by sending Escape to that window alone |
| `remove` | empty | Removing a song from a playlist (ID unknown; Undo after adding stays disabled until known) |

An ID alone isn’t enough for a Play button: its label must also say “play” or be empty. When no ID is known, Play entries and the Favorite switch are matched by their localized labels in `hands/player/says.rs`. “Add to Playlist” is identified as the submenu that lists your playlists. Sable leaves any other control alone and tells you it couldn’t find it — it never guesses a switch just because it’s the only one present.

## Adding a new player

1. Add a row with the player’s display name, spoken aliases, and how Windows identifies it (package prefix or executable names).
2. Add a `link` or `site` template with `{}` for the query only if the maker documents one.
3. Leave `parts` empty unless you have inspected the app’s automation IDs directly (for example with Accessibility Insights for Windows). Set `menus` only when a row’s last button opens a menu for that single song.
4. `every_row_can_be_used` validates the row. If you add control IDs, mirror them in the test stand-in (`hands/player/player.cs`) and run `cargo test -p platform-win hands::player`.
