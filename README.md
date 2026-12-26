<div align="center">

<img src="app/icons/icon.png" alt="SaveDock logo" width="96" />

# SaveDock

**Versioned backups of your PC game saves on Windows, with restore and undo.**

![Windows 10 and 11](https://img.shields.io/badge/Windows-10%20%7C%2011-0078D4?style=for-the-badge)
![Rust](https://img.shields.io/badge/Rust-171719?style=for-the-badge&logo=rust&logoColor=white)
![Tauri 2](https://img.shields.io/badge/Tauri-2-171719?style=for-the-badge&logo=tauri&logoColor=white)
[![License: MIT](https://img.shields.io/badge/License-MIT-171719?style=for-the-badge)](LICENSE)
[![CI](https://img.shields.io/github/actions/workflow/status/HypeLP/SaveDock/ci.yml?branch=main&style=for-the-badge&label=CI)](https://github.com/HypeLP/SaveDock/actions/workflows/ci.yml)

<br />

![SaveDock library with game covers and their backup state](docs/screenshots/library.png)

</div>

SaveDock finds the saves of the games installed on your PC, copies them into a backup folder you choose, and lets you go back to any earlier version. It runs locally and needs no account.

> [!IMPORTANT]
> **SaveDock 2.0 is in alpha and no release has been published yet.** For now, [build it from source](#building-from-source). Packages will appear on the [Releases page](https://github.com/HypeLP/SaveDock/releases) as a portable exe and an installer, with their checksums in `SHA256SUMS.txt`. They are not code signed, so SmartScreen may warn about them and Smart App Control may block them.

---

## Screenshots

These pictures show the interface of SaveDock filled with invented sample data. The games, covers, paths and dates are made up.

<table>
  <tr>
    <td width="50%">
      <img src="docs/screenshots/game.png" alt="Page of one game with its saved versions" />
      <p align="center"><strong>Game page</strong><br />Current state and the timeline of saved versions</p>
    </td>
    <td width="50%">
      <img src="docs/screenshots/restore.png" alt="Restore dialog listing the files to be written" />
      <p align="center"><strong>Restore</strong><br />See which files will be written before you confirm</p>
    </td>
  </tr>
  <tr>
    <td width="50%">
      <img src="docs/screenshots/needs-backup.png" alt="Games that need a backup" />
      <p align="center"><strong>Needs backup</strong><br />Games that are new or have changed since their last backup</p>
    </td>
    <td width="50%">
      <img src="docs/screenshots/settings.png" alt="Settings dialog" />
      <p align="center"><strong>Settings</strong><br />Backup folder, retention rules, covers and language</p>
    </td>
  </tr>
</table>

---

## Features

**Finding games**

- Finds games through Steam, Epic Games, GOG, Ubisoft Connect, EA app, Battle.net and Xbox.
- Looks up save locations in a bundled, offline catalog built from the [Ludusavi Manifest](https://github.com/mtkennerly/ludusavi-manifest).
- Backs up save files and, where a game uses it, the Windows registry.
- **Add game** covers anything that is not found, and you can add further save paths to a known game.
- Games you do not care about can be hidden.

**Backing up**

- Backups happen only when you start them: one game, or **Back up all**, which skips hidden games.
- Every version is complete and can be restored on its own.
- Identical content is stored once per game. A game that has not changed gets no new version.
- Versions can have a note. Versions marked **Keep forever** are never removed automatically.

**Restoring**

- The current state is stored first, so **Undo last restore** can bring it back.
- All content is unpacked and checked against its checksum before any save is replaced. If a restore fails part way, SaveDock puts the previous files back.
- Removing current files that are not part of the chosen version is optional and off by default.
- Files below your user folders are restored to the folders of the current Windows user.

**Coming from version 1**

- Settings are taken over, and backups made by version 1 in the same backup folder can be imported. The original files are not changed.

The interface is available in English and German.

### Limits

- Steam Cloud may replace a restored save at the next start. If Steam asks, choose the local files.
- Xbox saves are synced by Windows. Restoring them is not officially supported and may not work.
- Close a game before you restore its saves.

---

## Usage

1. Start SaveDock and choose where backups go. It uses a `SaveDock Backups` folder there. Another drive or a cloud folder is a good choice.
2. Select **Back up all**, or open a game and select **Back up now**.
3. To go back, open a game, pick a version and select **Restore**.
4. If that was the wrong version, select **Undo last restore**. The button is shown until you make a new backup; after that, the earlier state is still in the list as **Before restore**.

`Ctrl` + `F` jumps to the search, and `Esc` leaves a game page.

---

## How storage works

```text
SaveDock Backups\
└── Library\
    └── <game>-<id>\
        ├── versions\   one JSON file per version
        └── content\    each distinct file once, compressed with Zstandard
                        and named after its BLAKE3 checksum
```

The backups are not encrypted. The version files contain the full paths of your saves, which usually include your Windows user name, so keep that in mind before you share the folder.

After a new backup, older versions are thinned out. A version stays as long as one of these rules applies (defaults, adjustable in the settings):

- it is one of the 10 latest versions
- it is the newest version of one of the last 7 days that have a version
- it is the newest version of one of the last 4 weeks that have a version
- it is marked **Keep forever**

The states stored before a restore are counted separately; the latest 5 are kept.

Settings, the last scan and downloaded covers are in `%LOCALAPPDATA%\SaveDock`, also when you run the portable exe. Set the environment variable `SAVEDOCK_DATA` to use another folder.

---

## Privacy

- No account and no telemetry.
- The only thing SaveDock itself fetches from the network is game covers that are missing from Steam's local cache. It sends the game's public Steam app ID to Steam (`api.steampowered.com`, then `shared.akamai.steamstatic.com` for the image). As with any web request, Steam sees your IP address. You can turn this off with **Download missing covers from Steam** in the settings.
- The installer may download Microsoft's WebView2 runtime if it is missing.

---

## Building from source

You need Windows, [Rust](https://rustup.rs) (stable, 1.97 or newer), the Microsoft C++ Build Tools and the WebView2 runtime, which is part of Windows 11.

```powershell
git clone https://github.com/HypeLP/SaveDock.git
cd SaveDock

cargo test --workspace
cargo run -p savedock
cargo build --release -p savedock   # target\release\savedock.exe
```

Windows blocks freshly built programs while Smart App Control is on.

To create the packages:

```powershell
.\scripts\build.ps1
```

It checks the code and puts the portable exe, the installer and `SHA256SUMS.txt` into `target\package`. The installer step needs Node.js (for `npx`).

The screenshots are generated from the real interface and the sample data in `docs/demo`. This needs Node.js 22 or newer and Microsoft Edge or Google Chrome:

```powershell
node scripts/screenshots.mjs           # regenerate docs/screenshots
node scripts/screenshots.mjs --serve   # open the printed address to try the demo
```

---

## Project structure

```text
core/       finding games and saves, backups, restore with undo, import
app/        the Tauri application (Rust in app/src, interface in app/ui)
cli/        a small command line for trying out the core
Catalog/    the bundled game catalog and the script that builds it
scripts/    packaging and screenshots
docs/       screenshots and their sample data
```

The interface is plain HTML, CSS and JavaScript without a build step.

---

## Contributing and security

Bug reports and pull requests are welcome; see [CONTRIBUTING.md](CONTRIBUTING.md). Please report vulnerabilities privately as described in [SECURITY.md](SECURITY.md). Changes are listed in the [changelog](CHANGELOG.md).

---

## License and credits

SaveDock is released under the [MIT License](LICENSE).

Save locations come from the [Ludusavi Manifest](https://github.com/mtkennerly/ludusavi-manifest) by Matthew T. Kennerly. See [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md) for its license and other notices.

SaveDock is an independent project and is not affiliated with any store or publisher.
