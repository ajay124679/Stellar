## Install on Windows

1. Download **`Stellar-Setup-{{VERSION}}.exe`** below and run it. It installs just for you, with no admin rights needed, and you don't need Rust or anything else. Leave **Start Stellar when you sign in** and **Steam starts ready for Stellar** ticked to have your themes on every time Steam opens.
2. Open **Stellar** from the Start menu. A starter look is already on: SpaceTheme, the Command Palette (<kbd>Ctrl</kbd>+<kbd>K</kbd>) and the Session Clock.
3. If Steam is open, restart it once (the window offers it) so it picks Stellar up. Save and quit any game first.

Closing the window keeps Stellar running in the background, so your themes stay on. **Quit Stellar** in **System → Background** stops it, and Steam is exactly as it was.

> **"Windows protected your PC"?** The installer isn't code-signed yet, so SmartScreen warns about it. Choose **More info → Run anyway**. You can check the download against `SHA256SUMS.txt`.

Prefer no installer? `Stellar-{{VERSION}}-windows-x64.zip` holds the same two programs (`stellar-app.exe` for the window, `stellar.exe` for terminals) and the examples.

## What's in {{VERSION}}

- **Plugins work in real Steam.** Steam's main window never changes its address, so plugins couldn't tell when you opened a game's page. Stellar now recognises it from the game's banner, so Install Size, Field Notes and others wake up on game pages.
- **Dropdowns aren't cut off any more.** When a theme makes Steam's menus bigger, Stellar grows the menu window to fit.
- **Install Size, redone**: a pill on the game's banner; hover for the breakdown, click to keep it open. No more opening the install folder.
- **Faster**: switching themes and plugins on and off is about 15 times quicker with big themes like Aika installed, and the engine is built with full optimisation.
- From 1.0.4: Millennium themes like Aika change the library, top bar, menus and dialogs on current Steam builds (readable class names, read from Steam's own files).
- From 1.0.3: Millennium theme files are served the way Millennium does, with a check in each window and an inline fallback.
- From 1.0.2: Millennium themes load each file once and cache it, instead of copying megabytes into every window.
- Everything from 1.0: Open themes folder in the Library, Stellar running in the background and starting when you sign in, *Steam starts ready*, Millennium themes with their scripts, and 13 themes and 7 plugins.

See [CHANGELOG.md](https://github.com/ajay124679/Stellar/blob/HEAD/CHANGELOG.md) for the details.

Stellar hasn't been tested on a real Steam client yet. If you try it, a [Steam compatibility report](https://github.com/ajay124679/Stellar/issues/new?template=steam_report.yml) helps a lot.
