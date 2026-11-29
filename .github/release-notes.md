## Install on Windows

1. Download **`Stellar-Setup-{{VERSION}}.exe`** below and run it. It installs just for you, with no admin rights needed, and you don't need Rust or anything else.
2. Open **Stellar** from the Start menu. It opens in its own window, with a starter look already switched on: SpaceTheme, the Command Palette (<kbd>Ctrl</kbd>+<kbd>K</kbd>) and the Session Clock. Restart Steam once (the window offers it) so SpaceTheme lays Steam out fresh.
3. If Steam is closed, or open without debugging, click **Start Steam** (or **Restart Steam with debugging**) in the window. Save and quit any game first.

Close the Stellar window to stop it. Everything it added to Steam disappears, and Steam's files were never changed.

> **"Windows protected your PC"?** The installer isn't code-signed yet, so SmartScreen warns about it. Choose **More info → Run anyway**. You can check the download against `SHA256SUMS.txt`.

Prefer no installer? `Stellar-{{VERSION}}-windows-x64.zip` holds the same two programs (`stellar-app.exe` for the window, `stellar.exe` for terminals) and the examples.

## What's in {{VERSION}}

- **Updates now update your themes and plugins.** Earlier installers kept the themes from your first install, so 0.5 and 0.6's new themes never showed up. This one replaces them, and keeps any copy you edited in `%APPDATA%\Stellar\backups`.
- **Millennium themes work in Stellar, scripts included.** Download one, such as SpaceTheme or Aika, put its folder in Stellar's `themes` folder (Start menu → Stellar → Themes and plugins folder), and switch it on in **Library**. Its CSS runs straight away. Click **Allow scripts** to turn on its animations and extras too: they run inside Steam's own JavaScript, so they wait for you to approve them.
- **Themes reach every part of Steam**: every window, the login window and the Store and Community pages. Each theme also reshapes Steam's title bar, tabs and Play button, and there's a startup screen while Steam loads.
- Everything from before: update notices, 14 themes and 7 plugins, FACEIT Stats, Install Size, its own window, one-click Steam start and restart, live editing and sandboxed plugins.

See [CHANGELOG.md](https://github.com/ajay124679/Stellar/blob/HEAD/CHANGELOG.md) for the details.

Stellar hasn't been tested on a real Steam client yet. If you try it, a [Steam compatibility report](https://github.com/ajay124679/Stellar/issues/new?template=steam_report.yml) helps a lot.
