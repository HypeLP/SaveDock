// All visible text, as [English, German].
const TEXT = {
  search: ["Search games", "Spiele suchen"],
  backupAll: ["Back up all", "Alle sichern"],
  rescan: ["Scan again", "Neu suchen"],
  settings: ["Settings", "Einstellungen"],
  addGame: ["Add game", "Spiel hinzufügen"],
  filterSaves: ["With saves", "Mit Spielständen"],
  filterOpen: ["Needs backup", "Nicht gesichert"],
  filterAll: ["All", "Alle"],
  filterHidden: ["Hidden", "Ausgeblendet"],
  headOpen: ["{n} games need a backup", "{n} Spiele sind nicht gesichert"],
  headOpenOne: ["1 game needs a backup", "1 Spiel ist nicht gesichert"],
  headDone: ["Everything is backed up", "Alles ist gesichert"],
  headScan: ["Looking for your games", "Deine Spiele werden gesucht"],
  headFound: ["{n} games found", "{n} Spiele gefunden"],
  headFoundOne: ["1 game found", "1 Spiel gefunden"],
  lastBackup: ["Last backup {ago}", "Letztes Backup {ago}"],
  noBackup: ["No backups yet", "Noch keine Backups"],
  back: ["All games", "Alle Spiele"],
  status_no_saves: ["No saves on this PC", "Keine Spielstände auf diesem PC"],
  status_not_backed_up: ["Not backed up", "Noch nie gesichert"],
  status_changed: ["Changed since last backup", "Seit dem Backup geändert"],
  status_current: ["Backed up", "Gesichert"],
  status_backup_only: ["Only in your backups, not on this PC", "Nur im Backup, nicht auf diesem PC"],
  short_backup_only: ["Only in backups", "Nur im Backup"],
  short_no_saves: ["No saves", "Kein Spielstand"],
  short_not_backed_up: ["Not backed up", "Nicht gesichert"],
  short_changed: ["Changed", "Geändert"],
  short_current: ["Backed up", "Gesichert"],
  backup: ["Back up now", "Jetzt sichern"],
  undo: ["Undo last restore", "Letztes Laden rückgängig"],
  hide: ["Hide game", "Spiel ausblenden"],
  unhide: ["Show game again", "Spiel wieder einblenden"],
  cover: ["Choose cover", "Cover auswählen"],
  coverReset: ["Use default cover", "Standardcover verwenden"],
  paths: ["Edit save paths", "Speicherorte bearbeiten"],
  changedAgo: ["changed {ago}", "geändert {ago}"],
  versions: ["Saved versions", "Gesicherte Versionen"],
  noVersions: ["No versions yet. Your first backup will appear here.", "Noch keine Versionen. Dein erstes Backup erscheint hier."],
  kind_manual: ["Backup", "Backup"],
  kind_before_restore: ["Before restore", "Stand vor dem Laden"],
  kind_imported: ["Imported", "Importiert"],
  restore: ["Restore", "Laden"],
  note: ["Add note", "Notiz hinzufügen"],
  noteEdit: ["Edit note", "Notiz bearbeiten"],
  lock: ["Keep forever", "Dauerhaft behalten"],
  unlock: ["Stop keeping forever", "Nicht mehr dauerhaft behalten"],
  locked: ["Kept forever", "Bleibt dauerhaft"],
  remove: ["Delete", "Löschen"],
  more: ["More", "Mehr"],
  location: ["Save location", "Speicherort"],
  registry: ["Windows registry", "Windows-Registry"],
  reveal: ["Show in Explorer", "Im Explorer zeigen"],
  showAll: ["Show all {n}", "Alle {n} anzeigen"],
  cancel: ["Cancel", "Abbrechen"],
  save: ["Save", "Speichern"],
  files: ["{n} files", "{n} Dateien"],
  file: ["1 file", "1 Datei"],
  today: ["Today", "Heute"],
  yesterday: ["Yesterday", "Gestern"],
  restoreTitle: ["Restore this version?", "Diese Version laden?"],
  restoreBody: [
    "{game} goes back to {when}. Close the game first. SaveDock keeps the current state, so you can undo this.",
    "{game} wird auf den Stand vom {when} gesetzt. Schließe vorher das Spiel. SaveDock sichert den jetzigen Stand, du kannst es also rückgängig machen.",
  ],
  restoreWrites: ["{n} files will be written", "{n} Dateien werden geschrieben"],
  restoreWrite: ["1 file will be written", "1 Datei wird geschrieben"],
  restoreExact: [
    "Also remove {n} current files that are not part of this version",
    "Auch {n} jetzige Dateien entfernen, die nicht zu dieser Version gehören",
  ],
  restoreExactOne: [
    "Also remove 1 current file that is not part of this version",
    "Auch 1 jetzige Datei entfernen, die nicht zu dieser Version gehört",
  ],
  steamCloud: [
    "Steam Cloud may replace the restored save at the next start. If Steam asks, choose the local files.",
    "Die Steam Cloud kann den geladenen Stand beim nächsten Start ersetzen. Fragt Steam nach, wähle die lokalen Dateien.",
  ],
  xbox: [
    "Xbox saves are synced by Windows. Restoring them is not officially supported and may not work.",
    "Xbox-Spielstände werden von Windows abgeglichen. Das Laden wird nicht offiziell unterstützt und kann fehlschlagen.",
  ],
  undoTitle: ["Undo the last restore?", "Letztes Laden rückgängig machen?"],
  undoBody: [
    "{game} goes back to the state from {when}. Close the game first.",
    "{game} wird auf den Stand vom {when} zurückgesetzt. Schließe vorher das Spiel.",
  ],
  undoConfirm: ["Undo", "Rückgängig machen"],
  deleteTitle: ["Delete this version?", "Diese Version löschen?"],
  deleteBody: ["The version from {when} is deleted permanently.", "Die Version vom {when} wird endgültig gelöscht."],
  noteTitle: ["Note", "Notiz"],
  notePlaceholder: ["For example: before the final boss", "Zum Beispiel: vor dem Endboss"],
  setupTitle: ["Choose where your backups go", "Wähle einen Ort für deine Backups"],
  setupBody: [
    "Best on another drive or in a cloud folder. SaveDock creates its own folder there.",
    "Am besten auf einem anderen Laufwerk oder in einem Cloud-Ordner. SaveDock legt dort einen eigenen Ordner an.",
  ],
  choose: ["Choose folder", "Ordner auswählen"],
  importTitle: ["Backups from the old SaveDock found", "Backups vom alten SaveDock gefunden"],
  importBody: ["They can be copied. The originals stay as they are.", "Sie können übernommen werden. Die Originale bleiben erhalten."],
  import: ["Import", "Übernehmen"],
  problems: ["Some backups cannot be read", "Einige Backups sind nicht lesbar"],
  emptyFilter: ["No games here", "Hier sind keine Spiele"],
  emptySearch: ["No game matches “{query}”", "Kein Spiel passt zu „{query}“"],
  emptyOpen: ["Everything is backed up", "Alles ist gesichert"],
  destination: ["Backup folder", "Backup-Ordner"],
  noDestination: ["Not chosen yet", "Noch nicht ausgewählt"],
  change: ["Change", "Ändern"],
  open: ["Open", "Öffnen"],
  language: ["Language", "Sprache"],
  retention: ["What to keep", "Was behalten wird"],
  retentionHelp: [
    "A version stays as long as one of these rules applies. Locked versions always stay.",
    "Eine Version bleibt, solange eine dieser Regeln zutrifft. Dauerhafte Versionen bleiben immer.",
  ],
  last: ["Latest versions", "Neueste Versionen"],
  daily: ["Days with one version each", "Tage mit je einer Version"],
  weekly: ["Weeks with one version each", "Wochen mit je einer Version"],
  onlineCovers: ["Download missing covers from Steam", "Fehlende Cover von Steam laden"],
  gameName: ["Name", "Name"],
  savePaths: ["Save files and folders", "Dateien und Ordner mit Spielständen"],
  addFolder: ["Add folder", "Ordner hinzufügen"],
  addFiles: ["Add files", "Dateien hinzufügen"],
  pathsHelp: ["In addition to the locations SaveDock finds itself.", "Zusätzlich zu den Orten, die SaveDock selbst findet."],
  noPaths: ["Nothing added yet", "Noch nichts hinzugefügt"],
  working: ["Backing up {game}", "{game} wird gesichert"],
  doneCreated: ["{n} games backed up", "{n} Spiele gesichert"],
  doneCreatedOne: ["1 game backed up", "1 Spiel gesichert"],
  doneUnchanged: ["Already up to date", "Schon auf dem neuesten Stand"],
  doneFailed: ["{n} could not be backed up", "{n} nicht gesichert"],
  doneRestored: ["{game} restored", "{game} geladen"],
  doneUndone: ["Restore undone", "Laden rückgängig gemacht"],
  doneImported: ["{n} versions imported", "{n} Versionen übernommen"],
  error_io: ["A file could not be accessed.", "Auf eine Datei konnte nicht zugegriffen werden."],
  error_busy: ["Another operation is using the backup folder.", "Der Backup-Ordner wird gerade von einem anderen Vorgang benutzt."],
  error_no_saves: ["No saves were found for this game.", "Für dieses Spiel wurden keine Spielstände gefunden."],
  error_file_changing: ["The game is still writing its save. Try again in a moment.", "Das Spiel schreibt noch am Spielstand. Versuche es gleich noch einmal."],
  error_unknown_version: ["This version no longer exists.", "Diese Version gibt es nicht mehr."],
  error_nothing_to_undo: ["There is nothing to undo.", "Es gibt nichts rückgängig zu machen."],
  error_damaged: ["This backup is damaged. Nothing was changed.", "Dieses Backup ist beschädigt. Es wurde nichts geändert."],
  error_bad_path: ["This path cannot be used.", "Dieser Pfad kann nicht verwendet werden."],
  error_registry: ["The registry data cannot be used.", "Die Registry-Daten können nicht verwendet werden."],
  error_rollback_failed: ["Restoring failed, and not everything could be put back. Use “Undo last restore”.", "Das Laden ist fehlgeschlagen und nicht alles konnte zurückgesetzt werden. Nutze „Letztes Laden rückgängig“."],
  error_no_destination: ["Choose a backup folder first.", "Wähle zuerst einen Backup-Ordner."],
  error_no_name: ["Enter a name.", "Gib einen Namen ein."],
  error_bad_image: ["This image cannot be used.", "Dieses Bild kann nicht verwendet werden."],
  error_internal: ["Something went wrong.", "Etwas ist schiefgelaufen."],
};

let language = "en";

export function setLanguage(chosen) {
  language = chosen ?? (navigator.language.toLowerCase().startsWith("de") ? "de" : "en");
  document.documentElement.lang = language;
}

export const currentLanguage = () => language;

export function t(key, values = {}) {
  const text = TEXT[key]?.[language === "de" ? 1 : 0] ?? key;
  return text.replace(/\{(\w+)\}/g, (_, name) => values[name] ?? "");
}

/** Picks the singular text for one item. */
export const count = (n, one, many) => (n === 1 ? t(one) : t(many, { n: number(n) }));

export const number = (n) => n.toLocaleString(language);

export function size(bytes) {
  const units = ["B", "KB", "MB", "GB"];
  let unit = 0;
  while (bytes >= 1024 && unit < units.length - 1) {
    bytes /= 1024;
    unit++;
  }
  return `${bytes.toLocaleString(language, { maximumFractionDigits: unit && bytes < 100 ? 1 : 0 })} ${units[unit]}`;
}

export const time = (date) => new Date(date).toLocaleTimeString(language, { hour: "2-digit", minute: "2-digit" });

export const dateTime = (date) =>
  new Date(date).toLocaleString(language, { dateStyle: "medium", timeStyle: "short" });

export function day(date) {
  const start = (value) => new Date(value).setHours(0, 0, 0, 0);
  const days = Math.round((start(Date.now()) - start(date)) / 86_400_000);
  if (days === 0) return t("today");
  if (days === 1) return t("yesterday");
  return new Date(date).toLocaleDateString(language, { weekday: "long", day: "numeric", month: "long", year: "numeric" });
}

export function ago(date) {
  const seconds = (new Date(date) - Date.now()) / 1000;
  const format = new Intl.RelativeTimeFormat(language, { numeric: "auto" });
  for (const [unit, length] of [["year", 31_536_000], ["month", 2_592_000], ["day", 86_400], ["hour", 3600], ["minute", 60]]) {
    if (Math.abs(seconds) >= length) return format.format(Math.round(seconds / length), unit);
  }
  return format.format(0, "minute");
}
