import { button, dialog, h, icon, iconButton, menu, toast } from "./dom.js";
import { ago, count, currentLanguage, dateTime, day, number, setLanguage, size, t, time } from "./text.js";

const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

const STORES = {
  steam: "Steam", epic: "Epic Games", gog: "GOG", ubisoft: "Ubisoft", ea: "EA", battlenet: "Battle.net", xbox: "Xbox",
};

let data = { settings: {}, games: [], problems: [], oldBackups: false, scanned: null };
let filter = "saves";
let query = "";
let selected = null;
let scanning = false;
let busy = false;
/** Part of the image address, so a changed cover is not taken from the browser cache. */
let coverVersion = Date.now();
let gridScroll = 0;
/** Image addresses that failed, so rendering again does not flicker. */
const missing = new Set();

const side = document.querySelector("#side");
const bar = document.querySelector("#bar");
const view = document.querySelector("#view");
const activity = document.querySelector("#activity");

// ---- Talking to the core -------------------------------------------------

function showError(error) {
  toast(t(`error_${error?.code ?? "internal"}`), { error: true, detail: error?.detail ?? String(error) });
}

/** Runs one change at a time and refreshes the view afterwards. Returns undefined on an error. */
async function run(message, command, args) {
  if (busy) return undefined;
  busy = true;
  showActivity(message);
  render();
  try {
    return (await invoke(command, args)) ?? true;
  } catch (error) {
    showError(error);
    return undefined;
  } finally {
    busy = false;
    showActivity();
    await refresh();
  }
}

async function refresh() {
  try {
    data = await invoke("overview");
  } catch (error) {
    showError(error);
  }
  setLanguage(data.settings.language);
  render();
}

async function scan() {
  if (scanning) return;
  scanning = true;
  render();
  try {
    data = await invoke("scan");
  } catch (error) {
    showError(error);
  }
  scanning = false;
  // The scan may have linked a game to its cover.
  missing.clear();
  render();
}

function showActivity(message, share) {
  activity.hidden = !message;
  if (message) {
    const progress = h("progress", share === undefined ? {} : { value: share, max: 1 });
    activity.replaceChildren(h("span", {}, message), progress);
  }
}

listen("progress", ({ payload }) => {
  if (busy) showActivity(t("working", { game: payload.game }), payload.total > 1 ? payload.done / payload.total : undefined);
});

// ---- Actions -------------------------------------------------------------

async function backup(name = null) {
  if (!data.settings.destination && !(await chooseDestination())) return;
  const report = await run(t("backupAll"), "backup", { name });
  if (!report) return;
  if (report.created) toast(count(report.created, "doneCreatedOne", "doneCreated"));
  else if (!report.failed.length) toast(t("doneUnchanged"));
  if (report.failed.length) {
    const detail = report.failed.map(({ game, error }) => `${game}: ${t(`error_${error.code}`)}`).join("\n");
    toast(t("doneFailed", { n: number(report.failed.length) }), { error: true, detail });
  }
}

async function chooseDestination() {
  try {
    const picked = await invoke("pick_destination");
    if (picked) await scan();
    return picked;
  } catch (error) {
    showError(error);
    return false;
  }
}

async function restore(game, version) {
  let plan;
  try {
    plan = await invoke("plan", { name: game.name, id: version.id });
  } catch (error) {
    return showError(error);
  }
  const exact = h("input", { type: "checkbox" });
  const answer = await dialog(t("restoreTitle"), (close) => [
    h("p", {}, t("restoreBody", { game: game.name, when: dateTime(version.created) })),
    h("details", {},
      h("summary", {}, count(plan.write.length, "restoreWrite", "restoreWrites")),
      h("ul", { class: "path-list" }, plan.write.map((path) => h("li", {}, path)))),
    plan.extra.length > 0 && h("label", { class: "check" }, h("span", {}, count(plan.extra.length, "restoreExactOne", "restoreExact")), exact),
    game.stores.includes("steam") && h("p", { class: "hint" }, t("steamCloud")),
    game.stores.includes("xbox") && h("p", { class: "hint" }, t("xbox")),
    actions(close, t("restore"), () => close("yes")),
  ].filter(Boolean));
  if (answer !== "yes") return;
  const done = await run(t("restore"), "restore", { name: game.name, id: version.id, exact: exact.checked });
  if (done) toast(t("doneRestored", { game: game.name }));
}

async function undo(game, version) {
  const body = t("undoBody", { game: game.name, when: dateTime(version.created) });
  if ((await confirm(t("undoTitle"), body, t("undoConfirm"))) && (await run(t("undo"), "undo", { name: game.name }))) {
    toast(t("doneUndone"));
  }
}

async function removeVersion(game, version) {
  const body = t("deleteBody", { when: dateTime(version.created) });
  if (await confirm(t("deleteTitle"), body, t("remove"), true)) {
    await run(t("remove"), "delete_version", { name: game.name, id: version.id });
  }
}

async function editNote(game, version) {
  const input = h("input", { type: "text", value: version.note, placeholder: t("notePlaceholder"), maxlength: 200, autofocus: true, "aria-label": t("noteTitle") });
  const answer = await dialog(t("noteTitle"), (close) => [
    form(() => close("yes"), input, actions(close, t("save"))),
  ]);
  if (answer) await run(t("save"), "annotate", { name: game.name, id: version.id, note: input.value.trim() });
}

async function importOld() {
  const report = await run(t("import"), "import_old");
  if (!report) return;
  missing.clear();
  render();
  toast(t("doneImported", { n: number(report.imported) }));
  if (report.problems.length) toast(t("problems"), { error: true, detail: report.problems.join("\n") });
}

async function pickCover(game, reset) {
  try {
    if (reset) await invoke("reset_cover", { name: game.name });
    else if (!(await invoke("pick_cover", { name: game.name }))) return;
    coverVersion++;
    await refresh();
  } catch (error) {
    showError(error);
  }
}

async function editCustomGame(game) {
  let paths = [...(game?.customPaths ?? [])];
  const name = h("input", { type: "text", value: game?.name ?? "", required: true, maxlength: 120, autofocus: true });
  const list = h("ul", { class: "path-list editable" });
  const show = () =>
    list.replaceChildren(...(paths.length ? paths.map((path) => h("li", {}, h("span", {}, path),
      iconButton(t("remove"), "close", () => {
        paths = paths.filter((known) => known !== path);
        show();
      }))) : [h("li", { class: "muted" }, t("noPaths"))]));
  const add = async (command) => {
    try {
      paths = [...new Set([...paths, ...[(await invoke(command)) ?? []].flat()])];
      show();
    } catch (error) {
      showError(error);
    }
  };
  show();
  const answer = await dialog(game ? t("paths") : t("addGame"), (close) => [
    form(() => close("yes"),
      !game && h("label", { class: "field" }, h("span", {}, t("gameName")), name),
      h("div", { class: "field" }, h("span", {}, t("savePaths")), game && h("small", {}, t("pathsHelp")), list,
        h("div", { class: "row" },
          button(t("addFolder"), () => add("pick_folder")), button(t("addFiles"), () => add("pick_files")))),
      actions(close, t("save"))),
  ]);
  if (!answer || (!game && !paths.length)) return;
  const saved = await run(t("save"), "save_custom_game", { name: name.value, paths });
  if (saved && !game) open(name.value.trim());
}

async function showSettings() {
  const { settings } = data;
  const amount = (key, min, max) => {
    const input = h("input", { type: "number", min, max, required: true, value: settings.retention[key] });
    return { key, input, row: h("label", { class: "amount" }, h("span", {}, t(key)), input) };
  };
  const amounts = [amount("last", 1, 999), amount("daily", 0, 365), amount("weekly", 0, 520)];
  const languages = h("select", {}, h("option", { value: "de" }, "Deutsch"), h("option", { value: "en" }, "English"));
  languages.value = currentLanguage();
  const covers = h("input", { type: "checkbox", checked: settings.onlineCovers });

  const answer = await dialog(t("settings"), (close) => [
    form(() => close("save"),
      h("div", { class: "field" }, h("span", {}, t("destination")),
        h("p", { class: "path" }, settings.destination ?? t("noDestination")),
        h("div", { class: "row" },
          button(t(settings.destination ? "change" : "choose"), () => close("destination")),
          settings.destination && button(t("open"), () => invoke("open_backups").catch(showError)))),
      h("fieldset", {}, h("legend", {}, t("retention")), h("small", {}, t("retentionHelp")), amounts.map(({ row }) => row)),
      h("label", { class: "check" }, h("span", {}, t("onlineCovers")), covers),
      h("label", { class: "field" }, h("span", {}, t("language")), languages),
      actions(close, t("save"))),
  ]);
  if (answer === "destination") await chooseDestination();
  if (answer !== "save") return;
  const retention = Object.fromEntries(amounts.map(({ key, input }) => [key, input.valueAsNumber]));
  await run(t("save"), "update_settings", { change: { language: languages.value, retention, onlineCovers: covers.checked } });
  if (covers.checked !== settings.onlineCovers) {
    coverVersion++;
    render();
  }
}

const form = (onsubmit, ...children) =>
  h("form", { onsubmit: (event) => (event.preventDefault(), onsubmit()) }, ...children);

/** Without an action the main button submits the surrounding form. */
const actions = (close, label, action, danger) =>
  h("div", { class: "actions" }, button(t("cancel"), () => close()),
    button(label, action, { kind: danger ? "danger" : "primary", type: action ? "button" : "submit" }));

const confirm = (title, body, label, danger) =>
  dialog(title, (close) => [h("p", {}, body), actions(close, label, () => close(true), danger)]);

// ---- Views ---------------------------------------------------------------

const cardOf = (name) => [...view.querySelectorAll(".card")].find((card) => card.dataset.game === name);

/** Changes the page while the cover moves from its old to its new place. */
function moveCover(from, change, to) {
  if (matchMedia("(prefers-reduced-motion: reduce)").matches) return change();
  const mark = (element, name) => element && (element.style.viewTransitionName = name);
  const start = from();
  mark(start, "cover");
  let end;
  const transition = document.startViewTransition(() => {
    mark(start, "");
    change();
    end = to();
    mark(end, "cover");
  });
  transition.finished.finally(() => mark(end, ""));
}

function open(name) {
  if (selected === null) gridScroll = scrollY;
  moveCover(() => cardOf(name)?.querySelector(".cover"), () => {
    selected = name;
    render();
    scrollTo(0, 0);
  }, () => view.querySelector(".hero .cover"));
}

function closeGame() {
  const name = selected;
  moveCover(() => view.querySelector(".hero .cover"), () => {
    selected = null;
    render();
    scrollTo(0, gridScroll);
    cardOf(name)?.querySelector("button").focus({ preventScroll: true });
  }, () => cardOf(name)?.querySelector(".cover"));
}

function render() {
  const game = data.games.find((entry) => entry.name.toLowerCase() === selected?.toLowerCase());
  if (selected !== null && !game && !busy && !scanning) selected = null;
  document.body.classList.toggle("in-game", Boolean(game));
  renderSide();
  renderBar();
  if (game) renderGame(game);
  else renderGrid();
}

const search = h("input", {
  type: "search",
  oninput: () => {
    query = search.value.trim();
    if (selected !== null) closeGame();
    else (renderSide(), renderGrid());
  },
});
const searchBox = h("label", { class: "search" }, icon("search"), search);

function renderBar() {
  search.placeholder = t("search");
  search.setAttribute("aria-label", t("search"));
  if (!searchBox.isConnected) {
    bar.append(searchBox, h("div", { class: "tools" }));
  }
  const unsaved = data.games.some((game) => !game.hidden && game.status !== "no_saves");
  bar.querySelector(".tools").replaceChildren(
    // A game's page has its own backup button.
    ...(document.body.classList.contains("in-game") ? []
      : [button(t("backupAll"), () => backup(), { kind: "primary", icon: "save", disabled: busy || !unsaved })]));
}

const FILTERS = {
  saves: ["filterSaves", (game) => !game.hidden && (game.status !== "no_saves" || game.versions.length > 0)],
  open: ["filterOpen", (game) => !game.hidden && ["not_backed_up", "changed"].includes(game.status)],
  all: ["filterAll", (game) => !game.hidden],
  hidden: ["filterHidden", (game) => game.hidden],
};

const gamesIn = (key) => data.games.filter(FILTERS[key][1]);

function navItem(label, symbol, onclick, { number: amount, open: urgent, ...props } = {}) {
  return h("button", { type: "button", "aria-label": label, title: label, onclick, ...props },
    icon(symbol), h("span", { class: "label" }, label),
    amount !== undefined && h("span", { class: urgent ? "number open" : "number" }, number(amount)));
}

function renderSide() {
  if (filter === "hidden" && !gamesIn("hidden").length) filter = "saves";
  const show = (key) => {
    filter = key;
    query = search.value = "";
    selected = null;
    render();
    scrollTo(0, 0);
  };
  const filters = Object.entries(FILTERS)
    .map(([key, [label]]) => [key, label, gamesIn(key).length])
    .filter(([key, , amount]) => key !== "hidden" || amount)
    .map(([key, label, amount]) => navItem(t(label), key, () => show(key), {
      number: amount, open: key === "open" && amount > 0, "aria-pressed": String(key === filter && !query),
    }));
  side.replaceChildren(
    h("strong", { class: "brand" }, h("img", { src: "logo.png", alt: "" }), h("span", {}, "SaveDock")),
    h("nav", { class: "nav tabs" }, filters),
    h("div", { class: "nav" },
      navItem(t("addGame"), "plus", () => editCustomGame(), { disabled: busy }),
      navItem(t("rescan"), "refresh", scan, { disabled: scanning || busy, class: scanning && "spinning" }),
      navItem(t("settings"), "settings", showSettings, { disabled: busy })));
}

/** Says first what the user needs to know: is everything safe? */
function headline(games) {
  if (!data.scanned) return h("div", { class: "headline" }, h("h1", {}, t("headScan")));
  const open = gamesIn("open").length;
  const title = query ? count(games.length, "headFoundOne", "headFound")
    : filter === "all" || filter === "hidden" ? t(FILTERS[filter][0])
    : open ? count(open, "headOpenOne", "headOpen")
    : gamesIn("saves").length ? t("headDone") : t(FILTERS[filter][0]);
  const last = data.games.flatMap((game) => game.versions).filter((version) => version.kind !== "before_restore")
    .reduce((latest, version) => Math.max(latest, new Date(version.created)), 0);
  return h("div", { class: "headline" }, h("h1", {}, title),
    h("p", {}, last ? t("lastBackup", { ago: ago(last) }) : t("noBackup")));
}

function renderGrid() {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  const matches = (game) => {
    const text = `${game.name} ${game.stores.map((store) => STORES[store]).join(" ")}`.toLowerCase();
    return words.every((word) => text.includes(word));
  };
  // A search covers all games, whichever tab is open.
  const games = words.length ? data.games.filter(matches) : gamesIn(filter);
  const empty = words.length ? t("emptySearch", { query })
    : t(filter === "open" ? "emptyOpen" : "emptyFilter");
  view.replaceChildren(
    ...notices(),
    headline(games),
    games.length ? h("div", { class: "grid" }, games.map(card))
      : data.scanned ? h("p", { class: "empty" }, empty)
      : h("div", { class: "grid", "aria-hidden": "true" }, Array.from({ length: 12 }, () => h("div", { class: "skeleton" }))));
}

function notices() {
  const result = [];
  if (!data.settings.destination && data.scanned) {
    result.push(notice(t("setupTitle"), t("setupBody"), button(t("choose"), chooseDestination, { kind: "primary", icon: "folder" })));
  }
  if (data.oldBackups) {
    result.push(notice(t("importTitle"), t("importBody"), button(t("import"), importOld, { kind: "primary", disabled: busy })));
  }
  if (data.problems.length) result.push(notice(t("problems"), data.problems.join("\n")));
  return result;
}

const notice = (title, body, action) =>
  h("section", { class: "notice" }, h("div", {}, h("h2", {}, title), h("p", {}, body)), action);

/** A game without saves here may still have versions to restore. */
const stateOf = (game) => (game.status === "no_saves" && game.versions.length ? "backup_only" : game.status);

function card(game) {
  const state = stateOf(game);
  const label = `${game.name}, ${t(`status_${state}`)}`;
  return h("article", { class: `card ${state}`, "data-game": game.name },
    h("button", { type: "button", class: "card-open", "aria-label": label, onclick: () => open(game.name) },
      cover(game),
      h("span", { class: "card-name" }, game.name),
      h("span", { class: `state ${state}` }, t(`short_${state}`))),
    ["not_backed_up", "changed"].includes(state) &&
      h("button", { type: "button", class: "quick", title: t("backup"), "aria-label": `${t("backup")}: ${game.name}`, disabled: busy, onclick: () => backup(game.name) }, icon("save")));
}

/** Tries the cover, then the program icon, then falls back to the initials. */
function cover(game) {
  const frame = h("span", { class: "cover" });
  // Without a picture, the name decides the colour.
  frame.style.setProperty("--hue", [...game.name].reduce((sum, letter) => (sum * 31 + letter.codePointAt(0)) % 360, 7));
  const address = (kind) => `http://cover.localhost/${kind}/${encodeURIComponent(game.name)}?v=${coverVersion}`;
  const initials = () => {
    const words = game.name.match(/[\p{L}\p{N}]+/gu) ?? ["?"];
    frame.replaceChildren(h("span", { class: "initials" }, words.slice(0, 2).map((word) => [...word][0]).join("").toUpperCase()));
    frame.classList.remove("with-icon");
  };
  const show = (kind) => {
    const url = address(kind);
    const failed = () => {
      missing.add(url);
      kind === "cover" ? show("icon") : initials();
    };
    if (missing.has(url)) return failed();
    frame.classList.toggle("with-icon", kind === "icon");
    frame.replaceChildren(h("img", { src: url, alt: "", loading: "lazy", draggable: "false", onerror: failed }));
  };
  show("cover");
  return frame;
}

function renderGame(game) {
  const latest = game.versions[0];
  const canUndo = latest?.kind === "before_restore";
  const facts = [
    game.stores.map((store) => STORES[store]).join(", "),
    game.files > 0 && `${count(game.files, "file", "files")}, ${size(game.size)}`,
    game.played && t("changedAgo", { ago: ago(game.played) }),
  ].filter(Boolean);
  const more = iconButton(t("more"), "more", () =>
    menu(more, [
      [t("paths"), () => editCustomGame(game)],
      [t("cover"), () => pickCover(game)],
      Object.keys(data.settings.covers).some((name) => name.toLowerCase() === game.name.toLowerCase()) &&
        [t("coverReset"), () => pickCover(game, true)],
      [t(game.hidden ? "unhide" : "hide"), () => run(t("save"), "hide_game", { name: game.name, hidden: !game.hidden })],
    ]));

  const saves = h("section", { class: "panel" });
  view.replaceChildren(
    h("div", { class: "backdrop", "aria-hidden": "true" }, cover(game)),
    button(t("back"), closeGame, { kind: "quiet", icon: "back" }),
    h("div", { class: "hero" },
      cover(game),
      h("div", {},
        h("h1", {}, game.name),
        h("p", { class: `state ${stateOf(game)}` }, t(`status_${stateOf(game)}`)),
        facts.length > 0 && h("p", { class: "facts" }, facts.join(" · ")),
        h("div", { class: "row" },
          button(t("backup"), () => backup(game.name), { kind: "primary", icon: "save", disabled: busy || game.status === "no_saves" }),
          canUndo && button(t("undo"), () => undo(game, latest), { icon: "undo", disabled: busy }),
          more))),
    h("section", { class: "panel" }, h("h2", {}, t("versions")), timeline(game)),
    saves);
  if (game.files || game.registry) showSaves(game, saves);
}

function timeline(game) {
  if (!game.versions.length) return h("p", { class: "muted" }, t("noVersions"));
  const days = Map.groupBy(game.versions, (version) => day(version.created));
  return h("div", { class: "timeline" }, [...days].map(([name, versions]) =>
    h("section", {}, h("h3", {}, name), h("ol", {}, versions.map((version) => versionRow(game, version))))));
}

function versionRow(game, version) {
  const more = iconButton(t("more"), "more", () =>
    menu(more, [
      [t(version.note ? "noteEdit" : "note"), () => editNote(game, version)],
      [t(version.locked ? "unlock" : "lock"),
        () => run(t("save"), "annotate", { name: game.name, id: version.id, locked: !version.locked })],
      [t("remove"), () => removeVersion(game, version), true],
    ]), { disabled: busy });
  const kind = t(`kind_${version.kind}`);
  return h("li", { class: `version ${version.kind}` },
    h("time", { datetime: version.created }, time(version.created)),
    h("div", { class: "version-text" },
      h("strong", {}, version.note || kind,
        version.locked && h("span", { class: "locked", title: t("locked") }, icon("lock"), h("span", { class: "sr" }, t("locked")))),
      h("small", {}, [version.note && kind, count(version.files, "file", "files"), size(version.size)].filter(Boolean).join(" · "))),
    button(t("restore"), () => restore(game, version), { disabled: busy }),
    more);
}

async function showSaves(game, section) {
  let saves;
  try {
    saves = await invoke("game_files", { name: game.name });
  } catch (error) {
    return showError(error);
  }
  const LIMIT = 8;
  const list = h("ul", { class: "path-list" });
  const fill = (files) => {
    const rows = files.map((file) => h("li", {},
      h("button", { type: "button", title: t("reveal"), onclick: () => invoke("reveal_save", { name: game.name, path: file.path }).catch(showError) }, file.path),
      h("small", {}, size(file.size))));
    rows.push(...saves.registry.map((key) => h("li", { title: t("registry") }, h("span", {}, key), h("small", {}, "Registry"))));
    list.replaceChildren(...rows);
  };
  fill(saves.files.slice(0, LIMIT));
  const all = saves.files.length > LIMIT &&
    button(t("showAll", { n: number(saves.files.length) }), () => (fill(saves.files), all.remove()), { kind: "quiet" });
  section.replaceChildren(h("h2", {}, t("location")), list, all || "");
}

document.addEventListener("keydown", (event) => {
  if (event.key === "f" && event.ctrlKey) {
    event.preventDefault();
    search.focus();
  } else if (event.key === "Escape" && selected !== null && !document.querySelector("dialog, .menu")) {
    closeGame();
  }
});
document.addEventListener("contextmenu", (event) => !event.target.closest("input, .path") && event.preventDefault());

setLanguage();
render();
await refresh();
await scan();
