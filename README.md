# GameJetty

<!-- web-only -->
<p>
  <a href="https://github.com/Waytemlolka/GameJetty/releases/latest"><img src="docs/images/download-en.png" alt="Download for Windows" height="30"></a>
  &nbsp;
  <img src="docs/images/platform.svg" alt="v1.0.3 · Windows x64 · MIT" height="23">
  <a href="https://github.com/Waytemlolka/GameJetty/releases"><img src="https://img.shields.io/github/downloads/Waytemlolka/GameJetty/total?label=File%20downloads&amp;labelColor=1d1d1f&amp;color=404044&amp;style=flat&amp;cacheSeconds=300" alt="File downloads" height="23"></a>
</p>
<!-- /web-only -->

**One library for all your Steam accounts.** Find a game, see who owns it or has access through Steam Families, and pick a launch account right under the cover.

[Русский](README.ru.md) · [Download for Windows](https://github.com/Waytemlolka/GameJetty/releases/latest) · [User guide](docs/GUIDE.md) · [Roadmap](ROADMAP.md)

To try the interface without signing in to Steam, open PowerShell in the app folder and run the demo.

```powershell
.\GameJetty.exe --demo
```

![GameJetty in OLED black with 24 demo titles and four profiles](docs/images/library-en.png)

## Why GameJetty

- **One card per game.** See every account that can play a title, including games you haven't installed.
- **Filters for each account.** Find uninstalled family games on one profile and keep the filters in your other sections intact.
- **Launch through Steam.** GameJetty asks before switching accounts. Steam handles your password and Steam Guard.
- **A library that opens your way.** Choose a start page, pin games to the top and resize covers with Ctrl + mouse wheel. **Tools → Launch history** lists the last 50 launches through GameJetty.
- **Local storage.** Your libraries, favorites and collections stay on your PC. GameJetty has no telemetry and needs no separate account.

## Install

GameJetty runs on Windows 10 and 11 x64. Install the Steam desktop client to import licenses and launch Steam games.

1. Download the [Windows installer or portable ZIP](https://github.com/Waytemlolka/GameJetty/releases/latest). The builds are unsigned. [Compare the SHA-256 hash](docs/GUIDE.md) with `SHA256SUMS.txt`, then run `GameJetty-v1.0.3-Setup.exe` or extract `GameJetty-v1.0.3-portable.zip` into a new folder.
2. Leave **Launch GameJetty** checked and click Finish. On first launch, choose **Connect Steam**. GameJetty starts Steam, checks saved accounts in turn and tries to return to your original account. Already using GameJetty? Open **Accounts → Import all libraries**.
3. In **All games**, choose the account under the cover and click **Play**.

**Upgrading from 1.0.2 or earlier?** Run the new installer once. For future releases, use **Settings → About → Check for updates → Update**. The installed app verifies the download and restarts. Portable copies still need a new ZIP.

**No setup window?** If Windows displayed no warning, download `GameJetty-v1.0.3-Setup-Check.exe` from the same release. Open it next to the installer to verify the file and confirm opening the wizard. [Setup troubleshooting](docs/GUIDE.md)

**Installed but the app won’t open?** Hold **Shift** when starting `GameJetty.exe` or run `.\GameJetty.exe --software` in PowerShell from the extracted folder.

## Pick a launch account

In the demo, North and Echo can both play Northfall. Select the name beside **Play** to pick the account for your next launch.

![Choosing a launch account for Northfall](docs/images/accounts.gif)

## Build and feedback

[Build from source](CONTRIBUTING.md) · [Performance tests](PERF.md) · [Privacy](PRIVACY.md) · [Security](SECURITY.md)

[Report a bug](https://github.com/Waytemlolka/GameJetty/issues/new?template=bug.md) · [Suggest a feature](https://github.com/Waytemlolka/GameJetty/issues/new?template=feature.md)

**Settings → Diagnostics → Copy report** copies a summary and session error codes to the clipboard. Review it before sharing. Use the demo for screenshots. Keep Steam logs and personal account details out of issues.

## License

GameJetty is free under the [MIT license](LICENSE). Copyright © 2026 [Waytemlolka](https://github.com/Waytemlolka). Valve does not sponsor or endorse GameJetty. See [third-party notices](THIRD-PARTY-NOTICES.txt) for bundled components. Geist and Inter use the SIL Open Font License 1.1.
