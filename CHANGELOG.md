# Changelog

All notable changes to this project are documented in this file. The format is based on
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [Unreleased]

SaveDock 2.0 is a rewrite in Rust with a new interface built on Tauri.

### Added

- Finds games from Steam, Epic Games, GOG, Ubisoft Connect, EA app, Battle.net and Xbox, using a bundled
  catalog built from the Ludusavi Manifest. Games and save paths can also be added by hand.
- Backs up save files and Windows registry keys as complete versions. Identical content is stored once,
  compressed with Zstandard and checked with BLAKE3.
- Restore stores the current state first, so it can be undone. A failed restore is rolled back.
- Notes on versions, versions that are kept forever, and rules for thinning out older versions.
- Imports backups made by SaveDock 1 and takes over its settings. The old backups stay untouched.
- Game covers from Steam's local cache or from Steam (can be turned off), program icons, or your own image.
- English and German interface.
- Portable program and per-user installer for Windows x64.

### Removed

- The .NET version 1.

### Fixed

- Launcher folders no longer count as installed games. A game could appear only because the Steam client
  matched one of its folder names.
- Windows programs that merely share their name with a game are no longer listed unless saves are found.
- A temporary file left by an interrupted backup no longer makes deleting or thinning out versions fail.
- `savedock-cli plan` no longer claims that every removal needs `--exact`.
