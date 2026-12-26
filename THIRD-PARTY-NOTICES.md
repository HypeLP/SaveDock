# Third-party notices

SaveDock itself is released under the [MIT License](LICENSE).

## Ludusavi Manifest

The game catalog in `Catalog/windows.json.gz` is built from the
[Ludusavi Manifest](https://github.com/mtkennerly/ludusavi-manifest) by Matthew T. Kennerly (mtkennerly),
snapshot [`ff0faa56840b0081c11a5b2c28f44bd478b29faf`](https://github.com/mtkennerly/ludusavi-manifest/tree/ff0faa56840b0081c11a5b2c28f44bd478b29faf).
The bundled file is a compiled, Windows-only subset of the manifest, produced by `Catalog/build-catalog.py`.
It is compiled into the SaveDock program.

The manifest is available under the MIT License, see
[Catalog/ludusavi-manifest-LICENSE.txt](Catalog/ludusavi-manifest-LICENSE.txt).

## Rust dependencies

SaveDock is built with third-party Rust crates. Each has its own license. The exact crates and versions
are listed in [Cargo.lock](Cargo.lock).

## Trademarks and covers

SaveDock is an independent project. It is not affiliated with, endorsed by or sponsored by Valve, Epic Games,
GOG, Ubisoft, Electronic Arts, Blizzard, Microsoft or any other store or publisher. Product names are
trademarks of their owners.

Game covers and icons are loaded at run time from your PC or from Steam. They are not part of this repository.
