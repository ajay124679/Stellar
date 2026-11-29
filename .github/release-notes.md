## Install on Windows

1. Download **`Stellar-Setup-{{VERSION}}.exe`** below and run it. It installs just for you, with no admin rights needed, and you don't need Rust or anything else.
2. Open **Stellar** from the Start menu. It opens in its own window, with a starter look already switched on: Glacier, Nebula, Snowfall, the Command Palette (<kbd>Ctrl</kbd>+<kbd>K</kbd>) and the Session Clock.
3. If Steam is closed, or open without debugging, click **Start Steam** (or **Restart Steam with debugging**) in the window. Save and quit any game first.

Close the Stellar window to stop it. Everything it added to Steam disappears, and Steam's files were never changed.

> **"Windows protected your PC"?** The installer isn't code-signed yet, so SmartScreen warns about it. Choose **More info → Run anyway**. You can check the download against `SHA256SUMS.txt`.

Prefer no installer? `Stellar-{{VERSION}}-windows-x64.zip` holds the same two programs (`stellar-app.exe` for the window, `stellar.exe` for terminals) and the examples.

## What's in {{VERSION}}

- **Full themes that redesign all of Steam**, not just its colours. Switch one on in **Library**; the app turns off any other full theme and offers to restart Steam so the new layout loads cleanly.
  - **SpaceTheme**: SpaceTheme for Steam by SpaceEnergy, ported to Stellar.
  - **Afterglow**: SpaceTheme's layout in a calm, warm dark with a violet Play button. Inspired by Aika.
  - **Classic XP**: glossy late-2000s Windows style, with a glass title bar, pill tabs, round glass back and forward buttons and a green Play button, light or dark.
- **FACEIT Stats should now appear on Community profiles inside Steam.** If a card still doesn't show, the Activity tab says why, and a screenshot of it in an issue helps.
- Everything from before: update notices, 14 themes and 7 plugins, its own window, one-click Steam start and restart, live editing and sandboxed plugins.

See [CHANGELOG.md](https://github.com/ajay124679/Stellar/blob/HEAD/CHANGELOG.md) for the details.

Stellar hasn't been tested on a real Steam client yet. If you try it, a [Steam compatibility report](https://github.com/ajay124679/Stellar/issues/new?template=steam_report.yml) helps a lot.
