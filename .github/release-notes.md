## Install on Windows

1. Download **`Stellar-Setup-{{VERSION}}.exe`** below and run it. It installs just for you, with no admin rights needed, and you don't need Rust or anything else. Leave **Start Stellar when you sign in** and **Steam starts ready for Stellar** ticked to have your themes on every time Steam opens.
2. Open **Stellar** from the Start menu. A starter look is already on: SpaceTheme, the Command Palette (<kbd>Ctrl</kbd>+<kbd>K</kbd>) and the Session Clock.
3. If Steam is open, restart it once (the window offers it) so it picks Stellar up. Save and quit any game first.

Closing the window keeps Stellar running in the background, so your themes stay on. **Quit Stellar** in **System → Background** stops it, and Steam is exactly as it was.

> **"Windows protected your PC"?** The installer isn't code-signed yet, so SmartScreen warns about it. Choose **More info → Run anyway**. You can check the download against `SHA256SUMS.txt`.

Prefer no installer? `Stellar-{{VERSION}}-windows-x64.zip` holds the same two programs (`stellar-app.exe` for the window, `stellar.exe` for terminals) and the examples.

## What's in {{VERSION}}

- **Open themes folder** in the Library. It opens Stellar's themes folder in Explorer: drag a theme folder in, a Stellar or a Millennium one, and it shows up in the Library straight away, ready to switch on. **Open plugins folder** does the same for plugins.
- Everything from 1.0: Stellar runs in the background and can start when you sign in, *Steam starts ready* means Steam never needs restarting for Stellar, Millennium themes work (scripts included), and there are 13 themes and 7 plugins with live editing and sandboxed plugins.

See [CHANGELOG.md](https://github.com/ajay124679/Stellar/blob/HEAD/CHANGELOG.md) for the details.

Stellar hasn't been tested on a real Steam client yet. If you try it, a [Steam compatibility report](https://github.com/ajay124679/Stellar/issues/new?template=steam_report.yml) helps a lot.
