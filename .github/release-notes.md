## Install on Windows

1. Download **`Stellar-Setup-{{VERSION}}.exe`** below and run it. It installs just for you, with no admin rights needed, and you don't need Rust or anything else.
2. Open **Stellar** from the Start menu. It opens in its own window, with a starter look already switched on: Glacier, Nebula, Snowfall, the Command Palette (<kbd>Ctrl</kbd>+<kbd>K</kbd>) and the Session Clock.
3. If Steam is closed, or open without debugging, click **Start Steam** (or **Restart Steam with debugging**) in the window. Save and quit any game first.

Close the Stellar window to stop it. Everything it added to Steam disappears, and Steam's files were never changed.

> **"Windows protected your PC"?** The installer isn't code-signed yet, so SmartScreen warns about it. Choose **More info → Run anyway**. You can check the download against `SHA256SUMS.txt`.

Prefer no installer? `Stellar-{{VERSION}}-windows-x64.zip` holds the same two programs (`stellar-app.exe` for the window, `stellar.exe` for terminals) and the examples.

## What's in {{VERSION}}

- **A custom title bar:** the Stellar window has no system frame. Its title bar and its minimize, maximize and close buttons match the panel.
- **Make your own:** a [step-by-step guide](https://github.com/ajay124679/Stellar/blob/HEAD/docs/MAKE-AND-SHARE.md) to making themes and plugins and sharing them on GitHub, plus a [community list](https://github.com/ajay124679/Stellar/blob/HEAD/COMMUNITY.md).
- **Easier installs:** themes downloaded from GitHub with **Download ZIP → Extract All** now load as-is.
- Everything from before: its own window, one-click Steam start and restart, 6 themes, 5 plugins, live editing, and sandboxed plugins.

See [CHANGELOG.md](https://github.com/ajay124679/Stellar/blob/HEAD/CHANGELOG.md) for the details.

Stellar hasn't been tested on a real Steam client yet. If you try it, a [Steam compatibility report](https://github.com/ajay124679/Stellar/issues/new?template=steam_report.yml) helps a lot.
