// Portrait covers (600x900 SVG) for the invented games of the screenshot demo.

const W = 600;
const H = 900;

/** Small seeded generator, so every run draws the same stars and dust. */
function random(seed) {
  let state = [...seed].reduce((sum, c) => (sum * 31 + c.codePointAt(0)) >>> 0, 7);
  return () => {
    state = (state * 1664525 + 1013904223) >>> 0;
    return state / 2 ** 32;
  };
}

const range = (n) => Array.from({ length: n }, (_, i) => i);
const circle = (x, y, r, fill, extra = "") => `<circle cx="${x}" cy="${y}" r="${r}" fill="${fill}" ${extra}/>`;
const rect = (x, y, w, h, fill, extra = "") => `<rect x="${x}" y="${y}" width="${w}" height="${h}" fill="${fill}" ${extra}/>`;
const path = (d, fill, extra = "") => `<path d="${d}" fill="${fill}" ${extra}/>`;
const line = (d, stroke, width, extra = "") => path(d, "none", `stroke="${stroke}" stroke-width="${width}" stroke-linecap="round" ${extra}`);

const dots = (rnd, n, height, color) =>
  range(n).map(() => circle(rnd() * W, rnd() * height, 1 + rnd() * 2.2, color, `opacity="${(0.25 + rnd() * 0.6).toFixed(2)}"`)).join("");

/** A rolling ridge across the whole width. */
function ridge(y, amplitude, fill, rnd, steps = 6) {
  let d = `M0 ${y}`;
  for (let i = 1; i <= steps; i++) {
    const x = (W / steps) * i;
    d += ` Q${x - W / steps / 2} ${y + (rnd() - 0.5) * amplitude * 2} ${x} ${y + (rnd() - 0.5) * amplitude}`;
  }
  return path(`${d} V${H} H0Z`, fill);
}

const SCENES = {
  "Emberwake Vale": {
    sky: ["#2b0f2e", "#b8423a", "#f6a04d"],
    art: (r) => circle(300, 410, 130, "#ffd58a") + circle(300, 410, 190, "#ffd58a", 'opacity="0.18"') +
      ridge(500, 90, "#7a2b36", r, 4) + ridge(590, 70, "#4c1b31", r, 5) + ridge(690, 60, "#25101f", r, 4) +
      dots(r, 60, 620, "#ffd9a0") + path("M300 572 l15 52 h-30z", "#ffb65c"),
  },
  "Tidebound Cartographer": {
    sky: ["#06222f", "#0f5266", "#59b3a8"],
    art: () => circle(420, 270, 80, "#f1e6c8") +
      range(9).map((i) => line(`M-20 ${470 + i * 48} q80 -34 160 0 t160 0 t160 0 t180 0`, "#d9f3ea", 3, `opacity="${0.75 - i * 0.07}"`)).join("") +
      line("M110 700 C200 560 330 690 470 500", "#f1e6c8", 5, 'stroke-dasharray="2 18"') +
      line("M450 480 l40 40 M490 480 l-40 40", "#ffb27a", 9),
  },
  "Orrery of Nine": {
    sky: ["#070a1f", "#1b1f52", "#4a3a78"],
    art: (r) => dots(r, 120, 700, "#ffffff") +
      range(5).map((i) => `<ellipse cx="300" cy="470" rx="${80 + i * 52}" ry="${34 + i * 22}" fill="none" stroke="#c9b8ff" stroke-width="2" opacity="${0.8 - i * 0.12}" transform="rotate(-18 300 470)"/>`).join("") +
      circle(300, 470, 46, "#ffd27d") + circle(398, 420, 15, "#8fe0ff") + circle(150, 540, 22, "#ff9d8a") + circle(440, 560, 9, "#e8e2ff") + circle(160, 390, 11, "#b9f2c4"),
  },
  "Paper Lantern Courier": {
    sky: ["#101233", "#3b2b63", "#a4566f"],
    art: (r) => dots(r, 50, 500, "#ffe9c4") +
      [[150, 330, 1], [395, 250, 1.35], [300, 500, 0.8], [470, 530, 0.6], [110, 570, 0.55]].map(([x, y, s]) =>
        `<g transform="translate(${x} ${y}) scale(${s})">` + circle(0, 0, 86, "#ffb45e", 'opacity="0.18"') +
        path("M-34 -44 H34 C52 -16 52 20 34 48 H-34 C-52 20 -52 -16 -34 -44Z", "#ffc56b") + rect(-24, -54, 48, 10, "#5a2b3d") + rect(-24, 48, 48, 10, "#5a2b3d") +
        line("M0 58 v28", "#ffc56b", 3) + "</g>").join("") +
      ridge(690, 50, "#1b1433", r, 7),
  },
  "Glacier Signal": {
    sky: ["#08202f", "#2a6a8c", "#bfe6ee"],
    art: () => range(4).map((i) => line(`M${300 - 60 - i * 46} 330 a${60 + i * 46} ${60 + i * 46} 0 0 1 ${120 + i * 92} 0`, "#e9fbff", 4, `opacity="${0.85 - i * 0.18}"`)).join("") +
      circle(300, 330, 13, "#ff8a5c") + line("M300 344 V500", "#0c2c3e", 6) +
      path("M0 640 L170 430 L250 520 L300 480 L440 640 L520 560 L600 650 V900 H0Z", "#dff4f8") +
      path("M170 430 L250 520 L215 640 L0 640Z M300 480 L440 640 L330 660Z", "#8dc3d6") +
      path("M0 700 L210 610 L420 720 L600 660 V900 H0Z", "#14445c"),
  },
  "Moss & Mortar": {
    sky: ["#132418", "#35603c", "#b9c98a"],
    art: (r) => circle(300, 390, 190, "#eef0c4", 'opacity="0.55"') +
      range(7).flatMap((row) => range(6).map((col) => {
        const x = 72 + col * 78 - (row % 2) * 39;
        const y = 380 + row * 44;
        const arch = Math.hypot(x + 36 - 300, y - 540) < 118 && y > 420;
        return arch || x < 40 || x > 500 ? "" : rect(x, y, 72, 38, r() > 0.75 ? "#7f9c55" : "#c39a72", `rx="7" opacity="${(0.82 + r() * 0.18).toFixed(2)}"`);
      })).join("") + ridge(720, 40, "#1c3522", r, 8),
  },
  "Neon Ferryman": {
    sky: ["#0a0620", "#2a0f55", "#6b1f7a"],
    art: (r) => circle(300, 400, 150, "#ff5fa2") + range(5).map((i) => rect(140, 420 + i * 30, 320, 6 + i * 3, "#3a1462")).join("") +
      rect(0, 550, W, 350, "#0d0826") +
      range(9).map((i) => line(`M300 550 L${-500 + i * 200} 900`, "#35e0ff", 2, 'opacity="0.5"')).join("") +
      range(6).map((i) => line(`M0 ${565 + i * i * 9 + i * 10} H600`, "#35e0ff", 2, 'opacity="0.4"')).join("") +
      path("M200 560 H400 L365 596 H235Z", "#05030f") + circle(322, 508, 14, "#05030f") + path("M306 560 l6 -38 h20 l8 38Z", "#05030f") +
      line("M352 480 L372 600", "#ffd86b", 5) + dots(r, 40, 300, "#bdf4ff"),
  },
  "Salt Road Almanac": {
    sky: ["#3a2415", "#b36b35", "#f4cf8b"],
    art: (r) => circle(170, 330, 74, "#fff0cf") + ridge(540, 80, "#e2a35c", r, 3) + ridge(630, 90, "#b76f3d", r, 4) + ridge(740, 50, "#5f3420", r, 3) +
      line("M330 560 C280 640 440 690 260 900", "#fbeed3", 26, 'opacity="0.85"') + line("M330 560 C280 640 440 690 260 900", "#8a5530", 3, 'stroke-dasharray="14 20"'),
  },
  "Quiet Orbit Station": {
    sky: ["#03070f", "#0c1d33", "#1d4466"],
    art: (r) => dots(r, 140, 900, "#dbeeff") + circle(300, 1010, 420, "#2f7fa8") + circle(300, 1035, 410, "#1f5c85") +
      `<g transform="translate(300 420) rotate(-16)">` + `<ellipse rx="170" ry="60" fill="none" stroke="#e8f4ff" stroke-width="18"/>` +
      line("M-170 0 H170 M0 -60 V60", "#e8f4ff", 6) + circle(0, 0, 34, "#ffb86b") + rect(-270, -26, 70, 52, "#5aa7ff") + rect(200, -26, 70, 52, "#5aa7ff") + line("M-200 0 H-170 M170 0 H200", "#e8f4ff", 6) + "</g>",
  },
  "Hollow Kite": {
    sky: ["#173042", "#5f8f9b", "#f2d9b0"],
    art: (r) => path("M330 230 L460 390 L330 560 L220 380Z", "#e8604c") + path("M330 230 L330 560 L220 380Z", "#b8433a") +
      path("M330 312 L384 388 L330 458 L283 386Z", "#f2d9b0") + line("M330 560 C300 640 400 650 330 720", "#33424a", 4) +
      [[318, 610], [362, 652], [345, 700]].map(([x, y]) => path(`M${x - 18} ${y - 9} L${x} ${y} L${x - 18} ${y + 9}Z M${x + 18} ${y - 9} L${x} ${y} L${x + 18} ${y + 9}Z`, "#e8604c")).join("") +
      ridge(730, 70, "#2c4a50", r, 4),
  },
  "Clockwork Orchard": {
    sky: ["#201a12", "#5b4a25", "#d6a84a"],
    art: (r) => [[190, 420, 92], [395, 340, 118], [430, 560, 66]].map(([x, y, s]) =>
      line(`M${x} ${y} V760`, "#2b2112", 14) +
      range(14).map((i) => rect(x - 11, y - s - 18, 22, 30, "#8ea34a", `rx="4" transform="rotate(${i * (360 / 14)} ${x} ${y})"`)).join("") +
      circle(x, y, s, "#8ea34a") + circle(x, y, s * 0.42, "#2b2112") + circle(x, y, s * 0.16, "#ffcf66") +
      range(4).map(() => circle(x + (r() - 0.5) * s * 1.5, y + (r() - 0.5) * s * 1.5, 11, "#e2643b")).join("")).join("") +
      ridge(712, 16, "#2b2112", r, 5),
  },
  "Driftglass": {
    sky: ["#0d2b33", "#2e7c7e", "#e7d9b8"],
    art: (r) => range(11).map((i) => {
      const x = 110 + r() * 380;
      const y = 260 + r() * 390;
      const s = 40 + r() * 80;
      const color = ["#9ff0dc", "#5cc7c9", "#f6e7b0", "#f29f86"][i % 4];
      return path(`M${x} ${y - s} L${x + s * 0.8} ${y - s * 0.1} L${x + s * 0.3} ${y + s * 0.7} L${x - s * 0.7} ${y + s * 0.3}Z`, color, 'opacity="0.55" stroke="#ffffff" stroke-opacity="0.5" stroke-width="2"');
    }).join("") + ridge(720, 36, "#c9a97c", r, 5),
  },
  "Beneath the Amber Reef": {
    sky: ["#f2b45a", "#b4583a", "#2a1430"],
    art: (r) => range(5).map((i) => path(`M${60 + i * 120} 0 l60 0 l${-60 + r() * 60} 700 l-90 0Z`, "#ffe6ac", 'opacity="0.09"')).join("") +
      [[120, 1], [260, 0.7], [430, 1.2], [520, 0.75]].map(([x, s]) =>
        `<g transform="translate(${x} 780) scale(${s})">` + line("M0 40 V-150 M0 -60 q-60 -20 -60 -100 M0 -90 q60 -30 62 -110 M-60 -110 q-34 -10 -36 -52", "#4a1d33", 26) + "</g>").join("") +
      range(26).map(() => circle(40 + r() * 520, 200 + r() * 460, 4 + r() * 14, "none", 'stroke="#ffe6ac" stroke-width="2.5" opacity="0.6"')).join("") +
      path("M250 400 q70 -52 130 0 q-60 52 -130 0 l-52 34 v-68Z", "#ffd27a") + circle(352, 390, 6, "#2a1430") + ridge(780, 40, "#2a1430", r, 6),
  },
  "Starling Keep": {
    sky: ["#15172e", "#434a7a", "#c7a5b4"],
    art: (r) => circle(420, 300, 90, "#f7e9dc") +
      path("M150 700 V430 h30 v26 h26 v-26 h30 v26 h26 v-26 h30 V540 h60 V360 l60 -80 l60 80 V700Z", "#1a1a33") +
      rect(195, 500, 20, 40, "#ffcf7a", 'rx="10"') + rect(400, 420, 24, 48, "#ffcf7a", 'rx="12"') +
      range(16).map(() => {
        const x = 60 + r() * 420;
        const y = 180 + r() * 220;
        return line(`M${x} ${y} q9 -9 14 0 q5 -9 14 0`, "#1a1a33", 3.5);
      }).join("") + ridge(690, 60, "#10101f", r, 5),
  },
  "Rust Meadow Rally": {
    sky: ["#203a4c", "#7ea7a3", "#f4c57a"],
    art: (r) => circle(300, 440, 110, "#fff1cc") + ridge(500, 60, "#c4763d", r, 4) + ridge(560, 40, "#9a4f2c", r, 5) +
      path("M270 540 H330 L560 900 H40Z", "#3b2a24") + range(3).map((i) => rect(296 - i * 2, 566 + i * i * 14, 8 + i * 4, 16 + i * 10, "#f4e3c0")).join("") +
      range(3).map((i) => line(`M${40 + i * 30} ${380 + i * 34} h${150 - i * 30}`, "#f4e3c0", 6, 'opacity="0.7"')).join(""),
  },
  "Umbral Stitch": {
    sky: ["#120d1f", "#34204a", "#6d3b66"],
    art: (r) => circle(300, 420, 170, "#0b0714") + circle(352, 382, 140, "#2a1a3e") +
      line("M70 640 C180 520 220 300 330 360 S420 620 540 260", "#f2d6e4", 5, 'stroke-dasharray="20 16"') +
      line("M540 260 l26 -62", "#f2d6e4", 9) + [[170, 505], [300, 352], [420, 520]].map(([x, y]) => line(`M${x - 16} ${y - 16} l32 32 M${x + 16} ${y - 16} l-32 32`, "#ff8fab", 6)).join("") + dots(r, 50, 700, "#f2d6e4"),
  },
  "Lumen Drift": {
    sky: ["#041b1f", "#0b4a52", "#1d8a86"],
    art: (r) => range(6).map((i) => line(`M-40 ${300 + i * 62} C160 ${180 + i * 70} 380 ${520 + i * 40} 640 ${280 + i * 66}`, ["#b8fff0", "#5ee6d0", "#ffe39a"][i % 3], 6, `opacity="${0.8 - i * 0.09}"`)).join("") +
      circle(360, 420, 60, "#fff6d5", 'opacity="0.3"') + circle(360, 420, 26, "#fff6d5") + dots(r, 90, 760, "#d8fff6"),
  },
};

/** Breaks a title into short, roughly even lines. */
function lines(title) {
  const result = [];
  for (const word of title.split(" ")) {
    const last = result.at(-1);
    if (last !== undefined && `${last} ${word}`.length <= 12) result[result.length - 1] = `${last} ${word}`;
    else result.push(word);
  }
  return result;
}

const escape = (text) => text.replace(/&/g, "&amp;").replace(/</g, "&lt;");

export function cover(name) {
  const scene = SCENES[name];
  if (!scene) return null;
  const rows = lines(name.toUpperCase());
  const size = Math.min(58, Math.floor(520 / (Math.max(...rows.map((row) => row.length)) * 0.82)));
  const step = size * 1.2;
  const title = rows.map((row, i) =>
    `<text x="300" y="${845 - (rows.length - 1 - i) * step}">${escape(row)}</text>`).join("");
  return `<svg xmlns="http://www.w3.org/2000/svg" width="${W}" height="${H}" viewBox="0 0 ${W} ${H}">` +
    `<defs><linearGradient id="sky" x1="0" y1="0" x2="0" y2="1">` +
    scene.sky.map((color, i) => `<stop offset="${i * 0.38}" stop-color="${color}"/>`).join("") +
    `</linearGradient><linearGradient id="shade" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#000" stop-opacity="0"/><stop offset="1" stop-color="#000" stop-opacity="0.82"/></linearGradient></defs>` +
    rect(0, 0, W, H, "url(#sky)") + scene.art(random(name)) + rect(0, 560, W, 340, "url(#shade)") +
    rect(270, 845 - (rows.length - 1) * step - size - 34, 60, 4, "#fff", 'opacity="0.8"') +
    `<g fill="#fff" text-anchor="middle" font-family="'Segoe UI Variable Display','Segoe UI',sans-serif" font-weight="600" font-size="${size}" letter-spacing="${size * 0.08}">${title}</g></svg>`;
}
