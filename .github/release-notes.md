## Install on Windows

1. Download **`Stellar-Setup-{{VERSION}}.exe`** below and run it. It installs just for you, with no admin rights needed, and you don't need Rust or anything else.
2. Open **Stellar** from the Start menu. It opens in its own window, with a starter look already switched on: Glacier, Nebula, Snowfall, the Command Palette (<kbd>Ctrl</kbd>+<kbd>K</kbd>) and the Session Clock.
3. If Steam is closed, or open without debugging, click **Start Steam** (or **Restart Steam with debugging**) in the window. Save and quit any game first.

Close the Stellar window to stop it. Everything it added to Steam disappears, and Steam's files were never changed.

> **"Windows protected your PC"?** The installer isn't code-signed yet, so SmartScreen warns about it. Choose **More info → Run anyway**. You can check the download against `SHA256SUMS.txt`.

Prefer no installer? `Stellar-{{VERSION}}-windows-x64.zip` holds the same two programs (`stellar-app.exe` for the window, `stellar.exe` for terminals) and the examples.

## What's in {{VERSION}}

- **Stellar has its own window:** the same control panel, now a desktop app rather than a browser tab.
- **One-click Steam:** start Steam, or restart it with debugging, right from the window.
- **6 themes:** Glacier, Nebula, Noir, Snowfall, Instant and System Type. Mix and match them.
- **5 plugins:** Command Palette (<kbd>Ctrl</kbd>+<kbd>K</kbd>), Field Notes (<kbd>Alt</kbd>+<kbd>N</kbd>), Theme Tuner (<kbd>Alt</kbd>+<kbd>T</kbd>), Break Reminder and Session Clock.
- **Live editing:** save a theme file and Steam updates instantly, no restart.
- **Sandboxed plugins:** each runs in its own isolated world, and anything sensitive stays blocked until you allow it.
- **The `stellar` command** for terminals: `list`, `enable`, `doctor`, `new theme` and more.

Stellar hasn't been tested on a real Steam client yet. If you try it, a [Steam compatibility report](https://github.com/ajay124679/Stellar/issues/new?template=steam_report.yml) helps a lot.
