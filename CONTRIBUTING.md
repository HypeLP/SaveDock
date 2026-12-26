# Contributing to SaveDock

Bug reports and pull requests are welcome.

## Setup

SaveDock runs on Windows only. You need:

- [Rust](https://rustup.rs), 1.97 or newer, with the MSVC toolchain
- the Microsoft C++ Build Tools
- the WebView2 runtime, which is part of Windows 11

Windows blocks freshly built programs while Smart App Control is on.

```powershell
cargo run -p savedock
```

The interface is plain HTML, CSS and JavaScript in `app/ui`; it needs no Node.js build step.

## Protect your own saves while testing

SaveDock reads and writes real save games. Before you try out a change:

1. Use a separate settings folder:

   ```powershell
   $env:SAVEDOCK_DATA = "$env:TEMP\savedock-dev"
   cargo run -p savedock
   ```

2. Choose an empty test folder as the backup folder in the app.
3. Restore and undo overwrite files and registry values on this PC. Only use them on games whose saves you
   can afford to lose.

The tests work in temporary folders. The registry test uses a temporary key below `HKCU\Software`.

## Checks

Run these before opening a pull request. CI runs the same.

```powershell
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

`scripts/build.ps1` runs them and then builds the portable program and the installer into `target\package`.
The installer step needs Node.js (for `npx`).

## Code layout

- `core`: finding games and saves, backups, restore with undo, import of older backups
- `app`: the Tauri application; `app/src` is the Rust side, `app/ui` the interface
- `cli`: a small command line for trying out the core
- `Catalog`: the bundled game catalog and the script that builds it

Format with `cargo fmt` (see `rustfmt.toml`) and keep comments short.

## Interface texts

All visible texts are in `app/ui/text.js`, each in English and German. Add both.

## A game is missing or a path is wrong

Save locations come from the [Ludusavi Manifest](https://github.com/mtkennerly/ludusavi-manifest), so
please report wrong or missing paths there; SaveDock picks them up when the catalog is updated.
To back up such a game right away, use **Add game** in SaveDock, or open the game and choose
**Edit save paths**.

If the path is in the manifest and SaveDock still does not find the game, open a bug report here.

## License

By contributing you agree that your contribution is released under the [MIT License](LICENSE).
