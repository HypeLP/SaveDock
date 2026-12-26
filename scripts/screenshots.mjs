// Takes the README screenshots from the real interface in app/ui, filled with invented sample data.
//
//   node scripts/screenshots.mjs            regenerate docs/screenshots
//   node scripts/screenshots.mjs --serve    only serve the demo, to look at it in a browser
//
// Needs Node 22+ and Microsoft Edge or Google Chrome. Set BROWSER to use another executable.

import { spawn } from "node:child_process";
import { existsSync } from "node:fs";
import { mkdir, mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { cover } from "./screenshots-covers.mjs";

const ROOT = fileURLToPath(new URL("../", import.meta.url));
const OUTPUT = join(ROOT, "docs", "screenshots");
const WIDTH = 1280;
const HEIGHT = 800;
const SCALE = 1.5;
const TIMEOUT = 20_000;

const FILES = {
  "/": ["app/ui/index.html", "text/html"],
  "/main.js": ["app/ui/main.js", "text/javascript"],
  "/dom.js": ["app/ui/dom.js", "text/javascript"],
  "/text.js": ["app/ui/text.js", "text/javascript"],
  "/style.css": ["app/ui/style.css", "text/css"],
  "/logo.png": ["app/ui/logo.png", "image/png"],
  "/__demo/bridge.js": ["docs/demo/bridge.js", "text/javascript"],
};

/** Serves app/ui unchanged, except that index.html loads the demo bridge before main.js. */
async function serve(localCovers) {
  const server = createServer(async (request, response) => {
    const send = (status, type, body) => {
      response.writeHead(status, { "Content-Type": type, "Cache-Control": "no-store" });
      response.end(body);
    };
    try {
      const { pathname } = new URL(request.url, "http://localhost");
      const image = /^(?:\/__demo)?\/(cover|icon)\/([^/]+)$/.exec(pathname);
      if (image) {
        const svg = image[1] === "cover" && cover(decodeURIComponent(image[2]));
        return svg ? send(200, "image/svg+xml", svg) : send(404, "text/plain", "");
      }
      if (pathname === "/favicon.ico") return send(204, "image/x-icon", "");
      const entry = FILES[pathname];
      if (!entry) return send(404, "text/plain", "Not found");
      const [file, type] = entry;
      let body = await readFile(join(ROOT, file));
      if (pathname === "/") {
        const html = body.toString("utf8");
        const main = '<script type="module" src="main.js"></script>';
        if (!html.includes(main)) throw new Error(`app/ui/index.html no longer contains ${main}`);
        const flag = localCovers ? " data-local-covers" : "";
        body = html.replace(main, `<script src="/__demo/bridge.js"${flag}></script>\n    ${main}`);
      }
      send(200, `${type}${type.startsWith("text") ? "; charset=utf-8" : ""}`, body);
    } catch (error) {
      console.error(error.message);
      send(500, "text/plain", error.message);
    }
  });
  await new Promise((resolve, reject) => server.once("error", reject).listen(0, "127.0.0.1", resolve));
  return server;
}

function findBrowser() {
  if (process.env.BROWSER) {
    if (existsSync(process.env.BROWSER)) return process.env.BROWSER;
    throw new Error("BROWSER is set, but that file does not exist.");
  }
  const roots = [process.env["ProgramFiles(x86)"], process.env.ProgramFiles, process.env.LOCALAPPDATA].filter(Boolean);
  const programs = [["Microsoft", "Edge", "Application", "msedge.exe"], ["Google", "Chrome", "Application", "chrome.exe"]];
  const found = programs.flatMap((parts) => roots.map((root) => join(root, ...parts))).find(existsSync);
  if (!found) throw new Error("No browser found. Install Microsoft Edge or Google Chrome, or set BROWSER.");
  return found;
}

/** Starts a headless browser with its own profile and connects to its DevTools protocol. */
async function launch(port) {
  const executable = findBrowser();
  const profile = await mkdtemp(join(tmpdir(), "savedock-screenshots-"));
  const child = spawn(executable, [
    "--headless=new", "--remote-debugging-port=0", `--user-data-dir=${profile}`,
    `--host-resolver-rules=MAP cover.localhost:80 127.0.0.1:${port}`,
    "--force-prefers-reduced-motion", "--hide-scrollbars", "--lang=en-US", "--force-color-profile=srgb",
    "--no-first-run", "--no-default-browser-check", "--disable-extensions", "--disable-sync",
    "--disable-background-networking", "--disable-component-update", "--disable-features=msImplicitSignin",
    "about:blank",
  ], { stdio: ["ignore", "ignore", "pipe"] });
  const exited = new Promise((resolve) => child.once("exit", resolve).once("error", resolve));
  let socket;

  const close = async () => {
    try {
      if (socket?.readyState === WebSocket.OPEN) socket.send(JSON.stringify({ id: 0, method: "Browser.close" }));
      else child.kill();
      const timer = setTimeout(() => child.kill(), 5000);
      await exited;
      clearTimeout(timer);
      socket?.close();
    } finally {
      // Helper processes of the browser can hold files for a moment.
      await rm(profile, { recursive: true, force: true, maxRetries: 20, retryDelay: 250 });
    }
  };

  try {
    const address = await new Promise((resolve, reject) => {
      const timer = setTimeout(() => reject(new Error("The browser did not start in time.")), TIMEOUT);
      let log = "";
      child.stderr.on("data", (chunk) => {
        log += chunk;
        const match = /DevTools listening on (ws:\/\/\S+)/.exec(log);
        if (match) (clearTimeout(timer), resolve(match[1]));
      });
      exited.then(() => (clearTimeout(timer), reject(new Error("The browser closed during startup."))));
    });

    socket = new WebSocket(address);
    await new Promise((resolve, reject) => {
      socket.addEventListener("open", resolve, { once: true });
      socket.addEventListener("error", () => reject(new Error("Cannot connect to the browser.")), { once: true });
    });
  } catch (error) {
    await close();
    throw error;
  }

  let next = 0;
  const waiting = new Map();
  const problems = [];
  socket.addEventListener("message", ({ data }) => {
    const message = JSON.parse(data);
    if (message.method === "Runtime.exceptionThrown") {
      const { exception, text } = message.params.exceptionDetails;
      problems.push(exception?.description ?? text);
    }
    const pending = waiting.get(message.id);
    if (!pending) return;
    waiting.delete(message.id);
    if (message.error) pending.reject(new Error(`${pending.method}: ${message.error.message}`));
    else pending.resolve(message.result);
  });
  const send = (method, params = {}, sessionId) =>
    new Promise((resolve, reject) => {
      const id = ++next;
      waiting.set(id, { resolve, reject, method });
      socket.send(JSON.stringify({ id, method, params, sessionId }));
      setTimeout(() => waiting.delete(id) && reject(new Error(`${method} timed out.`)), TIMEOUT).unref();
    });

  return { send, problems, close };
}

/** One tab, with helpers that drive the interface the way a user would. */
async function openPage(browser, url) {
  const { targetId } = await browser.send("Target.createTarget", { url: "about:blank" });
  const { sessionId } = await browser.send("Target.attachToTarget", { targetId, flatten: true });
  const send = (method, params) => browser.send(method, params, sessionId);
  await send("Page.enable");
  await send("Runtime.enable");
  await send("Emulation.setDeviceMetricsOverride", { width: WIDTH, height: HEIGHT, deviceScaleFactor: SCALE, mobile: false });

  const evaluate = async (expression) => {
    const { result, exceptionDetails } = await send("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true });
    if (exceptionDetails) throw new Error(exceptionDetails.exception?.description ?? exceptionDetails.text);
    return result.value;
  };

  const waitFor = async (condition, what) => {
    const end = Date.now() + TIMEOUT / 2;
    while (!(await evaluate(condition).catch(() => false))) {
      if (browser.problems.length) throw new Error(`Error in the page: ${browser.problems.join("\n")}`);
      if (Date.now() > end) throw new Error(`Missing in the interface: ${what}`);
      await new Promise((resolve) => setTimeout(resolve, 100));
    }
  };

  /** Finds an element by selector and, if given, by its text. */
  const find = (selector, text) =>
    `[...document.querySelectorAll(${JSON.stringify(selector)})].find((e) => ${
      text === undefined ? "true" : `e.textContent.trim() === ${JSON.stringify(text)}`})`;

  const click = async (selector, text) => {
    const element = find(selector, text);
    await waitFor(`Boolean(${element})`, text === undefined ? selector : `${selector} "${text}"`);
    await evaluate(`${element}.click()`);
  };

  const exists = (selector, text) => waitFor(`Boolean(${find(selector, text)})`, text === undefined ? selector : `${selector} "${text}"`);

  /** A fresh start of the interface, so no state carries over between pictures. */
  const load = async () => {
    await send("Page.navigate", { url });
    await waitFor(`document.querySelectorAll(".card").length > 0 && !document.querySelector(".nav .spinning")`, "the game grid");
  };

  /** Waits until everything visible is drawn, and refuses to capture a broken picture. */
  const capture = async (name) => {
    await waitFor(`(() => {
      const visible = (e) => { const b = e.getBoundingClientRect(); return b.width && b.bottom > 0 && b.top < innerHeight; };
      return [...document.images].filter(visible).every((i) => i.complete && i.naturalWidth > 0);
    })()`, `all images for ${name}`);
    await evaluate(`document.fonts.ready.then(() => Promise.all([...document.images].filter((i) => i.complete).map((i) => i.decode().catch(() => {}))))`);
    // The pointer must not leave a hover state behind.
    await evaluate(`new Promise((done) => setTimeout(() => requestAnimationFrame(() => requestAnimationFrame(done)), 500))`);
    const wrong = await evaluate(`[".toast", ".initials", ".skeleton", "#activity:not([hidden])"]
      .filter((selector) => [...document.querySelectorAll(selector)].some((e) => e.getBoundingClientRect().width))`);
    if (wrong.length) throw new Error(`${name}: unwanted elements on the page: ${wrong.join(", ")}`);
    if (browser.problems.length) throw new Error(`Error in the page: ${browser.problems.join("\n")}`);
    const { data } = await send("Page.captureScreenshot", { format: "png" });
    const bytes = Buffer.from(data, "base64");
    await writeFile(join(OUTPUT, `${name}.png`), bytes);
    console.log(`docs/screenshots/${name}.png  ${Math.round(bytes.length / 1024)} KB`);
  };

  return { load, click, exists, evaluate, capture };
}

const GAME = "Emberwake Vale";

async function takeScreenshots(page) {
  const openGame = async () => {
    await page.load();
    await page.click(`.card[data-game="${GAME}"] .card-open`);
    await page.exists(".timeline .version");
    await page.exists(".panel > .path-list li");
    await page.evaluate("document.activeElement?.blur(); scrollTo(0, 0)");
  };

  await page.load();
  await page.capture("library");

  await openGame();
  await page.capture("game");

  // The second version is the locked one with a note.
  await openGame();
  await page.click(".version:has(.locked) .button", "Restore");
  await page.click("dialog[open] summary");
  await page.exists("dialog[open] details[open] li");
  await page.capture("restore");

  await page.load();
  await page.click(`#side button[aria-label="Settings"]`);
  await page.exists("dialog[open] select");
  await page.capture("settings");

  await page.load();
  await page.click(`#side button[aria-label="Needs backup"]`);
  await page.exists(`#side button[aria-label="Needs backup"][aria-pressed="true"]`);
  await page.evaluate("document.activeElement?.blur()");
  await page.capture("needs-backup");
}

const serveOnly = process.argv.includes("--serve");
const unknown = process.argv.slice(2).filter((argument) => argument !== "--serve");

let server;
let browser;
try {
  if (unknown.length) throw new Error(`Unknown option: ${unknown.join(" ")}. The only option is --serve.`);
  server = await serve(serveOnly);
  const { port } = server.address();
  const url = `http://127.0.0.1:${port}/`;
  if (serveOnly) {
    console.log(`Demo with sample data: ${url}\nPress Ctrl+C to stop.`);
  } else {
    await mkdir(OUTPUT, { recursive: true });
    browser = await launch(port);
    await takeScreenshots(await openPage(browser, url));
  }
} catch (error) {
  console.error(`Screenshots failed: ${error.message}`);
  process.exitCode = 1;
} finally {
  if (!serveOnly || process.exitCode) {
    await browser?.close();
    server?.closeAllConnections();
    server?.close();
  }
}
