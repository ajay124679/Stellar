#!/usr/bin/env python3
"""Port SpaceTheme (https://github.com/SpaceTheme/Steam, MIT) to a Stellar
full theme.

    python3 tools/ports/spacetheme.py <SpaceTheme checkout> [out dir]

Other full themes build on the port with `extends = "spacetheme"` in their
stellar.toml, so they share it instead of copying it.

Re-run it after SpaceTheme updates for a new Steam release. It:

* copies SpaceTheme's stylesheets, icons and licences unchanged;
* maps SpaceTheme's patches (which Steam window gets which CSS) onto
  Stellar targets, with each option at its default;
* writes the slider options' defaults as CSS variables;
* cuts the Fluent icon fonts down to the glyphs the CSS uses (needs
  fonttools: `pip install fonttools brotli`);
* writes stellar.toml and a README with what isn't ported.

Stellar bundles each stylesheet's @imports, icons and fonts when it loads
the theme, so the CSS needs no other changes.
"""

import json
import re
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]


FULL = ("A full theme: one at a time, best after a Steam restart. Uses Steam's internal "
        "class names, so a Steam update can break parts until the port is refreshed.")
META = {
    "id": "spacetheme",
    "name": "SpaceTheme",
    "authors": ["SpaceEnergy (SpaceTheme)", "Stellar contributors (port)"],
    "description": "SpaceTheme for Steam, ported to Stellar: a dark, modular redesign of the whole "
                   "client, with a reshaped sidebar, title bar, library home, game pages, buttons and "
                   "friends list. " + FULL,
}



# Steam's own web pages, as Stellar targets.
WEB = ["url:store.steampowered.com", "url:steamcommunity.com", "url:help.steampowered.com",
       "url:checkout.steampowered.com"]


def main() -> None:
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    src = Path(sys.argv[1]).resolve()
    out = Path(sys.argv[2]).resolve() if len(sys.argv) > 2 else ROOT / "examples/themes/spacetheme"
    skin = json.loads((src / "skin.json").read_text(encoding="utf-8-sig"))
    commit = subprocess.run(
        ["git", "-C", str(src), "log", "-1", "--format=%h %cs"], capture_output=True, text=True
    ).stdout.strip() or "unknown"

    if out.exists():
        shutil.rmtree(out)
    out.mkdir(parents=True)

    # ── Files, unchanged ──
    for pattern in ["src/css/**/*.css", "src/icons/**/*.css", "src/icons/**/*.svg", "options/**/*.css"]:
        for f in src.glob(pattern):
            dest = out / f.relative_to(src)
            dest.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(f, dest)
    shutil.copy2(src / "LICENSE", out / "LICENSE")
    third = src / ".github/LICENSE-3rdParty.md"
    if third.exists():
        shutil.copy2(third, out / "LICENSE-3rdParty.md")

    # A few url()s are written relative to the theme's root rather than to
    # their stylesheet; point them at the right file.
    for css in out.rglob("*.css"):
        text = css.read_text(encoding="utf-8-sig")
        def fix(m):
            target = out / m.group(2)
            if not target.exists():
                return m.group(0)
            rel = Path(*([".."] * len(css.parent.relative_to(out).parts))) / m.group(2)
            return f'url({m.group(1)}{rel.as_posix()}{m.group(1)})'
        fixed = re.sub(r'url\((["\']?)((?:src|options)/[^"\')]+)\1\)', fix, text)
        if fixed != text:
            css.write_text(fixed, encoding="utf-8")

    # ── Icon fonts: only the glyphs the CSS uses, woff2 only ──
    used = set()
    for css in out.rglob("*.css"):
        text = css.read_text(encoding="utf-8")
        for m in re.finditer(r"content\s*:\s*([^;}]*)", text):
            for esc in re.findall(r"\\([0-9a-fA-F]{4,6})", m.group(1)):
                used.add(int(esc, 16))
            used.update(ord(ch) for ch in m.group(1) if 0xE000 <= ord(ch) <= 0xF8FF or ord(ch) >= 0xF0000)
    font_dir = src / "src/icons/fluent/_font"
    out_fonts = out / "src/icons/fluent/_font"
    out_fonts.mkdir(parents=True, exist_ok=True)
    for name in ["FluentSystemIcons-Filled", "FluentSystemIcons-Regular"]:
        subprocess.run(
            [sys.executable, "-m", "fontTools.subset", str(font_dir / f"{name}.ttf"),
             "--unicodes=" + ",".join(f"U+{c:04X}" for c in sorted(used)),
             "--flavor=woff2", f"--output-file={out_fonts / (name + '.woff2')}",
             "--layout-features=*", "--no-hinting"],
            check=True,
        )
    if (font_dir / "LICENSE-3rdParty.md").exists():
        shutil.copy2(font_dir / "LICENSE-3rdParty.md", out_fonts / "LICENSE-3rdParty.md")
    fluent = out / "src/icons/fluent/fluent.css"
    text = fluent.read_text(encoding="utf-8")
    # The commented-out block points at a remote copy; drop it. Keep woff2 only.
    text = re.sub(r"/\*\s*@font-face.*?\*/", "", text, flags=re.S)
    text = re.sub(
        r'src:\s*url\("\./_font/([\w-]+)\.woff2"\) format\("woff2"\),\s*url\([^;]*;',
        r'src: url("./_font/\1.woff2") format("woff2");',
        text,
    )
    fluent.write_text(text, encoding="utf-8")
    # The store and community pages use the icon font too, but not the
    # rules that swap Steam's own icons: give them just the font faces.
    faces = re.findall(r"@font-face\s*\{[^}]*\}", text)
    (out / "src/icons/fluent/fonts.css").write_text("\n".join(faces) + "\n", encoding="utf-8")

    # ── Options at their defaults ──
    variables, chosen = [], {}
    for name, cond in skin.get("Conditions", {}).items():
        if "slider" in cond:
            s = cond["slider"]
            variables.append(f"    {s['cssVariable']}: {cond['default']}{s.get('unit', '')}; /* {name} */")
            continue
        value = cond.get("values", {}).get(cond.get("default"), {})
        target = value.get("TargetCss")
        if not target:
            continue
        css_file = target["src"]
        if not (out / css_file).exists():
            continue
        text = (out / css_file).read_text(encoding="utf-8")
        if re.search(r"https?://", text):
            # e.g. web fonts: Stellar themes don't fetch from the internet.
            continue
        for affects in target.get("affects", [".*"]):
            chosen.setdefault(affects, []).append(css_file)
    (out / "options.css").write_text(
        "/* SpaceTheme's slider options at their defaults (written by tools/ports/spacetheme.py). */\n"
        ":root {\n" + "\n".join(variables) + "\n}\n",
        encoding="utf-8",
    )

    # ── Which window gets what ──
    # SpaceTheme names windows by title regex or by a class in the page;
    # these are the Stellar targets for each.
    window = {
        ".*": ["*"],
        "^Steam$": ["main-window"],
        ".ModalDialogPopup": ["other"],
        ".friendsui-container": ["friends-list", "other"],
        "Supernav$": ["menu"],
        "Menu$": ["menu"],
        "^notificationtoasts_": ["notifications"],
        ".Rp8QOGJ2DypeDniMnRBhr": ["other"],
        '[href="/css/gamerecording.css"]': ["main-window"],
    }
    blocks: dict[tuple, list] = {}
    order = []

    def add(targets, css):
        key = tuple(targets)
        if key not in blocks:
            blocks[key] = []
            order.append(key)
        if css not in blocks[key] and (out / css).exists():
            blocks[key].append(css)

    shutil.copy2(ROOT / "tools/ports/startup.css", out / "startup.css")
    add(["*"], "src/css/root.css")
    add(["*"], "options.css")
    for patch in skin.get("Patches", []):
        targets = window.get(patch["MatchRegexString"])
        css = patch.get("TargetCss")
        if targets and css:
            add(targets, css)
    for affects, files in chosen.items():
        for css in files:
            add(window.get(affects, ["*"]), css)
    # Stellar's own startup screen in the main window.
    add(["main-window"], "startup.css")
    # Steam's store and community pages ("Steam-WebKit" in SpaceTheme).
    webkit = skin.get("Steam-WebKit")
    if webkit:
        for css in ["src/css/root.css", "options.css", "src/icons/fluent/fonts.css", webkit.lstrip("./")]:
            add(WEB, css)

    meta = META
    version = skin.get("version", "1.0.0")
    toml = [
        "manifest = 1",
        f'id = "{meta["id"]}"',
        'kind = "theme"',
        f'name = "{meta["name"]}"',
        'version = "' + (str(version) if re.fullmatch(r"\d+\.\d+\.\d+", str(version)) else "1.0.0") + '"',
        f'authors = {json.dumps(meta["authors"])}',
        f'description = "{meta["description"]}"',
        'license = "MIT"',
        'homepage = "https://github.com/SpaceTheme/Steam"',
        "exclusive = true",
        "",
        "[compat]",
        'stellar = ">=0.4, <1"',
        'steam-profiles = ["steam-react-2023"]',
    ]
    for key in order:
        if not blocks[key]:
            continue
        targets = key
        toml += ["", "[[inject]]", "targets = [" + ", ".join(f'"{t}"' for t in targets) + "]",
                 "css = [" + ", ".join(f'"{c}"' for c in blocks[key]) + "]"]
    (out / "stellar.toml").write_text("\n".join(toml) + "\n", encoding="utf-8")

    (out / "README.md").write_text(f"""# SpaceTheme for Stellar


[SpaceTheme for Steam](https://github.com/SpaceTheme/Steam) by SpaceEnergy, ported to
Stellar. SpaceTheme is MIT-licensed (see `LICENSE`); its Fluent icons are MIT, by
Microsoft (see `LICENSE-3rdParty.md`). Ported from SpaceTheme `{commit}` by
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
""", encoding="utf-8")
    print(f"ported SpaceTheme {commit} to {out}: {len(used)} icon glyphs, "
          f"{sum(len(v) for v in blocks.values())} stylesheets in {len([k for k in order if blocks[k]])} blocks")


if __name__ == "__main__":
    main()
