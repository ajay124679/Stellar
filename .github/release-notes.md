## Install on Windows

1. Download **`Stellar-Setup-{{VERSION}}.exe`** below and run it. It installs just for you, with no admin rights needed, and you don't need Rust or anything else.
2. Open **Stellar** from the Start menu. If Steam is already open, Stellar offers to restart it with debugging on, which it needs to connect. Save and quit any game first.
3. Your control panel opens in the browser. A starter look is already switched on: Glacier, Nebula, Snowfall, the Command Palette (<kbd>Ctrl</kbd>+<kbd>K</kbd>) and the Session Clock.

Close the Stellar window to stop it. Everything it added to Steam disappears, and Steam's files were never changed.

> **"Windows protected your PC"?** The installer isn't code-signed yet, so SmartScreen warns about it. Choose **More info → Run anyway**. You can check the download against `SHA256SUMS.txt`.

Prefer no installer? `Stellar-{{VERSION}}-windows-x64.zip` holds the same `stellar.exe` and the examples.

## What's in {{VERSION}}

- Six themes: Glacier, Nebula, Noir, Snowfall, Instant and System Type.
- Five plugins: Command Palette, Field Notes, Break Reminder, Theme Tuner and Session Clock.
- A control panel at `127.0.0.1` with the ASCII galaxy.
- The `stellar` command for terminals: `stellar list`, `enable`, `doctor` and more.
- Plugins are sandboxed, and anything sensitive stays blocked until you allow it.

Stellar hasn't been tested on a real Steam client yet. If you try it, a [Steam compatibility report](https://github.com/ajay124679/Stellar/issues/new?template=steam_report.yml) helps a lot.
