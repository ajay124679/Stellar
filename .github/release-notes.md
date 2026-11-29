## Install on Windows

1. Download **`Stellar-Setup-{{VERSION}}.exe`** below and run it. It installs just for you, with no admin rights needed, and you don't need Rust or anything else.
2. Open **Stellar** from the Start menu. It opens in its own window, with a starter look already switched on: Glacier, Nebula, Snowfall, the Command Palette (<kbd>Ctrl</kbd>+<kbd>K</kbd>) and the Session Clock.
3. If Steam is closed, or open without debugging, click **Start Steam** (or **Restart Steam with debugging**) in the window. Save and quit any game first.

Close the Stellar window to stop it. Everything it added to Steam disappears, and Steam's files were never changed.

> **"Windows protected your PC"?** The installer isn't code-signed yet, so SmartScreen warns about it. Choose **More info → Run anyway**. You can check the download against `SHA256SUMS.txt`.

Prefer no installer? `Stellar-{{VERSION}}-windows-x64.zip` holds the same two programs (`stellar-app.exe` for the window, `stellar.exe` for terminals) and the examples.

## What's in {{VERSION}}

- **Update notices:** from now on, Stellar tells you when a new version is out and can install it for you (it checks the installer's checksum first). You can turn the check off in System → Updates.
- **Seven new looks:** Deep Space (inspired by SpaceTheme), Afterglow (inspired by Aika), Classic XP (Steam as it looked on Windows XP in 2004, light or dark), Aurora, OLED, Synthwave and Sakura. Each is adjustable from Theme Tuner (<kbd>Alt</kbd>+<kbd>T</kbd>).
- **Install Size:** a new plugin that shows, on a game's page, how much space it really takes, with Workshop content and shader cache included. Click it to open the install folder. Inspired by Size on Disk.
- **FACEIT Stats:** a player's FACEIT CS2 level, Elo, win rate, K/D and recent results on their Steam Community profile, with your own free FACEIT API key.
- **A read-only `library` permission** for plugins: installed games' sizes, straight from Steam's files on your disk. No servers, no full paths.
- Everything from before: its own window with a custom title bar, one-click Steam start and restart, live editing, sandboxed plugins, and the [make-your-own guide](https://github.com/ajay124679/Stellar/blob/HEAD/docs/MAKE-AND-SHARE.md). That's 13 themes and 7 plugins in all.

See [CHANGELOG.md](https://github.com/ajay124679/Stellar/blob/HEAD/CHANGELOG.md) for the details.

Stellar hasn't been tested on a real Steam client yet. If you try it, a [Steam compatibility report](https://github.com/ajay124679/Stellar/issues/new?template=steam_report.yml) helps a lot.
