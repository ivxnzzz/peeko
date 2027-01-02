// Peeko's own drawing code (src/draw.rs, src/ui.rs) as SVG: same sizes, colours, font and line drawings.
// All numbers are Peeko's design pixels. In a dock drawing, y = 0 is the top of the dock itself.
window.Peeko = (() => {
  const K = { ink: "#E8E9EB", dim: "#A3A8B1", paper: "#1A1B1E", line: "#4C5058", hover: "#33363C", accent: "#9DB8FF" };
  const F = 13, ROW = 34, INPUT = 44, CELL = 40, THICK = 50;
  const esc = (t) => t.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
  const tw = (t, s = F) => [...t].length * s * 0.6;
  const fit = (t, w, s = F) => {
    const n = Math.floor(w / (s * 0.6) + 0.01);
    return [...t].length <= n ? t : [...t].slice(0, n - 1).join("").trimEnd() + "…";
  };
  const svg = (w, h, s, body, y0 = 0, x0 = 0) =>
    `<svg xmlns="http://www.w3.org/2000/svg" width="${w * s}" height="${h * s}" viewBox="${x0} ${y0} ${w} ${h}" style="display:block;overflow:visible">${body}</svg>`;
  const g = (id, body, a = "") => `<g id="${id}" ${a}>${body}</g>`;
  const fill = (x, y, w, h, r, c, a = "") => `<rect x="${x}" y="${y}" width="${w}" height="${h}" rx="${r}" fill="${c}" ${a}/>`;
  const outline = (x, y, w, h, r, c, a = "") =>
    `<rect x="${x + 0.5}" y="${y + 0.5}" width="${w - 1}" height="${h - 1}" rx="${r - 0.5}" fill="none" stroke="${c}" stroke-width="1" ${a}/>`;
  const ruleH = (x, y, w, c) => fill(x, y, w, 1, 0, c);
  const ruleV = (x, y, h, c, a = "") => fill(x, y, 1, h, 0, c, a);
  const text = (t, x, mid, s, c, a = "") =>
    `<text x="${x}" y="${mid + s * 0.365}" font-size="${s}" fill="${c}" xml:space="preserve" ${a}>${esc(t)}</text>`;
  const sign = (d, x, y, size, c) =>
    `<path d="${d}" transform="translate(${x} ${y}) scale(${size / 24})" fill="none" stroke="${c}" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/>`;
  const shape = (d, x, y, c, line) =>
    `<path d="${d}" transform="translate(${x} ${y})" ${line ? `fill="none" stroke="${c}" stroke-width="${line}" stroke-linecap="round" stroke-linejoin="round"` : `fill="${c}"`}/>`;
  const D = {
    swap: "M4 8h14l-3.5-3.5M20 16H6l3.5 3.5",
    sun: "M8.25 12a3.75 3.75 0 1 0 7.5 0a3.75 3.75 0 1 0 -7.5 0M12 3v2M12 19v2M3 12h2M19 12h2M5.6 5.6L7 7M17 17l1.4 1.4M18.4 5.6L17 7M7 17l-1.4 1.4",
    clock: "M3.5 12a8.5 8.5 0 1 0 17 0a8.5 8.5 0 1 0 -17 0M12 7v5l3.5 2",
    calc: "M5 3.5h14v17H5zM8 7h8M9 12h.01M12 12h.01M15 12h.01M9 16h.01M12 16h.01M15 16h.01",
    web: "M3.5 12a8.5 8.5 0 1 0 17 0a8.5 8.5 0 1 0 -17 0M3.5 12h17M12 3.5c-5 5-5 12 0 17c5-5 5-12 0-17z",
    bluetooth: "M7 8l10 8l-5 4V4l5 4l-10 8",
    cpu: "M7 7h10v10h-10zM9.5 4v3M14.5 4v3M9.5 17v3M14.5 17v3M4 9.5h3M4 14.5h3M17 9.5h3M17 14.5h3M10.5 10.5h3v3h-3z",
    memory: "M3.5 7h17v9h-17zM7 10v3M12 10v3M17 10v3M6 16v2.5M10 16v2.5M14 16v2.5M18 16v2.5",
    disk: "M4 5h16v14h-16zM4 14h16M16 16.5h.5",
    battery: "M3.5 8h15v8h-15zM21 10.5v3M6 10.5h7v3h-7z",
    volume: "M3.5 9.5h4L12 5.5v13l-4.5 -4h-4zM15.5 9c2 1.8 2 4.2 0 6M18.3 6.5c3.4 3.2 3.4 7.8 0 11",
    wifi: "M3.5 9.5c5 -4.7 12 -4.7 17 0M6.7 13c3.2 -2.9 7.4 -2.9 10.6 0M10 16.4c1.2 -1 2.8 -1 4 0",
    file: "M5 3.5h9.5L19 8v12.5H5zM14.5 3.5V8H19M8.5 13h7",
  };
  // Stand-in app icons, like the ones in the README pictures. No real brand logos.
  const ICON = {
    files: `<path d="M2 5.5a1.5 1.5 0 0 1 1.5-1.5h5.6l2.2 2.6h9.2a1.5 1.5 0 0 1 1.5 1.5V9H2z" fill="#E0A11B"/><rect x="2" y="8" width="20" height="12.4" rx="1.6" fill="#FFC943"/>`,
    browser: `<circle cx="12" cy="12" r="10" fill="#3E8EF0"/><path d="M12 2a10 10 0 0 1 8.7 5H12z" fill="#7DC3FF"/><path d="M3.3 17A10 10 0 0 1 3.3 7L8 14.5z" fill="#2566C4"/><circle cx="12" cy="12" r="5" fill="#fff"/><circle cx="12" cy="12" r="3.6" fill="#3E8EF0"/>`,
    editor: `<rect x="2" y="2" width="20" height="20" rx="4.5" fill="#5A48D8"/><path d="M9 8l-4 4l4 4M15 8l4 4l-4 4" fill="none" stroke="#fff" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>`,
    terminal: `<rect x="2" y="3.5" width="20" height="17" rx="2.6" fill="#3B4658"/><path d="M6 8.5l3.5 3.5L6 15.5M12 16h5.5" fill="none" stroke="#fff" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/>`,
    settings: `<circle cx="12" cy="12" r="10" fill="#2F9C8F"/><path d="M6.5 9.5h6M16 9.5h1.5M6.5 14.5h1.5M11.5 14.5h6" stroke="#fff" stroke-width="1.6" stroke-linecap="round"/><circle cx="14.2" cy="9.5" r="1.8" fill="none" stroke="#fff" stroke-width="1.5"/><circle cx="9.7" cy="14.5" r="1.8" fill="none" stroke="#fff" stroke-width="1.5"/>`,
    notes: `<rect x="4" y="2.5" width="16" height="19" rx="2" fill="#69B7F5"/><rect x="4" y="2.5" width="16" height="4" rx="2" fill="#2F7FC9"/><path d="M7.5 11h9M7.5 14h9M7.5 17h5.5" stroke="#fff" stroke-width="1.4" stroke-linecap="round"/>`,
  };
  const at = (body, x, y, size, a = "") => `<g transform="translate(${x} ${y}) scale(${size / 24})"><g ${a}>${body}</g></g>`;
  /** Grey when closed, its own colours when open or under the mouse. The colour lies on top as `<p>-lit-<id>`. */
  const pin = (p, id, x, y, size, lit) =>
    at(ICON[id], x, y, size, 'style="filter:grayscale(1);opacity:.62"') + at(ICON[id], x, y, size, `id="${p}-lit-${id}" opacity="${lit}"`);
  const PINS = ["files", "browser", "editor", "terminal", "settings"];
  const OPEN = { files: 16, editor: 8 };
  const shutW = (time) => Math.ceil(5 + CELL * 5 + 22 + 8 + 35 + tw(time) + tw("fri 1") + 10 + 19);
  /** The icons, +, line, prompt and clock. */
  const dock = (p, w, o = {}) => {
    const time = o.time || "1:40", m = THICK / 2;
    let s = "";
    PINS.forEach((id, i) => {
      const x = 5 + CELL * i;
      s += fill(x, 5, CELL, CELL, 6, K.hover, `id="${p}-hot-${id}" opacity="0"`);
      s += pin(p, id, x + 8, 13, 24, OPEN[id] ? 1 : 0);
      if (OPEN[id]) s += fill(x + (CELL - OPEN[id]) / 2, 43, OPEN[id], 2, 1, K.accent);
    });
    s += sign("M12 5v14M5 12h14", 205 + 4, m - 7, 14, K.dim);
    const end = w - (35 + tw(time) + tw("fri 1") + 10 + 19);
    s += ruleV(Math.round(end), 10, 30, K.line);
    s += text(">", end + 4 + 15.5 - 3.9, m, F, K.accent);
    s += text("fri 1", end + 39, m, F, K.dim);
    s += text(time, end + 39 + tw("fri 1") + 10, m, F, o.timer ? K.accent : K.ink, `id="${p}-time"`);
    return s;
  };
  /** The face, in its own 128 by 26 box. The eyes are a group, so it can blink. */
  const face = (p) =>
    `<clipPath id="${p}-above"><rect x="0" y="-20" width="128" height="44"/></clipPath><g clip-path="url(#${p}-above)"><g id="${p}-head">` + shape("M51 23v-6a13 13 0 0 1 26 0v6z", 0, 0, K.ink) +
    `<g id="${p}-eyes">` + shape("M-6 -3.5l4 3.5l-4 3.5", 64, 16, K.paper, 2.2) + shape("M4 0a2 2 0 1 0 4 0a2 2 0 1 0 -4 0", 64, 16, K.paper) + `</g></g></g>` +
    shape("M5.5 24.5h117", 0, 0, K.accent, 3);
  const listH = (n) => 16 + ROW * n;
  /** Rows of the box: {name, note, art, app, meter, id}. The first one is picked. `h` is the height of the list. */
  const rows = (list, h, w, pick = 0) => list.map((r, n) => {
    const y = -45 - h + 8 + ROW * n, mid = y + ROW / 2, on = n === pick;
    let s = r.app ? at(ICON[r.app], 13, mid - 10, 20, r.grey && !on ? 'style="filter:grayscale(1);opacity:.62"' : "") : sign(D[r.art], 13, mid - 10, 20, on ? K.accent : K.ink);
    s += text(fit(r.name, 146), 47, mid, F, on ? K.accent : K.ink);
    let x = 203;
    if (r.meter !== undefined) {
      s += fill(x, mid - 2, 120, 4, 2, K.line) + fill(x, mid - 2, Math.max(4, 1.2 * r.meter), 4, 2, K.accent, r.id ? `id="${r.id}-bar"` : "");
      x += 132;
    }
    return s + text(fit(r.note, w - x - 14), x, mid, F, on ? K.accent : K.dim, r.id ? `id="${r.id}-note"` : "");
  }).join("");
  /** The typing row without its text. */
  const input = (w, side) => ruleH(0, -45, w, K.line) + text(">", 13, -45 + INPUT / 2, F, K.accent) + (side ? text(side, w - 14 - tw(side), -45 + INPUT / 2, F, K.dim) : "") + ruleH(0, -1, w, K.line);
  const INPUT_MID = -45 + INPUT / 2;
  return { K, F, D, ICON, PINS, THICK, ROW, INPUT_MID, svg, g, fill, outline, ruleH, ruleV, text, sign, shape, at, tw, fit, dock, shutW, face, listH, rows, input,
    /** A pointer, `size` pixels tall, its tip at 0, 0 */
    cursor: (size) => `<svg width="${size * 0.7}" height="${size}" viewBox="0 0 14 20" style="display:block;overflow:visible"><path d="M0 0v16.2l3.9-3.6l2.5 5.9l2.9-1.2l-2.5-5.8h5.4z" fill="#fff" stroke="#1A1B1E" stroke-width="1.3" stroke-linejoin="round"/></svg>` };
})();
