# SpaceTheme for Stellar


[SpaceTheme for Steam](https://github.com/SpaceTheme/Steam) by SpaceEnergy, ported to
Stellar. SpaceTheme is MIT-licensed (see `LICENSE`); its Fluent icons are MIT, by
Microsoft (see `LICENSE-3rdParty.md`). Ported from SpaceTheme `a4a32ec 2026-11-26` by
`tools/ports/spacetheme.py`; the stylesheets are SpaceTheme's own, unchanged.

It's a **full theme**: turning it on turns other full themes off, and Steam looks right
after a restart (the Stellar app offers one). Stellar's other full themes build on this
layout with `extends = "spacetheme"`, so keep it installed.

## Not ported

* **SpaceTheme's JavaScript**: the grouped collections in the sidebar, the sidebar width
  sync, the loading screen and the user-panel settings button. They change Steam's own
  React components, which in Stellar needs a plugin with the sensitive `main-world`
  permission.
* **The options menu**: every option is at SpaceTheme's default. Slider values are CSS
  variables in `options.css`.
* **The Be Vietnam Pro font**, which SpaceTheme loads from Google Fonts. Stellar themes
  don't fetch from the internet, so Steam's own font is used.
* **The in-game overlay**: Stellar never touches it.

Store and Community pages are styled (SpaceTheme's `webkit.css`). The theme is CSS only and
loads nothing from the internet there, so it can't read or reveal anything on those pages.
`startup.css` is Stellar's own: a pure-CSS startup screen for the main window.

## When Steam updates

SpaceTheme targets Steam's internal class names, which change with Steam updates. When
SpaceTheme publishes a fix, refresh the port:

```
python3 tools/ports/spacetheme.py path/to/SpaceTheme-checkout
```
