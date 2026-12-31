# Contributing to GameJetty

Issues and pull requests in English and Russian are welcome. Explain the specific thing you wanted to do, what happened, and the smallest steps to reproduce it. Use `--demo` for screenshots. See [SECURITY.md](SECURITY.md) before reporting sensitive problems.

Пишите на русском или английском. Приложите версию GameJetty и Windows, последовательность действий и ожидаемый результат. Для снимков используйте `--demo`. Не отправляйте файлы или журналы Steam, списки игр, данные профиля и снимки реальных аккаунтов.

## Build on Windows x64

Use PowerShell 7.2+, Rustup and a MinGW-w64 toolchain with `gcc` and `windres` on PATH. The supported packaging target is `x86_64-pc-windows-gnu`. From the project root run the following commands.

```powershell
$env:RUSTUP_TOOLCHAIN = '1.101.0-x86_64-pc-windows-gnu'
rustup toolchain install $env:RUSTUP_TOOLCHAIN --profile minimal --component rustfmt,clippy,rust-docs
Get-Command gcc, windres
cargo fetch --locked
./scripts/build-release.ps1
.\target\release\GameJetty.exe --demo
```

Use stable filenames for release metadata. The Cargo package version, Cargo.lock, both READMEs and the numeric and display versions in `app.rc` should agree. `scripts/build-release.ps1` remaps build paths and checks the resulting binary. To keep build products outside the checkout set `CARGO_TARGET_DIR` before building.

If the build path contains non-ASCII characters, the two PowerShell build and verification scripts use [Cargo’s intermediate build directory](https://doc.rust-lang.org/cargo/reference/config.html#buildbuild-dir) to work around path handling in some versions of MinGW. The scripts keep the final EXE in your chosen target directory. The cache uses a separate folder for each workspace under `GameJettyBuild` in the first suitable location among `LOCALAPPDATA`, `CARGO_HOME` and `TEMP`. For direct Cargo commands, or if all those paths contain non-ASCII characters, set `CARGO_BUILD_BUILD_DIR` to a short, writable ASCII path dedicated to this checkout before building. The scripts respect an explicit value.

Если в пути есть кириллица, `scripts/verify.ps1` и `scripts/build-release.ps1` сами выбирают отдельную папку для промежуточных файлов MinGW. Готовый EXE остаётся в выбранной папке сборки. Если нет подходящего пути или вы запускаете Cargo напрямую, задайте для `CARGO_BUILD_BUILD_DIR` короткий путь без кириллицы и других символов за пределами ASCII. Для каждого проекта используйте отдельную папку.

The default release channel comes from `package.repository` in Cargo.toml. Forks can override it at build time with `GAMEJETTY_REPOSITORY=owner/repo`. An invalid override such as `disabled` disables requests. Automatic checks require explicit opt-in. A user must choose Update before the registered Windows installation requests the matching setup asset. Keep the stable tag, installer filename, API digest, NSIS registration and update arguments in sync. Portable stays manual.

## Test a change

- Start with a regression test. Use synthetic Steam files in a private temporary directory. Avoid real identifiers, names, credentials and personal paths in fixtures.
- Run `./scripts/verify.ps1 -NoWindow` to check formatting, Clippy, tests, release compilation and binary markers without desktop interaction.
- On an interactive Windows desktop run `./scripts/verify.ps1 -MotionRuns 3`. Let the test window stay visible. Use 100% scaling and enough space for a 1440 × 880 window. Repeat the affected workflow in the built EXE. Check both languages, themes, and 820 × 560 and 1280 × 800 layouts.
- Optional on your own PC, `./scripts/verify.ps1 -LocalSteam -MotionRuns 3` additionally reads the local Steam library and saved reports. No login, game launch, installation or profile switch is required. Review results locally. Do not upload logs from private sessions.
- For manual checks try `--demo --welcome`, `--demo --downloads`, `--demo --games=1000` or `--inspect-library`. See [PERF.md](PERF.md) for memory and scrolling measurements.

GameJetty uses Rust and Iced. `src/main.rs` routes messages. `library.rs` and `selection.rs` handle library and account choices. `steam.rs` and `licenses.rs` read Steam state. `launch.rs` handles requests. `storage.rs` guards local files. UI copy is defined next to each view using `tr!`. Keep account identity separate from display names and keep the Steam client responsible for authentication.

## Packaging and CI

The optional Setup Check utility uses the Windows .NET Framework 4 C# compiler. Packaging embeds the SHA-256 of the final installer. Run `./tools/setup-assistant/test.ps1` to exercise the file checks and the launch prompt with synthetic files.

Use a clean checkout with all dependencies fetched. `./tools/ci-tools.ps1` downloads pinned versions of cargo-audit, cargo-about and NSIS to a **new** directory with SHA-256 verification. It does not change PATH. Locally installed equivalents also work. Test releases in a new output directory.

```powershell
$tools = ./tools/ci-tools.ps1 -Directory ../gj-build-tools
./tools/check-source.ps1
& $tools.Audit audit --file Cargo.lock --target-arch x86_64 --target-os windows
./tools/notices.ps1 -CargoAbout $tools.CargoAbout -Check
./scripts/package.ps1 -OutputDir ../dist -Makensis $tools.Makensis -CargoAbout $tools.CargoAbout
```

After a dependency change use `./tools/notices.ps1 -CargoAbout $tools.CargoAbout` and review the diff before committing. The Windows workflow checks the tree, dependencies, licenses, tests and packaging with read-only repository permissions. Only a manual run retains short-lived test artifacts. It never publishes releases.

Run installation tests on a Windows desktop with a previous known-good EXE. Set the current version from Cargo metadata and pass the previous binary path. The fixture uses a unique temporary directory and a temporary HKCU key. The optional `-CheckApp` launches the installed executable once in read-only mode.

```powershell
$version = (cargo metadata --offline --locked --format-version 1 --no-deps | ConvertFrom-Json).packages[0].version
./installer/test.ps1 -InputDir "../dist/GameJetty-v$version" -PreviousExe ../previous/GameJetty.exe -Version $version -Makensis $tools.Makensis -CheckApp
```

Before publishing, review the history and author metadata, third-party notices, the project license, the unsigned binary warning and the prepared release notes. Test the final package in a clean Windows profile and on a second machine if possible. Verify account changes and game actions only on a consenting user's test machine.

Distribute the Setup EXE, portable ZIP, source ZIP and the flat `SHA256SUMS.txt` beside those three files. The unpacked application folder also contains a separate local checksum manifest. Release tags use three decimal components, e.g. `v1.0.0`.
