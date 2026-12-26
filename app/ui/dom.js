/** Creates an element. Children are added as text, never as HTML. */
export function h(tag, props = {}, ...children) {
  const element = document.createElement(tag);
  for (const [name, value] of Object.entries(props)) {
    if (value === undefined || value === null || value === false) continue;
    if (name.startsWith("on")) element.addEventListener(name.slice(2), value);
    else if (name === "value" || name === "checked") element[name] = value;
    else element.setAttribute(name, value === true ? "" : value);
  }
  element.append(...children.flat().filter((child) => child !== null && child !== undefined && child !== false));
  return element;
}

const ICONS = {
  search: "M10.5 4a6.5 6.5 0 1 0 0 13 6.5 6.5 0 0 0 0-13M15.5 15.5 20 20",
  settings: "M4 7h9M17 7h3M4 17h3M11 17h9M15 4.5v5M9 14.5v5",
  refresh: "M19 8a8 8 0 1 0 1 6M20 3v5h-5",
  plus: "M12 5v14M5 12h14",
  back: "M14 6l-6 6 6 6",
  more: "M5 12h.01M12 12h.01M19 12h.01",
  lock: "M6 11h12v9H6zM8.5 11V8a3.5 3.5 0 0 1 7 0v3",
  undo: "M8 5 4 9l4 4M4 9h10a5.5 5.5 0 0 1 0 11h-3",
  save: "M12 4v11M7.5 10.5 12 15l4.5-4.5M4 16v4h16v-4",
  folder: "M3 6h6l2 2.5h10V19H3z",
  close: "M6 6l12 12M18 6 6 18",
  saves: "M4 5h7v14H4zM15 5h5v6h-5zM15 15h5v4h-5z",
  open: "M12 4a8 8 0 1 0 0 16 8 8 0 0 0 0-16M12 8v4.5M12 16h.01",
  all: "M4 4h6v6H4zM14 4h6v6h-6zM4 14h6v6H4zM14 14h6v6h-6z",
  hidden: "M4 4l16 16M9.5 5.6A10 10 0 0 1 21 12a13 13 0 0 1-2.4 3.2M6 7.6A13 13 0 0 0 3 12a10 10 0 0 0 13.5 5.4",
};

export function icon(name) {
  const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  svg.setAttribute("viewBox", "0 0 24 24");
  svg.setAttribute("aria-hidden", "true");
  const path = document.createElementNS("http://www.w3.org/2000/svg", "path");
  path.setAttribute("d", ICONS[name]);
  svg.append(path);
  return svg;
}

export const button = (label, onclick, { kind = "", icon: symbol, ...props } = {}) =>
  h("button", { type: "button", class: `button ${kind}`, onclick, ...props }, symbol && icon(symbol), h("span", {}, label));

export const iconButton = (label, symbol, onclick, props = {}) =>
  h("button", { type: "button", class: symbol === "more" ? "icon-button dots" : "icon-button", "aria-label": label, title: label, onclick, ...props }, icon(symbol));

/** Shows a dialog. `build(close)` returns its content; resolves with the value given to `close`. */
export function dialog(title, build) {
  return new Promise((resolve) => {
    let result;
    const element = h("dialog", { "aria-label": title });
    const close = (value) => {
      result = value;
      element.close();
    };
    const heading = h("h2", { tabindex: "-1" }, title);
    element.append(heading, ...build(close));
    // Start at the title, not on whichever button happens to come first.
    if (!element.querySelector("[autofocus]")) heading.setAttribute("autofocus", "");
    element.addEventListener("close", () => {
      element.remove();
      resolve(result);
    });
    element.addEventListener("mousedown", (event) => event.target === element && close());
    document.body.append(element);
    element.showModal();
  });
}

/** Opens a menu below a button. Items are `[label, action, danger?]`. */
export function menu(anchor, items) {
  document.querySelector(".menu")?.hidePopover();
  const element = h("div", { class: "menu", popover: "auto", role: "menu" });
  for (const [label, action, danger] of items.filter(Boolean)) {
    const run = () => {
      element.hidePopover();
      action();
    };
    element.append(h("button", { type: "button", role: "menuitem", class: danger && "danger", onclick: run }, label));
  }
  element.addEventListener("toggle", (event) => event.newState === "closed" && element.remove());
  element.addEventListener("keydown", (event) => {
    const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
    if (!step) return;
    event.preventDefault();
    const entries = [...element.children];
    entries.at((entries.indexOf(document.activeElement) + step) % entries.length).focus();
  });
  document.body.append(element);
  element.showPopover();
  const box = anchor.getBoundingClientRect();
  const below = box.bottom + 6 + element.offsetHeight < innerHeight;
  element.style.left = `${Math.max(8, Math.min(box.right - element.offsetWidth, innerWidth - element.offsetWidth - 8))}px`;
  element.style.top = `${below ? box.bottom + 6 : Math.max(8, box.top - 6 - element.offsetHeight)}px`;
  element.firstElementChild?.focus();
}

export function toast(message, { error = false, detail = "" } = {}) {
  const element = h("div", { class: error ? "toast error" : "toast" }, h("p", {}, message), detail && h("small", {}, detail));
  document.querySelector("#toasts").append(element);
  setTimeout(() => element.remove(), error ? 9000 : 3500);
}
