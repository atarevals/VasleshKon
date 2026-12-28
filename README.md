<p align="center"><img src="docs/images/logo.png" width="260" alt="VasleshKon logo"></p>

<h1 align="center">Vaslesh Kon</h1>

<p align="center">
  <a href="https://github.com/atarevals/VasleshKon/releases"><img src="https://img.shields.io/github/downloads/atarevals/VasleshKon/total?style=flat-square&logo=github" alt="Downloads"></a>
  <a href="https://github.com/atarevals/VasleshKon/releases"><img src="https://img.shields.io/github/v/release/atarevals/VasleshKon?include_prereleases&style=flat-square&color=FF5300" alt="Latest version"></a>
  <a href="https://github.com/atarevals/VasleshKon/actions/workflows/windows.yml"><img src="https://img.shields.io/github/actions/workflow/status/atarevals/VasleshKon/windows.yml?branch=main&style=flat-square&label=build" alt="Build status"></a>
  <a href="https://github.com/atarevals/VasleshKon/stargazers"><img src="https://img.shields.io/github/stars/atarevals/VasleshKon?style=flat-square&logo=github&color=FF5300" alt="GitHub stars"></a>
  <br>
  <img src="https://img.shields.io/badge/Windows-10%20%7C%2011%20x64-0078D4?style=flat-square" alt="Windows 10 and 11, x64">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-44CC11?style=flat-square" alt="MIT license"></a>
  <img src="https://img.shields.io/badge/built%20with-Rust-B7410E?style=flat-square&logo=rust&logoColor=white" alt="Built with Rust">
  <img src="https://img.shields.io/badge/built%20with-Flutter-02569B?style=flat-square&logo=flutter&logoColor=white" alt="Built with Flutter">
  <br>
  <img src="https://img.shields.io/badge/Discord-supported-5865F2?style=flat-square&logo=discord&logoColor=white" alt="Discord supported">
  <img src="https://img.shields.io/badge/Roblox-supported-E2231A?style=flat-square&logo=roblox&logoColor=white" alt="Roblox supported">
  <img src="https://img.shields.io/badge/Wattpad-supported-FF500A?style=flat-square&logo=wattpad&logoColor=white" alt="Wattpad supported">
</p>

<p align="center">
  <b>VasleshKon</b> (وصلش کن, "connect it") opens Discord, Roblox and Wattpad on networks that filter them.<br>
  Pick your services and press the power button. No VPN server, and other traffic keeps its normal route.
</p>

<p align="center">
  <img src="docs/images/banner.png" alt="The VasleshKon window: ready to connect in light mode, connected in dark mode" width="900">
</p>

<p align="center">
  <a href="#install">Install</a> ·
  <a href="#how-it-works">How it works</a> ·
  <a href="#screenshots">Screenshots</a> ·
  <a href="docs/guide.md">Guide</a> ·
  <a href="#build-from-source">Build</a> ·
  <a href="CHANGELOG.md">Changelog</a> ·
  <a href="#credits">Credits</a>
</p>

> [!NOTE]
> VasleshKon is in active development. Builds are signed with our own certificate, not one from a public authority, so Windows SmartScreen may warn you.

## Why use it

- **One button.** Choose services, connect, close the window. It keeps running in the tray.
- **Finds what works.** 19 connection methods. Automatic mode tests them on your network and remembers the best one.
- **Touches only what you select.** Other sites, apps and your system DNS stay as they are.
- **Cleans up after itself.** If setup fails halfway, it rolls back. Uninstall removes its hosts entries, DNS rule and Discord setting.
- **Fixes the Discord updater.** A local bridge helps when Discord is stuck on "Checking for updates".

It does not hide your IP address or encrypt your other traffic. If you need that, use a VPN.

## Install

Get one of these from [Releases](https://github.com/atarevals/VasleshKon/releases):

| File | For |
| --- | --- |
| `VasleshKon-Windows-Setup-x64.exe` | Most people. Adds a Start menu entry and an uninstaller. |
| `VasleshKon-Windows-Portable-x64.zip` | No installation. Extract, open `vasleshkon.exe` and press the power button. Disconnecting or closing the app undoes everything. |
| `VasleshKon-Windows-Setup-x64.msix` | Needs our certificate trusted first; see the release notes. |

With Setup or the MSIX, click **Install** in the app once and approve the Windows prompt. After that the power button connects.

You need 64-bit Windows 10 (1809 or later) or Windows 11. Testing so far has been on Windows 11.

Turn off your VPN and tools such as GoodbyeDPI or zapret first. They can conflict with VasleshKon.

## Screenshots

| | |
| :---: | :---: |
| <img src="docs/images/test.png" alt="Connection test" width="420"><br>Test every method on your network | <img src="docs/images/details.png" alt="Details" width="420"><br>See what is active |
| <img src="docs/images/method.png" alt="Connection method" width="420"><br>Automatic, or pick a method yourself | <img src="docs/images/settings.png" alt="Settings" width="420"><br>Startup, tray and Discord bridge |

## How it works

```mermaid
flowchart LR
    A[Discord, Roblox, Wattpad] --> B[VasleshKon on your PC]
    B -->|reshaped first packets| C{Filter}
    C --> D[The real servers]
    E[Everything else] -->|untouched| F[Internet]
```

1. The names of the services you selected point to a proxy on `127.0.0.1`.
2. The proxy finds the real address through encrypted DNS where the network allows it.
3. It sends the start of the TLS handshake in a form the filter does not match, then passes the encrypted traffic through. It cannot read your messages.

## Something not working?

1. Open **Advanced settings → Connection test** and click **Start test**.
2. If Discord is stuck updating, use **Settings → Maintenance → Repair Discord**.
3. Still stuck? Click **Report an issue**. It copies a report for you to paste.

The [guide](docs/guide.md) covers port conflicts, console commands and exit codes.

## Build from source

You need Rust and Flutter 3.50.4, plus Visual Studio Build Tools with the C++ workload. The Rust version is pinned in `rust-toolchain.toml`.

```powershell
pwsh -File tools/package.ps1
```

The script checks the tools, builds everything and writes a ZIP with its SHA-256 list. Add `-Installers` for Setup.exe and the MSIX, which also needs Inno Setup 6.

[AGENTS.md](AGENTS.md) explains the code, commits and releases. [CONTRIBUTING.md](CONTRIBUTING.md) is the place to start if you want to help.

| Folder | What it holds |
| --- | --- |
| `app/` | Flutter window |
| `crates/core` | Rules and decisions, no Windows code |
| `crates/windows` | Service, proxy, setup and tray |
| `crates/client`, `crates/wire` | The link between the window and the engine |

## Credits

- [WinDivert 2.2.2-A](https://github.com/basil00/WinDivert/releases/tag/v2.2.2) by Basil Projects. Unchanged x64 runtime for automatic Discord media priority recovery on Windows, under LGPLv3. [Corresponding source](https://github.com/basil00/WinDivert/tree/v2.2.2). The trial package includes the license in `voice/WinDivert-LICENSE.txt`.

<details>
<summary>EMYDPI, Flutter, Rust crates and other work VasleshKon builds on</summary>

- **EMYDPI** by Yiğit Can İslamoğlu, [github.com/yigitislamoglu/EMYDPI](https://github.com/yigitislamoglu/EMYDPI), [MIT License](LICENSE). Ported to Rust and Flutter.
- **Flutter** by The Flutter Authors, [flutter.dev](https://flutter.dev). License: BSD-3-Clause, see [THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt) section 5. Unchanged.
- **ffi** 2.2.0 by the Dart project authors, [pub.dev/packages/ffi](https://pub.dev/packages/ffi). License: BSD-3-Clause, text E in [THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt). Unchanged.
- **fixnum** 1.1.1 by the Dart project authors, [pub.dev/packages/fixnum](https://pub.dev/packages/fixnum). License: BSD-3-Clause, text E in [THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt). Unchanged.
- **material_ui** 1.14.0 by The Flutter Authors, [pub.dev/packages/material_ui](https://pub.dev/packages/material_ui). License: BSD-3-Clause, text F in [THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt). Unchanged.
- **protobuf** 6.1.0 by the Dart project authors, [pub.dev/packages/protobuf](https://pub.dev/packages/protobuf). License: BSD-3-Clause, text E in [THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt). Unchanged.
- **Material Icons** (subset built by the Flutter SDK) by Google, [github.com/google/material-design-icons](https://github.com/google/material-design-icons). License: CC BY 4.0, text L in [THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt). Unchanged.
- **prost** 0.14.6 by Dan Burkert, Lucio Franco, Casper Meijn and Tokio Contributors, [github.com/tokio-rs/prost](https://github.com/tokio-rs/prost). License: Apache-2.0, text B in [THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt). Unchanged.
- **tokio** 1.55.1 by Tokio Contributors, [github.com/tokio-rs/tokio](https://github.com/tokio-rs/tokio). License: MIT, text A in [THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt). Unchanged.
- **rustls** 0.23.49 by Joseph Birr-Pixton and contributors, [github.com/rustls/rustls](https://github.com/rustls/rustls), with **ring** 0.17.14 by Brian Smith, [github.com/briansmith/ring](https://github.com/briansmith/ring). Licenses: Apache-2.0, ISC or MIT (rustls); Apache-2.0 AND ISC (ring), see [THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt). Unchanged.
- **serde_json** 1.0.157 by the serde-rs contributors, [github.com/serde-rs/json](https://github.com/serde-rs/json). License: MIT or Apache-2.0, see [THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt). Unchanged.
- **windows** 0.101.0 and **windows-sys** 0.101.0 by Microsoft Corporation, [github.com/microsoft/windows-rs](https://github.com/microsoft/windows-rs). License: MIT or Apache-2.0, see [THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt). Unchanged.
- **Microsoft Visual C++ runtime** 14.44.35211.0 (`msvcp140.dll`, `vcruntime140.dll`, `vcruntime140_1.dll`) by Microsoft Corporation, shipped under the [Microsoft Software License Terms](https://visualstudio.microsoft.com/license-terms/). Unchanged.

Everything else these bring along, including the other Rust crates and Dart packages, is listed with its license text in [THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt).

</details>

## License

[MIT](LICENSE)
