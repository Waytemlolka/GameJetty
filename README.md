<!-- web-only -->

![GameJetty — Multiple Steam accounts. One library.](docs/images/banner-en.png)

<p align="center">
  <a href="https://github.com/Waytemlolka/GameJetty/releases"><img src="docs/images/download-en.png" alt="Download for Windows" height="40"></a>
  &nbsp;&nbsp;
  <img src="docs/images/badges-en.png" alt="v1.0.0 · Windows x64 · MIT · Downloads 0" height="30">
</p>

<!-- /web-only -->
**GameJetty** brings every Steam account you use on Windows into one library. Search once to see who owns a game, who can play it through Steam Families and which copy is installed. Pick an account right under the cover.

[Русский](README.ru.md) · [Windows builds](https://github.com/Waytemlolka/GameJetty/releases) · [Privacy](PRIVACY.md) · [Build from source](CONTRIBUTING.md) · [MIT](LICENSE)

![GameJetty in OLED black with 24 demo titles and four profiles](docs/images/library-en.png)

**No extra account, passwords or telemetry.** Sign in through Steam. Your library stays on your PC. Try `GameJetty.exe --demo` to explore the sample library shown here without reading Steam.

## Pick a launch account

Open the account menu next to **Play**. In this demo, North and Echo can both play Northfall. Selecting Echo changes the launch choice for this game. With a real library, hitting Play asks for confirmation if Steam needs to switch accounts.

![Choosing Echo instead of North for Northfall in the demo library](docs/images/accounts.gif)

## Get started

GameJetty v1.0.0 targets 64-bit Windows 10 and 11. Use the desktop Steam client to import licenses, switch accounts and run Steam games.

1. Choose `GameJetty-v1.0.0-Setup.exe` for a per-user installation with a Start menu shortcut, or extract `GameJetty-v1.0.0-portable.zip` into a new folder. Both use the same local data. The builds are unsigned. Compare the SHA-256 hash of your download with `SHA256SUMS.txt`.
2. **Sign in to Steam**. In the first-run tour or **GameJetty → Accounts**, choose **Import games**. Repeat once for each account with that account signed in. Import can include games you haven't installed.
3. Pick a game in **All games**. Use the menu under its cover to select an account, then click **Play**. Confirm if Steam needs to restart on another account. Complete any sign-in or Steam Guard prompt in Steam.
4. Bought a game or changed family membership? Choose **Accounts → Refresh games** on the active account. **F5** rereads the local library and saved reports. It does not request new licenses.

```powershell
Get-FileHash .\GameJetty-v1.0.0-Setup.exe -Algorithm SHA256
```

## Filter a single account

Each Steam AppID has one card. Open an account on the left to see only the games that account could access at the last import. Select **Filters** and combine family access with **Not installed**. Switch accounts in the sidebar and the first account's filters will stay where you left them for the session. Opening a sidebar section leaves your Steam login unchanged.

![The compact list showing a game with three possible launch accounts](docs/images/list-en.png)

In **Settings → Steam**, choose whether to remember your last choice, prefer the active account, prefer an owned copy, or ask when several accounts qualify. A switch may update the current Windows user's Steam `AutoLoginUser` setting. GameJetty checks the client and active account before dispatch. A game or transfer in progress can delay a switch.

Steam decides whether a license is still valid and a shared copy is free. Cached reports may be incomplete, especially for free games you have never played. The general library also shows games found on disk without confirmed account access. Hide a profile to remove its exclusive games from the combined view. You can show it again in **Accounts**.

## Make the library yours

| Task | Where |
| --- | --- |
| Open Favorites, a collection, an account or the last section at launch | **Settings → General**. Choose the visible sidebar sections here too. |
| See only your uninstalled family games | Open the account first, then combine the two filters. |
| Edit artwork, favorites or collections | Right-click a game or open its details. Use a JPG or PNG up to 16 MiB and 20 megapixels. You can restore the original art. |
| Adjust the grid | Drag the bottom-right slider. In **Library**, change or hide the slider and toggle the context menu. |
| Change theme and motion | **Appearance** has dark gray and OLED black, Geist and Inter, optional avatars and motion settings. |
| Add a local game | **GameJetty → Add a non-Steam game**. Select a trusted local EXE. Launch requires confirmation. Removing the shortcut leaves the file intact. |
| Back up favorites and collections | **Settings → Data**. Preview before merging a `.gjbackup`. Manually added titles need their EXE selected again on another PC. |
| Repeat the guide | **Help** or **Settings → About → Take the tour**. You can also exit the app and run `GameJetty.exe --welcome`. |

### Downloads and the system tray

**Install** asks Steam to install the selected copy. Quick mode may begin a download immediately when there is one destination. Use the Steam dialog mode to choose a disk. **Downloads** shows progress, rate, queue and estimated download time when Steam provides data. Unpacking and verification may take longer. Pause or cancel in Steam.

**Uninstalling removes the shared local installation for all accounts.** Back up unsynced saves and mods first. In quick mode the confirmation in GameJetty can start removal immediately. To [move a game between drives](https://help.steampowered.com/en/faqs/view/4bd4-4528-6b2e-8327), follow the game instructions to open Steam, choose Storage, complete the move there, then refresh GameJetty.

The minus button minimizes to the taskbar. By default **×** hides GameJetty in the tray. Right-click its tray icon for recent games, favorites, account switching or Steam. **Alt+F4** exits GameJetty and leaves Steam running. Windows sign-in startup is optional and can start in the tray.

Under **Settings → Steam → Hide Steam to tray**, choose which events hide Steam's main window. The options cover opening GameJetty, Windows sign-in, switching accounts, launching or exiting a game, installing, uninstalling and refreshing licenses. Only the main Steam window is targeted. Sign-in and confirmation dialogs stay visible.

Opening GameJetty normally checks the Steam window once. At Windows sign-in, GameJetty may wait up to 15 seconds for an active account and another 1.5 seconds for its window. Opening Steam manually during this brief interval can also send it to the tray. Choose **Open Steam** in the GameJetty tray menu to cancel the wait. Once Steam is hidden you can reopen it immediately.

### Default shortcuts

| Keys | Action |
| --- | --- |
| Ctrl+K · F5 | Search by name or AppID · rescan |
| Ctrl+1 · Ctrl+2 · Ctrl+3 · Ctrl+4 | All · installed · favorites · not installed |
| Ctrl+D · Ctrl+L | Downloads · switch grid/list |
| Ctrl+, · Ctrl+Shift+P | Settings · privacy mode |
| F10 · Esc | Application menu · dismiss |

Remap the first ten actions in **Settings → Shortcuts**. Privacy mode masks account names, avatars, friend codes and paths inside GameJetty. Game titles and collection names remain visible.

## Local data and updates

GameJetty stores settings, license snapshots, shortcuts and artwork under `%LOCALAPPDATA%\GameJetty`. No GameJetty account or analytics service is involved. Import uses Steam's `licenses_print` command. Steam can record the reply in its own log. Local formats and commands can change with Steam updates.

- For a read-only preview of your library run `GameJetty.exe --inspect-library`. For ongoing use without Steam commands or update checks, set **Settings → Steam → Steam controls → Local only**. Local EXEs and Steam itself can still access the network.
- **Settings → About** checks GitHub Releases on request. Optional checks at startup are off by default and run at most once a day. GitHub receives ordinary connection metadata. GameJetty sends no account details or library to GitHub. Updates are installed manually.
- Before upgrading, exit GameJetty from the tray and back up your data folder. Run the new installer or unpack the new portable copy separately. The Windows uninstaller keeps user data and games. Use **Settings → Data** for explicit cleanup.

See [data handling](PRIVACY.md), [security and known caveats](SECURITY.md), [performance tests](PERF.md) and [contributing](CONTRIBUTING.md). Please keep real Steam logs, IDs, folders and profile screenshots out of public issues.

## Frequently asked questions

**Do I need Steam running?** You can browse saved libraries and edit collections while Steam is closed. GameJetty starts Steam when an action needs it. Steam handles sign-in, Steam Guard and access to games.

**Why does Windows warn me about the installer?** The installer and the app are unsigned. Only download from this repository. Compare the SHA-256 hash with the matching release's checksum file before running it. A matching hash checks the file contents. It does not verify the publisher's identity.

**Can I keep my settings when I switch editions?** The installer and portable build share one folder under your Windows profile. Quit the old copy from the tray first. Use **Settings → Data** to export favorites and collections separately.

## Feedback and plans

Use **Help → Report a bug** or **Suggest a feature** to open a GitHub form. You can also visit the [project](https://github.com/Waytemlolka/GameJetty) and [release history](https://github.com/Waytemlolka/GameJetty/releases) from Help. Opening a form sends no automatic report. Only include demo data. For security concerns, read [SECURITY.md](SECURITY.md) first.

[Report a bug](https://github.com/Waytemlolka/GameJetty/issues/new?template=bug.md) · [Suggest a feature](https://github.com/Waytemlolka/GameJetty/issues/new?template=feature.md)

The first priority after v1.0.0 is fixing issues reported by players. An optional in-app updater is planned for a later version. Today GameJetty checks for updates and you choose when to download and install them.

## License

GameJetty is free under the [MIT license](LICENSE). Copyright © 2026 [Waytemlolka](https://github.com/Waytemlolka). Valve does not sponsor or endorse GameJetty. See [third-party notices](THIRD-PARTY-NOTICES.txt) for bundled components. Geist and Inter use the SIL Open Font License 1.1.
