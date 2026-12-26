// Demo replacement for the Tauri bridge, used only by scripts/screenshots.mjs.
// It answers the commands of the real interface with invented sample data.
// The shapes follow app/src/state.rs, commands.rs and settings.rs.
(() => {
  "use strict";

  // A fixed "now" keeps dates, "Today" and "3 days ago" the same on every run.
  const RealDate = Date;
  const NOW = new RealDate(2026, 11, 20, 18, 30).getTime();
  window.Date = class extends RealDate {
    constructor(...args) {
      if (args.length) super(...args);
      else super(NOW);
    }
    static now() {
      return NOW;
    }
  };

  // The second script tag attribute is only set when the demo is just served, not captured.
  // A normal browser cannot resolve cover.localhost to this server, so the address is rewritten.
  if (document.currentScript?.hasAttribute("data-local-covers")) {
    const setAttribute = Element.prototype.setAttribute;
    Element.prototype.setAttribute = function (name, value) {
      const local = name === "src" ? String(value).replace("http://cover.localhost/", "/__demo/") : value;
      setAttribute.call(this, name, local);
    };
  }

  const DESTINATION = "D:\\SaveDock Backups";
  const HOME = "C:\\Users\\Player";

  /** A local time in December 2026, so it reads the same in every time zone. */
  const at = (day, hour, minute, month = 11) => new RealDate(2026, month, day, hour, minute).toISOString();
  const KB = 1024;
  const MB = 1024 * KB;

  let serial = 0;
  const version = (created, files, size, { kind = "manual", note = "", locked = false } = {}) => ({
    id: `demo-${++serial}`, created, kind, note, locked, files, size,
  });

  const game = (name, status, stores, files, size, played, versions = [], extra = {}) => ({
    name, status, stores, files, registry: 0, size, played, hidden: false, customPaths: [], versions, ...extra,
  });

  /** A short history ending at the given time. */
  const history = (files, size, ...times) => times.map((created, index) => version(created, files, size - index * 37 * KB));

  const games = [
    game("Emberwake Vale", "changed", ["steam"], 6, 18.4 * MB, at(20, 17, 52), [
      version(at(20, 16, 5), 6, 18.2 * MB, { kind: "before_restore" }),
      version(at(20, 14, 31), 6, 18.1 * MB, { note: "Before the Cinder Warden", locked: true }),
      version(at(19, 22, 48), 6, 17.9 * MB, { note: "All five shrines lit" }),
      version(at(19, 19, 10), 6, 17.6 * MB),
      version(at(17, 21, 15), 5, 15.2 * MB),
      version(at(13, 20, 2), 5, 12.9 * MB, { note: "Chapter 2 finished" }),
      version(at(28, 18, 40, 10), 4, 9.6 * MB, { kind: "imported" }),
    ]),
    game("Tidebound Cartographer", "current", ["gog"], 12, 4.1 * MB, at(19, 21, 4), history(12, 4.1 * MB, at(19, 21, 30), at(14, 18, 2))),
    game("Orrery of Nine", "current", ["steam"], 3, 880 * KB, at(18, 23, 11), history(3, 880 * KB, at(18, 23, 20))),
    game("Paper Lantern Courier", "not_backed_up", ["epic"], 4, 2.3 * MB, at(20, 11, 40)),
    game("Glacier Signal", "changed", ["steam"], 9, 46.7 * MB, at(20, 13, 5), history(9, 45.9 * MB, at(16, 20, 45))),
    game("Moss & Mortar", "current", ["gog"], 7, 11.8 * MB, at(15, 19, 27), history(7, 11.8 * MB, at(15, 19, 40))),
    game("Neon Ferryman", "current", ["steam"], 2, 412 * KB, at(12, 22, 8), history(2, 412 * KB, at(12, 22, 15))),
    game("Salt Road Almanac", "current", ["ubisoft"], 5, 6.4 * MB, at(11, 17, 33), history(5, 6.4 * MB, at(11, 18, 0))),
    game("Quiet Orbit Station", "not_backed_up", ["xbox"], 8, 31.2 * MB, at(18, 20, 16)),
    game("Hollow Kite", "current", ["ea"], 3, 1.7 * MB, at(9, 16, 50), history(3, 1.7 * MB, at(9, 17, 2))),
    game("Clockwork Orchard", "changed", ["battlenet"], 14, 8.9 * MB, at(19, 23, 40), history(14, 8.7 * MB, at(10, 21, 12))),
    game("Driftglass", "not_backed_up", ["steam"], 1, 96 * KB, at(17, 14, 22)),
    game("Beneath the Amber Reef", "current", ["epic"], 6, 22.5 * MB, at(7, 20, 9), history(6, 22.5 * MB, at(7, 20, 30))),
    game("Starling Keep", "no_saves", [], 0, 0, null, history(5, 5.2 * MB, at(3, 18, 44, 10), at(1, 20, 10, 10))),
    game("Rust Meadow Rally", "changed", ["steam"], 4, 3.6 * MB, at(20, 9, 15), history(4, 3.5 * MB, at(13, 15, 5))),
    game("Umbral Stitch", "not_backed_up", [], 2, 540 * KB, at(16, 12, 30), [], { customPaths: [`${HOME}\\Documents\\Umbral Stitch`] }),
    game("Lumen Drift", "no_saves", ["gog"], 0, 0, null),
  ].sort((a, b) => a.name.toLowerCase().localeCompare(b.name.toLowerCase()));

  const settings = {
    destination: DESTINATION,
    language: "en",
    retention: { last: 10, daily: 7, weekly: 4 },
    onlineCovers: true,
    customGames: [{ name: "Umbral Stitch", paths: [`${HOME}\\Documents\\Umbral Stitch`] }],
    hidden: [],
    covers: {},
  };

  const overview = () => structuredClone({ settings, games, problems: [], oldBackups: false, scanned: at(20, 18, 28) });

  const SAVE_ROOT = `${HOME}\\AppData\\LocalLow\\Emberwake Vale`;
  const saveFile = (path, size, modified) => ({ path: `${SAVE_ROOT}\\${path}`, size: Math.round(size), modified });
  const emberwake = [
    saveFile("profile.dat", 14 * KB, at(20, 17, 52)),
    saveFile("slots\\slot_1.sav", 6.8 * MB, at(20, 17, 52)),
    saveFile("slots\\slot_2.sav", 5.9 * MB, at(19, 22, 40)),
    saveFile("slots\\autosave.sav", 5.6 * MB, at(20, 17, 50)),
    saveFile("world\\map_state.bin", 96 * KB, at(20, 17, 49)),
    saveFile("settings.ini", 3 * KB, at(13, 19, 55)),
  ];

  const answers = {
    overview,
    scan: overview,
    game_files: ({ name }) => ({ files: name === "Emberwake Vale" ? structuredClone(emberwake) : [], registry: [] }),
    plan: () => ({
      write: emberwake.map((file) => file.path),
      extra: [`${SAVE_ROOT}\\slots\\slot_3.sav`],
    }),
  };

  window.__TAURI__ = {
    core: { invoke: async (command, args = {}) => answers[command]?.(args) ?? null },
    event: { listen: async () => () => {} },
  };
})();
