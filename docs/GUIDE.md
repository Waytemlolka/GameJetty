# GameJetty user guide

![GameJetty](images/banner-en.png)

[Overview](../README.md) · [Русский](GUIDE.ru.md) · [Download for Windows](https://github.com/Waytemlolka/GameJetty/releases)

## Get started

GameJetty v1.0.3 targets 64-bit Windows 10 and 11. Use the desktop Steam client to import licenses, switch accounts and run Steam games.

1. Choose `GameJetty-v1.0.3-Setup.exe` for a per-user installation with a Start menu shortcut, or extract `GameJetty-v1.0.3-portable.zip` into a new folder. Both use the same local data. The builds are unsigned. Compare the SHA-256 hash of your download with `SHA256SUMS.txt`.
2. Leave **Launch GameJetty** checked and click **Finish**. Choose **Connect Steam** in the welcome window. GameJetty starts Steam if needed and imports owned and shared games, including uninstalled titles. On a shared PC choose **Manual setup** if other people have saved accounts.
3. Pick a game in **All games**. Use the menu under its cover to select an account, then click **Play**. Confirm if Steam needs to restart on another account. Complete any sign-in or Steam Guard prompt in Steam.
4. Bought a game or changed family membership? Choose **Accounts → Refresh games** for the active account or **Import all libraries** to repeat the full check. **F5** rereads local installations and saved reports.
5. If an import failed or returned an incomplete report, choose **Accounts → Retry unfinished accounts**. GameJetty skips accounts that already returned complete reports.

Importing all libraries can restart Steam several times. GameJetty skips hidden accounts and those without saved sign-in. If the original account requires manual sign-in, GameJetty stays on it. Games or downloads may prevent a switch, including a return to the original profile. Check the active account if the import stops. To import manually, sign in to Steam and select **Accounts → Import games**.

Connecting through the tour enables automatic refresh for the active, previously imported account when Steam is already running. Turn this off under **Settings → Steam → Library refresh → Manual**. Existing installations keep manual refresh by default.

## If the installer won't open

If Windows displays a warning, check the message and the file source. If there is no wizard or running installer and no warning, download **GameJetty-v1.0.3-Setup-Check.exe** from the same release. Open it next to **GameJetty-v1.0.3-Setup.exe**. It looks for that exact setup file next to itself or in Downloads, then offers a file picker if needed. Confirm opening the wizard after SHA-256 verification. Keep any `GJ-CHECK` error code. The helper downloads nothing and leaves Windows protection settings intact.

```powershell
Get-FileHash .\GameJetty-v1.0.3-Setup.exe -Algorithm SHA256
```

**Window won’t open?** Try compatibility mode, which draws the interface using the CPU. If GameJetty is running in the tray, quit it first. After the installer finishes, hold **Shift** while opening `GameJetty.exe`. For the portable version, open PowerShell in the extracted folder and run `.\GameJetty.exe --software`.

If the problem persists, share only the `GJ-...` error code if shown, your Windows version and your graphics card model. Keep profile details private.

## Filter a single account

Each Steam AppID has one card. Open an account on the left to see only the games that account could access at the last import. Select **Filters** and combine family access with **Not installed**. Switch accounts in the sidebar and the first account's filters will stay where you left them for the session. Opening a sidebar section leaves your Steam login unchanged.

![The compact list showing a game with three possible launch accounts](images/list-en.png)

In **Settings → Steam**, choose whether to remember your last choice, prefer the active account, prefer an owned copy, or ask when several accounts qualify. A switch may update the current Windows user's Steam `AutoLoginUser` setting. GameJetty checks the client and active account before dispatch. A game or transfer in progress can delay a switch.

For a shared game, open its details, select the family account and choose **Check access**. GameJetty refreshes that account’s licenses and may temporarily switch Steam accounts. Steam checks whether a shared copy is free only at launch.

Cached reports may be incomplete, especially for free games you have never played. The general library also shows games found on disk without confirmed account access. Hide a profile to remove its exclusive games from the combined view. You can show it again in **Accounts**.

## Make the library yours

| Task | Where |
| --- | --- |
| Open Favorites, a collection, an account or the last section at launch | **Settings → General → Start page**. Choose visible sidebar sections in **General** too. |
| Keep a game at the top | Right-click the game and choose **Pin to top** or **Unpin**, or use the pin in game details. Pins follow the current search and filters. |
| See only your uninstalled family games | Open the account first, then combine the two filters. |
| Edit artwork, favorites or collections | Right-click a game or open its details. Use a JPG or PNG up to 16 MiB and 20 megapixels. You can restore the original art. |
| Adjust the grid | Hold Ctrl and scroll over the grid, drag the bottom-right slider or choose one of five sizes in **View → Cover size**. **Settings → Library** lets you hide the slider or disable the context menu. |
| Change theme and motion | **Appearance** has dark gray and OLED black, Geist and Inter, optional avatars and motion settings. |
| Add a local game | **GameJetty → Add a non-Steam game**. Select a trusted local EXE. Launch requires confirmation. Removing the shortcut leaves the file intact. |
| Back up favorites and collections | **Settings → Data**. Preview before merging a `.gjbackup`. Manually added titles need their EXE selected again on another PC. |
| Repeat the guide | **Help** or **Settings → About → Take the tour**. You can also exit the app and run `GameJetty.exe --welcome`. |

### Launch history

Open **Tools → Launch history** to see the last 50 launches through GameJetty, with the game, local time and Steam account when applicable. Steam launches appear only after Steam confirms them. Hidden profiles stay out of view. Privacy mode masks account names.

**Pause** stops recording until you choose **Resume**. To delete every entry, including hidden ones, choose **Clear… → Clear history**. This leaves Steam data intact. History and pins stay on this PC and are excluded from `.gjbackup` files.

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
- **Settings → Diagnostics** shows a summary and error categories with codes for the current session. **Copy report** puts these details on the clipboard without names, paths or IDs. Nothing is sent. **Clear** removes the session errors.
- **Settings → About → Check for updates** checks GitHub Releases. Optional startup checks run at most once a day and are off by default. GitHub receives connection metadata. GameJetty sends no account details or library. Checks are disabled in local-only mode, read-only preview and the demo.
- **Installed on Windows** — If a newer release is available, choose **Update** to approve installation. Stay on the page while GameJetty downloads the installer, checks its SHA-256 against GitHub’s release metadata and restarts. Settings are kept. Wait for any active transfers or imports to finish first.
- **Upgrading from 1.0.2 or earlier** — Exit GameJetty from the tray, back up your data folder and run the new installer manually once. For **Portable**, always extract the latest ZIP into a new folder. Uninstalling through Windows keeps your data and games. Use **Settings → Data** for explicit cleanup.

See [data handling](../PRIVACY.md), [security and known caveats](../SECURITY.md), [performance tests](../PERF.md) and [contributing](../CONTRIBUTING.md). Please keep real Steam logs, IDs, folders and profile screenshots out of public issues.

## Frequently asked questions

**Do I need Steam running?** You can browse saved libraries and edit collections while Steam is closed. GameJetty starts Steam when an action needs it. Steam handles sign-in, Steam Guard and access to games.

**Why does Windows warn me about the installer?** The installer and the app are unsigned. Only download from this repository. Compare the SHA-256 hash with the matching release's checksum file before running it. A matching hash checks the file contents. It does not verify the publisher's identity.

**Can I keep my settings when I switch editions?** The installer and portable build share one folder under your Windows profile. Quit the old copy from the tray first. Use **Settings → Data** to export favorites and collections separately.
