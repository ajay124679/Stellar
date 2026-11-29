## Install on Windows

1. Download **`Stellar-Setup-{{VERSION}}.exe`** below and run it. It installs just for you, with no admin rights needed, and you don't need Rust or anything else. Leave **Start Stellar when you sign in** and **Steam starts ready for Stellar** ticked to have your themes on every time Steam opens.
2. Open **Stellar** from the Start menu. A starter look is already on: SpaceTheme, the Command Palette (<kbd>Ctrl</kbd>+<kbd>K</kbd>) and the Session Clock.
3. If Steam is open, restart it once (the window offers it) so it picks Stellar up. Save and quit any game first.

Closing the window keeps Stellar running in the background, so your themes stay on. **Quit Stellar** in **System → Background** stops it, and Steam is exactly as it was.

> **"Windows protected your PC"?** The installer isn't code-signed yet, so SmartScreen warns about it. Choose **More info → Run anyway**. You can check the download against `SHA256SUMS.txt`.

Prefer no installer? `Stellar-{{VERSION}}-windows-x64.zip` holds the same two programs (`stellar-app.exe` for the window, `stellar.exe` for terminals) and the examples.

## What's in {{VERSION}}

Stellar is a fast, lightweight Steam theme changer written in Rust, and it runs Millennium themes. New since 0.6.0:

- **Always on.** Closing the window keeps Stellar running in the background, so your themes stay on. It can also start when you sign in to Windows, with no window, so Steam is themed the moment it opens. **Quit Stellar** (System → Background) or `stellar stop` turns it off.
- **Steam no longer needs restarting for Stellar.** With *Steam starts ready* on, Stellar adds one empty file (`.cef-enable-remote-debugging`) to Steam's folder, and Steam turns on debugging by itself however it's opened. None of Steam's own files change, and turning the option off or uninstalling deletes the file.
- **Millennium themes, scripts included.** Put a Millennium theme folder in Stellar's `themes` folder (Start menu → Stellar → Themes and plugins folder) and switch it on in **Library**. Its CSS applies straight away; its scripts wait for you to click **Allow scripts**.
- **Full themes everywhere.** Every theme now reaches all of Steam: every window, the sign-in window, the Store and Community pages, the title bar, tabs and Play button, plus a startup screen while Steam loads.
- **Updates update your themes too.** Earlier installers kept the themes from your first install. Now they're replaced, and any copy you edited is kept in `%APPDATA%\Stellar\backups`.
- **Classic XP is gone.** Use a Millennium theme for that look. Updating moves an installed copy to `%APPDATA%\Stellar\backups`.
- Still here: 13 themes and 7 plugins (FACEIT Stats, Install Size, Command Palette and more), update notices, live editing and sandboxed plugins.

See [CHANGELOG.md](https://github.com/ajay124679/Stellar/blob/HEAD/CHANGELOG.md) for the details.

Stellar hasn't been tested on a real Steam client yet. If you try it, a [Steam compatibility report](https://github.com/ajay124679/Stellar/issues/new?template=steam_report.yml) helps a lot.
