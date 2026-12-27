## Install on Windows

1. Download **`Stellar-Setup-{{VERSION}}.exe`** below and run it. It installs just for you, with no admin rights needed, and you don't need Rust or anything else. Leave **Start Stellar when you sign in** and **Steam starts ready for Stellar** ticked to have your themes on every time Steam opens.
2. Open **Stellar** from the Start menu. A starter look is already on: Aika (downloaded from its author's GitHub; SpaceTheme if you're offline), the Command Palette (<kbd>Ctrl</kbd>+<kbd>K</kbd>) and the Session Clock.
3. If Steam is open, restart it once (the window offers it) so it picks Stellar up. Save and quit any game first.

Closing the window keeps Stellar running in the background, so your themes stay on. **Quit Stellar** in **System → Background** stops it, and Steam is exactly as it was.

> **"Windows protected your PC"?** The installer isn't code-signed yet, so SmartScreen warns about it. Choose **More info → Run anyway**. You can check the download against `SHA256SUMS.txt`.

Prefer no installer? `Stellar-{{VERSION}}-windows-x64.zip` holds the same two programs (`stellar-app.exe` for the window, `stellar.exe` for terminals), SpaceTheme and the example plugins; `stellar get aika` fetches Aika.

## What's in {{VERSION}}

- **Refund Countdown**: how long you can still refund a game, by Steam's 14-day, 2-hour rule: the days and the play time left, on its library page, and a list of everything still refundable on your library. It only counts; Steam decides each refund. Turn it on in the Library.
- From 1.6.0: **Price History**: on a game's Store page, the lowest price it has ever had and which shop is cheapest now, so you know whether to buy or wait. US prices from CheapShark. Allow its `web` permission in the Library first.
- **Achievement Progress**: how close you are to 100%, with the easiest achievements left, and the games you've nearly finished.
- **Steam's buttons always work**: a theme's scripts can no longer hold back page changes. Restart Steam once after updating.
- **Themes load fully** when Steam was already open: before, parts could be missing until Steam restarted.
- From 1.5.0: **Quick CSS**: type CSS in Stellar and Steam changes as you type, on top of any theme. [The guide](https://github.com/ajay124679/Stellar#quick-css) has rules to copy.
- **A Stellar button in Steam's title bar**: switch themes and plugins and change a theme's settings without leaving Steam.
- **A plugin Workshop**: install and update reviewed plugins, and see what each one asks for first. Or add any plugin from GitHub.
- **Faster start**: Stellar notices Steam within about a second, so windows are themed as they open.
- From 1.4.0: **ProtonDB** and **HowLongToBeat** on game pages, **Library Tools** (hide games, colour tags, a random game picker) and **Playtime Stats** (hours per day, week and month). Turn them on in the Library.
- **Themes are Millennium themes now.** Stellar's own looks are gone. **SpaceTheme** comes with Stellar, exactly as its authors publish it, and **Aika** downloads from its author's GitHub in one click (**Library → Get Aika**, or `stellar get aika`; the installer does it for you). Get any other theme from [steambrew.app](https://steambrew.app/themes): [how to install Millennium themes](https://github.com/ajay124679/Stellar/blob/main/docs/MILLENNIUM-THEMES.md).
- Upgrading? The old looks and Theme Tuner are switched off and kept in your `backups` folder, not deleted.
- From 1.0.7: FACEIT Stats works on Community profiles (allow its `web` permission in **Trust**).
- From 1.0.4–1.0.6: Millennium themes like Aika style the library, top bar, menus and dialogs on current Steam builds; plugins recognise game pages; dropdowns grow to fit themed menus; faster rescans.
- Stellar runs in the background and starts when you sign in; *Steam starts ready* means no launch flag; thirteen plugins, all sandboxed.

See [CHANGELOG.md](https://github.com/ajay124679/Stellar/blob/HEAD/CHANGELOG.md) for the details.

Refund Countdown and Quick CSS haven't been confirmed on many PCs yet. If something looks off, a [Steam compatibility report](https://github.com/ajay124679/Stellar/issues/new?template=steam_report.yml) helps a lot.
