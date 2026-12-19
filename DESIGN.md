# Sable Design Language

Sable uses a tactile obsidian-press system across five native Windows 11 surfaces: the Top Notch, multi-monitor Dock, Command Bar, Capture Overlay, and on-demand Atelier Settings & Annotation Editor.

- **Materials:** Six global or per-surface finishes — `Pitch Obsidian` (Notch default), `Pure Obsidian` (Dock default), `Graphite`, `Liquid Glass`, `Light Liquid Glass`, and `Dark Liquid Glass`. Liquid Glass uses live `Windows.UI.Composition` host-backdrop plates with zero screen-capture loops and clean full teardown when opaque materials are selected. A glass is a thin tint over the blurred desktop. Light and Dark Liquid Glass keep ink at 4.5:1 by toning the desktop in the compositor (`Material::tone`: a cap on the brightest under dark glass, a lift of the darkest under light glass), never by thickening the tint. Liquid Glass is the clear variant: a 35% smoke at its default and no tone. Where Windows will not run the tone effect, the tint returns to the floor that carries the ink alone (`Palette::untoned`).
- **Color & Accent:** Pure neutral obsidian steps paired with a full 360° OKLCH accent wheel enforcing AA 4.5:1 text contrast across dark and pale glass surfaces.
- **Typography & Geometry:** Geist / Segoe UI Variable for UI copy, Cascadia / Geist Mono with tabular numerals for timings, shortcuts, and dimensions, and architectural 5/6/8/12 px corner radii with physical 1 px top specular hairlines.
- **Companion & Motion:** Procedural Direct2D **Sable Marten** companion (*Martes zibellina*) with one-ear attentive listening, diagonal thinking sheen, and a zero-blank-frame 3D turn morph into the Celestial Meridian Globe during web search. Every spring and ease respects Sable's independent Reduced Motion toggle and settles to zero timers at rest.

## Interface styles

**Sable** remains the default. **Focus** is available in Appearance under Interface style. It uses quieter navigation, sentence-case search headings, neutral selection fills and a single edge on desktop materials. App artwork, Sable’s marten, keyboard hints and motion keep their existing roles.

Focus takes cues from [Linear’s navigation redesign](https://linear.app/now/behind-the-latest-design-refresh) and its [approach to themes](https://linear.app/now/how-we-redesigned-the-linear-ui). Surface tone, border strength and accent are independent. Neutral keeps the dark surfaces gray, Slate cools them and Sand warms them. Soft, Balanced and Crisp adjust edge contrast. Increased contrast takes priority.

Settings remembers its Focus icon choice separately. Turn off **Use Focus on the desktop** to keep the Dock, Notch, Search and menus in their original style. Switching styles preserves each surface’s material, glass adjustments and accent. The native renderer and the Settings previews share the material values from `Preferences::material_spec`.

**Eclipse** is a separate theme preset. It pairs Dark Liquid Glass with a periwinkle accent. Its horizon artwork appears only in the Settings previews.

## Desktop shortcuts

The Hub opens first on a fresh profile. Four shortcuts fill the space when nothing is playing. Right-click any shortcut to replace it. Choosing a tool that’s already there swaps the two positions. A media session brings playback forward unless the user prefers shortcuts. The grid on the player and the Player tile lead back to each other. Keep media titles and timelines out of the idle Hub.

Clock and weather share one layout choice. Integrated places them on the Dock, Separate gives each its own background and Compact keeps them on one line. Compact preserves the date and conditions preference for the next layout. Use the same choices in Dock settings and on the clock and weather menu.

Search keeps the current query when switching categories. The order is Apps, Files, Actions, Settings and Shelf, mapped to Ctrl + 1 through Ctrl + 5. Ctrl + 0 removes the filter. A filtered view shows the active category even when the user hides the toolbar. Keep all five choices out of the app picker. Use the same folder, command, slider and stacked-page symbols in Settings and the launcher.
