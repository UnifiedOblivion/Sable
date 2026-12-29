# Sable Design Language

Sable uses a tactile obsidian-press system across six native Windows 11 surfaces: the Notch, edge-mounted Side Notch, multi-monitor Dock, Command Bar, Capture Overlay, and on-demand Atelier Settings & Annotation Editor.

- **Materials:** Six global or per-surface finishes — `Pitch Obsidian` (Notch default), `Pure Obsidian` (Dock default), `Graphite`, `Liquid Glass`, `Light Liquid Glass`, and `Dark Liquid Glass`. Liquid Glass uses live `Windows.UI.Composition` host-backdrop plates with zero screen-capture loops and clean full teardown when opaque materials are selected. A glass is a thin tint over the blurred desktop. All three keep ink at 4.5:1 by what the compositor does to the desktop, never by thickening the tint. Liquid Glass and Dark Liquid Glass dim it (`Material::dim`): Windows weighs the light of every place under the sheet, every frame, and takes away only what is too bright, so clear glass stays clear over a dark photo and gives way over a white page beside it. Dark Liquid Glass goes further than its ink needs and is smoke over white. Light Liquid Glass lifts what is dark (`Material::tone`). Where Windows will not run the effects, the tint returns to the floor that carries the ink alone (`Palette::untoned`). The Settings previews run the same steps as an SVG filter (`Sheet.svelte`).
- **Light:** One lamp, upper left. A glass rim catches it there, returns a fainter glint at the point opposite, and splits its brightest part into cyan and violet-rose by `glass_dispersion`. A wall runs round the sheet inside the rim, richer and brighter than the face, and rises toward the rim in rings too fine to see. Windows will not move or bend a backdrop (`0x80070057`), so the wall shows the desktop's own colours in place. Over a glass Dock the light follows the pointer. A shadow is a tight contact and a soft ambient fall, blurred once and kept.
- **Dither:** One halftone light runs the whole foot of the Dock on a grid that never moves. It is faint everywhere, higher under running apps, and highest and in the accent under the pointer. Marks and separators are flat and sit on whole pixels.
- **Color & Accent:** Pure neutral obsidian steps paired with a full 360° OKLCH accent wheel enforcing AA 4.5:1 text contrast across dark and pale glass surfaces.
- **Typography & Geometry:** Geist / Segoe UI Variable for UI copy, Cascadia / Geist Mono with tabular numerals for timings, shortcuts, and dimensions, and architectural 5/6/8/12 px corner radii with physical 1 px top specular hairlines.
- **Companion & Motion:** Procedural Direct2D **Sable Marten** companion (*Martes zibellina*) with one-ear attentive listening, diagonal thinking sheen, and a zero-blank-frame 3D turn morph into the Celestial Meridian Globe during web search. Three motion levels — **Full**, **Balanced** (15 Hz status lights, no Notch bounce, still hover peek, single launch hop), and **Reduced** (all lights still, immediate seating) — respect Windows Reduced Motion and settle to zero timers at rest.

## Interface styles

Three styles share one layout and one set of controls. Each has its own source and its own way of drawing a choice.

| Style | Takes after | A choice is drawn as | Pictures are drawn as |
| --- | --- | --- | --- |
| **Dither** (default) | Linear and Raycast | a flat key with a printed edge | halftone prints |
| **Sable** | Apple's Liquid Glass | a raised glass thumb | smooth light and glass |
| **Focus** | Linear's quiet lists | a line or a plain fill | contour lines |

A new profile starts in Dither. A profile from before the styles keeps Sable.

**Dither** prints with one of six patterns: `Dots`, `Bayer` (squares), `Cells` (LED cells), `Glyphs` (small characters), `Lines` or `Weave`. The pattern and its strength are shared by Settings and the desktop. Large figures on the clock, the weather card and timers can be set in lit points (`Numerals`), but only where a point is at least one whole pixel; a 100% display keeps the interface face.

**Focus** uses quieter navigation, sentence-case search headings, neutral selection fills and a single edge on desktop materials. App artwork, Sable’s marten, keyboard hints and motion keep their existing roles.

Focus takes cues from [Linear’s navigation redesign](https://linear.app/now/behind-the-latest-design-refresh) and its [approach to themes](https://linear.app/now/how-we-redesigned-the-linear-ui). Surface tone, border strength and accent are independent. Neutral keeps the dark surfaces gray, Slate cools them and Sand warms them. Soft, Balanced and Crisp adjust edge contrast. Increased contrast takes priority.

Settings remembers its Focus icon choice separately. Turn off **Use Focus on the desktop** to keep the Dock, Notch, Search and menus in their original style. Switching styles preserves each surface’s material, glass adjustments and accent. The native renderer and the Settings previews share the material values from `Preferences::material_spec`.

A **color theme** sets a material and an accent and leaves the style alone. **Eclipse** is one: Dark Liquid Glass with a periwinkle accent. A **look** sets the style, glass, print, corners and color together. People can save up to 24 looks of their own and share one as a line of text. Theme artwork appears only in Settings.

## Settings window

- **Structure:** Nineteen pages in four groups. A long page is split into chapters across the top, so no page is one long scroll. The page's name opens a list of its chapters and headings. Page numbers are part of the bridge with the shell and never change. A new page takes the next number.
- **Opening:** The page that was asked for comes with the first state, so it is the first one built. Nothing travels to it, and there is no way back from it. A page asked for while the window is still starting takes its place.
- **Search:** Results name the page they are on. A setting with a switch, a slider or a short choice can be changed in the result itself (`ui/src/quick.ts`).
- **Stage:** The desktop preview is drawn with the shell's own springs, sizes and materials. It answers the setting being changed. It plays for 12 seconds after the last change, then holds its frame until the pointer returns (`ui/src/rest.ts`). Nothing in the window runs at rest. Where the window is at least 1500 px wide the stage stands beside the settings, as tall as the page, and draws every surface at its real size.
- **Looks:** Resting on a look, or reaching it by keyboard, splits the stage: today's desktop on the left, the look on the right. Nothing is saved until the look is pressed.
- **Pictures:** What the page shows of widgets, of both Notches, of Search and of the Dock is drawn by the desktop's own code, on a thread of the Settings window that ends after 15 seconds without work (`crates/host/src/widgets/pictures.rs`). `ui/src/drawn.svelte.ts` asks for a picture and keeps it. Never draw a copy in the page. Time, battery, weather, what plays and the user's own favorites are real, as are the items of the Dock and the quick controls in Search; notes, sessions, load, drives, the windows of an app, and what Search is asked and finds are samples (the four `sample.rs` and `dock_sample.rs`).
- **Both Notches:** The shell draws what stands on them. The page draws the two bodies, so that they can open and close: the outline, the shoulders and the springs in `NotchPreview.svelte` and `SidePreview.svelte` repeat `body.rs`, `figure.rs` and `side.rs`, and tests compare the numbers. While Sable listens the picture brings 36 frames of its head, which play on the compositor and stop when the stage rests.
- **Search:** `SearchPreview.svelte` does the same for Search: the page draws the panel with the measures and springs of `launcher.rs`, and lays the shell's picture on it. A low stage shows a lower panel, with the end of the list left out and the commands still at its foot. The tile under the pointer is drawn again with the light on it.
- **Dock:** The shell sends the Dock in layers on one sheet (`dock::Part`), and where its row stands for a pointer every 8 px along it. The wave rises in a straight line from the row at rest, so `DockPreview.svelte` can lay the layers out for any pointer without knowing how the row is measured or drawn. At rest it shows the row as one picture. The page draws the panel, and moves with the springs of `Dock::update`. Tools, instruments, badges and the light of a launch bring their frames only while they are seen to move.
- **Window switcher.** Left Alt+Tab is opt-in. A tap inside the delay changes windows without drawing a panel. A held gesture keeps one window order. Only the visible page registers live thumbnails, and either privacy switch suppresses titles and thumbnails. The Settings example uses sample windows, so it can show layouts without reading the desktop. Keep `ui/src/switching.ts` in sync with `crates/host/src/switcher/face.rs`. Both use the popup surface’s material and accent and honor reduced motion.
- **Widgets:** `ui/src/Worn.svelte` shows a widget, on the stage and in the gallery. The map of the desktop places a widget by the rule in `widgets/place.rs`, which `ui/src/place.ts` repeats line for line: change both together.
- **Choices:** Two to five short options sit side by side. Longer lists use a drop-down whose rows carry a glyph and a line that says what the choice does. A choice about looks is a picture of the result (`Pictures`, or `Select` with `art`).
- **Shared controls:** `Row`, `Toggle`, `Choice`, `Range`, `Segmented`, `Select`, `Pictures`, `Notice`, `Empty` and `Progress`. A tooltip comes from `data-tip` or a plain `title`; `Tip.svelte` draws them all. Use these before drawing a new one.
- **Motion:** One event has one place in `ui/src/motion.ts` and three ways of happening: glass stretches in Sable, cells arrive in threshold order in Dither, a line is drawn in Focus. Everything runs once and ends. Balanced drops the overshoot and steps cells at half rate. Reduced plays none of it.
- **Text size:** `settings_text` zooms the whole window from 90% to 140%. Width rules answer the room left at that size, so write `@media (max-width: …)` as usual and Vite turns it into a container rule. Inside the window use `cqw` and `var(--vh)`, never `vw` or `vh`, and divide a measured rectangle by the zoom.
- **Announcements:** Two live regions in `App.svelte` speak for every page through `say()`. Trouble is always spoken; the rest follows `announce`.
- **Drawing without a GPU:** WebView2 runs in software here. Pictures are made once on the CPU and kept. Do not use WebGL, large CSS blurs or animated filters.
- **High contrast:** Under Windows high contrast the system colors draw every choice, slider and focus ring. Only pictures of a look keep their own colors.

The **Captures** gallery reserves each date group's height up front and renders only the rows near the viewport. The gallery requests up to 5,000 entries at a time and loads thumbnails on demand.

The preview dialog keeps focus inside and shows a thumbnail until the 1,440 px preview decodes. `Esc` returns focus to the last viewed card. Zooming a screenshot (`+`, `-`, `1`, `0`, wheel, pinch or double-click) requests the full-size PNG on demand through the shell's private local stream and releases the file handle when leaving the capture, closing the preview, or opening, revealing or editing the file.

Recordings show a still frame until Play (`Space` or click) opens the private stream. Playback controls sit below the frame. `J` and `L` step 5 seconds, `M` mutes, and arrows step 1 second on the seek slider. Pausing cancels `requestVideoFrameCallback`. Playback unloads when another capture opens or the preview closes.

Background refreshes preserve scroll position, keyboard focus and playback. A banner announces newer captures out of sight. Cards use a roving `tabindex` with arrow keys, `Home` and `End` across rows. `Ctrl+F` focuses gallery search first and Settings search on a second press. When zoomed, arrows pan and `PageUp` and `PageDown` step between captures. `say()` announces filter results, arrivals, navigation, zoom changes and errors. Forced-colors mode draws borders and active indicators in system colors.

## Saved settings

An older build must be able to read a newer file. 0.6.0 and earlier reset the whole file at a choice they do not know, so a new value for an old setting gets its own key, and the old key holds the nearest value those builds have (`visualizer` and `voice_visual`). From this version on, a setting that cannot be read returns to its default alone.

## Desktop shortcuts

The Hub opens first on a fresh profile and holds one to eight favourites across Sable tools, pinned Dock items, quick controls, and one-click countdown timers (up to five in one row, six to eight in two rows). Right-click any tile to swap or remove it. While media plays, a compact player sits above one row of favourites unless **Player with favourites** is turned off, in which case playback and shortcuts alternate. Keep media titles and timelines out of the idle Hub.

The resting Notch exposes four independent parts — **Day and date**, **Clock**, **Weather icon**, and **Temperature** — in any left-to-right order under **Notch → Resting line**. Adjacent weather icon and temperature render as one unit; separated parts get a subtle hairline divider.

An app on the Dock has one mark under its icon, and its form tells its state without its colour:

| State | Mark |
| --- | --- |
| Running | a short, quiet bar |
| Several windows | a second piece beside it |
| In use | a long, bright bar |
| Needs you (its taskbar button would flash) | an amber exclamation mark on its side, after one short hop |
| Starting | a bar that breathes in the accent until the window is there, for eight seconds at most |

Marks stand close under their icons. Dither prints below them and never through them. An agent's badge sits over the upper right corner and out past it, on whole pixels, and keeps its size while the icon grows. A bright ring in the color of its state surrounds an agent that works, waits or failed; one that is done stays quiet. The app's name is one bubble of the Dock's own glass that travels from icon to icon. While something is dragged, the same bubble says what letting go will do.

The Dock shows six instruments, in any order: clock, weather, focus timer, now playing, system and battery (`dock_widgets`). Each wears the face its widget wears on the desktop (`widget_faces`), at the size of the Dock. One with nothing to say folds to its mark. They are read only while a Dock can be seen: the timer once a minute and by the second in its last minute, the system every two seconds, the battery once a minute and when Windows reports a change.

A window preview grows out of its app's icon and points back to it. It travels to the next icon without closing. Windows keep their own shape in it, the one in use has a bar under it, and a minimized one shows its icon and says so.

The instruments share one layout choice (**Integrated**, **Separate**, **Compact**, or **Dial**). Clock and weather use a divider-free hover pane with nine optical weather marks (including Partly Cloudy Night), metric glyphs, and local observation time. Right-clicking Dock weather offers **Hide Weather**; right-clicking empty Dock space or the clock restores it with **Show Weather** without affecting the Notch.

Search keeps the current query when switching categories. The order is Apps, Files, Actions, Settings and Shelf, mapped to Ctrl + 1 through Ctrl + 5. Ctrl + 0 removes the filter. A filtered view shows the active category even when the user hides the toolbar. Keep all five choices out of the app picker. Use the same folder, command, slider and stacked-page symbols in Settings and the launcher.
