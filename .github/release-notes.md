## Install on Windows

1. Download **`Stellar-Setup-{{VERSION}}.exe`** below and run it. It installs just for you, with no admin rights needed, and you don't need Rust or anything else. Leave **Start Stellar when you sign in** and **Steam starts ready for Stellar** ticked to have your themes on every time Steam opens.
2. Open **Stellar** from the Start menu. A starter look is already on: SpaceTheme, the Command Palette (<kbd>Ctrl</kbd>+<kbd>K</kbd>) and the Session Clock.
3. If Steam is open, restart it once (the window offers it) so it picks Stellar up. Save and quit any game first.

Closing the window keeps Stellar running in the background, so your themes stay on. **Quit Stellar** in **System → Background** stops it, and Steam is exactly as it was.

> **"Windows protected your PC"?** The installer isn't code-signed yet, so SmartScreen warns about it. Choose **More info → Run anyway**. You can check the download against `SHA256SUMS.txt`.

Prefer no installer? `Stellar-{{VERSION}}-windows-x64.zip` holds the same two programs (`stellar-app.exe` for the window, `stellar.exe` for terminals) and the examples.

## What's in {{VERSION}}

- **Millennium themes like Aika are much lighter.** Stellar used to copy a theme's whole CSS, fonts included, into every Steam window: several megabytes per window, again for every menu and dialog, which slowed Steam down. Now Stellar answers the same address Millennium serves themes from, and windows link the files, so each loads once and is cached. Restart Steam once after updating.
- **Patches apply where Millennium applies them**: by window title, or by what a window contains (dialogs, menus, the friends list), so the right files reach the right windows.
- Everything from 1.0: Open themes folder in the Library, Stellar running in the background and starting when you sign in, *Steam starts ready*, Millennium themes with their scripts, and 13 themes and 7 plugins.

See [CHANGELOG.md](https://github.com/ajay124679/Stellar/blob/HEAD/CHANGELOG.md) for the details.

Stellar hasn't been tested on a real Steam client yet. If you try it, a [Steam compatibility report](https://github.com/ajay124679/Stellar/issues/new?template=steam_report.yml) helps a lot.
