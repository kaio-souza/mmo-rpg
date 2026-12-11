// Objects of several tiles (buildings, wells, stalls): the page of one object
// with its picture on the footprint, a grid of cells to click, a check of the
// picture's size in plain words, and the builder that draws a house or a piece
// of town without any art to start from. No dependencies.
"use strict";

// ---------- cells of the footprint ----------

// The cells as booleans (`true`: blocks), `h` rows of `w`. An object with no
// `solid` blocks everywhere. A row that does not fit the size (it was just
// changed) is cut or filled with blocking cells.
function objectCells(v) {
  const w = Math.max(1, v.w | 0), h = Math.max(1, v.h | 0);
  const rows = Array.isArray(v.solid) ? v.solid : [];
  return Array.from({ length: h }, (_, y) =>
    Array.from({ length: w }, (_, x) => (rows[y] ?? "")[x] !== "."));
}

function setObjectCells(v, cells) {
  const all = cells.every((r) => r.every(Boolean));
  if (all) delete v.solid;
  else v.solid = cells.map((r) => r.map((b) => (b ? "x" : ".")).join(""));
}

// Keeps `solid` the size of the footprint after `w` or `h` changed.
function fitObjectCells(v) {
  if (!Array.isArray(v.solid) || !v.solid.length) return;
  const w = Math.max(1, v.w | 0), h = Math.max(1, v.h | 0);
  if (v.solid.length === h && v.solid.every((r) => r.length === w)) return;
  setObjectCells(v, objectCells(v));
}

function objectGridCard() {
  const v = S.value;
  fitObjectCells(v);
  const cells = objectCells(v);
  const w = cells[0].length;
  const apply = (next) => { setObjectCells(v, next); changed(); redraw(); };
  const grid = el("div", { class: "cellgrid", style: `--cols:${w}` });
  cells.forEach((row, y) => row.forEach((blocked, x) => grid.append(el("button", {
    class: "cell " + (blocked ? "blocked" : "free"),
    title: blocked ? t("editor.object.cell_blocked") : t("editor.object.cell_free"),
    onclick: () => { const next = objectCells(v); next[y][x] = !next[y][x]; apply(next); },
  }, blocked ? "▣" : "·"))));
  // A hall: the walls block, inside is free, and the door is in the front
  // row (the bottom one), in the middle.
  const hall = () => {
    const h = cells.length, door = Math.floor((w - 1) / 2);
    apply(Array.from({ length: h }, (_, y) => Array.from({ length: w }, (_, x) =>
      y === 0 ? true : y === h - 1 ? x !== door : x === 0 || x === w - 1)));
  };
  return el("section", { class: "card" },
    el("div", { class: "card-head" }, el("h3", {}, t("editor.object.grid"))),
    el("div", { class: "cellgrid-wrap" }, grid, el("div", { class: "front" }, "▼ " + t("editor.object.front"))),
    el("div", { class: "row2" },
      el("button", { class: "ghost sm", onclick: hall, disabled: w < 3 || cells.length < 3 }, t("editor.object.hall")),
      el("button", { class: "ghost sm", onclick: () => apply(cells.map((r) => r.map(() => true))) }, t("editor.object.all_blocked"))),
    el("p", { class: "hint" }, t("editor.object.grid_hint")));
}

// ---------- the picture on its footprint ----------

const OBJ_IMGS = new Map();
function objectImage(name, onload) {
  if (!name) return null;
  let im = OBJ_IMGS.get(name);
  if (!im) {
    im = new Image();
    im.src = artUrl("sprite", name) + "?t=" + Date.now();
    OBJ_IMGS.set(name, im);
  }
  if (!im.complete) im.addEventListener("load", onload, { once: true });
  return im.complete && im.naturalWidth ? im : null;
}

// What is wrong with the picture's size, one sentence each; empty when it
// fits. The same rule the game's validator warns about.
function objectSizeProblems(v, sizes) {
  const w = v.w | 0, h = v.h | 0, base = (w + h) * 32, floor = (w + h) * 16;
  const main = sizes.sprite, out = [];
  if (main) {
    if (main[0] < base || main[0] > base + 64 || (main[0] - base) % 2) {
      out.push(fmt("editor.object.size_wide", { px: main[0], w, h, min: base, max: base + 64 }));
    }
    if (main[1] < floor) out.push(fmt("editor.object.size_tall", { px: main[1], min: floor }));
  }
  for (const what of ["inside", "night"]) {
    const s = sizes[what];
    if (main && s && (s[0] !== main[0] || s[1] !== main[1])) {
      out.push(fmt("editor.object.size_same", { what: t("editor.object." + what), a: s[0], b: s[1], c: main[0], d: main[1] }));
    }
  }
  return out;
}

function objectPreviewCard() {
  const v = S.value;
  const w = v.w | 0, h = v.h | 0;
  const canvas = el("canvas", { class: "objpreview" });
  const note = el("div", { class: "objnote" });
  const card = el("section", { class: "card" },
    el("div", { class: "card-head" }, el("h3", {}, t("editor.object.preview"))), canvas, note);
  const paint = () => {
    const names = { sprite: v.sprite, inside: v.inside, night: v.night };
    const imgs = Object.fromEntries(Object.entries(names).map(([k, n]) => [k, objectImage(n, paint)]));
    const sizes = Object.fromEntries(Object.entries(imgs).filter(([, im]) => im).map(([k, im]) => [k, [im.naturalWidth, im.naturalHeight]]));
    const im = imgs.sprite;
    const g = canvas.getContext("2d");
    if (!im) {
      canvas.width = 320; canvas.height = 60;
      g.clearRect(0, 0, 320, 60);
      note.replaceChildren(el("p", { class: "hint" }, v.sprite ? t("editor.object.loading") : t("editor.object.no_sprite")));
      return;
    }
    // The picture, the footprint's cells under it, the bottom edge on the
    // front corner: what the game does.
    const n = (w + h) / 2;
    const iw = im.naturalWidth, ih = im.naturalHeight;
    const k = Math.min(1.5, 560 / Math.max(iw, 1));
    canvas.width = Math.ceil(iw * k) + 4; canvas.height = Math.ceil(ih * k) + 4;
    g.clearRect(0, 0, canvas.width, canvas.height);
    const cx = canvas.width / 2, cy = canvas.height - 2 - n * 16 * k;
    const cells = objectCells(v);
    const diamond = (px, py, fill, line) => {
      g.beginPath(); g.moveTo(px, py - 16 * k); g.lineTo(px + 32 * k, py); g.lineTo(px, py + 16 * k); g.lineTo(px - 32 * k, py); g.closePath();
      g.fillStyle = fill; g.fill(); g.strokeStyle = line; g.lineWidth = 1; g.stroke();
    };
    g.imageSmoothingEnabled = false;
    g.drawImage(im, 2, 2, iw * k, ih * k);
    // The cells over the picture: red blocks, green is free.
    cells.forEach((row, dy) => row.forEach((blocked, dx) => {
      const u = dx - (w - 1) / 2, vv = dy - (h - 1) / 2;
      diamond(cx + (u - vv) * 32 * k, cy + (u + vv) * 16 * k,
        blocked ? "rgba(220,70,70,.18)" : "rgba(70,200,110,.30)", blocked ? "rgba(235,80,80,.95)" : "rgba(70,220,120,.95)");
    }));
    const problems = objectSizeProblems(v, sizes);
    note.replaceChildren(...(problems.length
      ? problems.map((p) => el("p", { class: "alert warn" }, icon("alert", 14), " ", p))
      : [el("p", { class: "hint ok" }, icon("check", 14), " ", t("editor.object.size_ok"))]));
  };
  paint();
  return card;
}

// The page of an object: the picture and the grid above its form, which
// leaves out `solid` (the grid edits it).
function objectEditor() {
  const s = JSON.parse(JSON.stringify(S.schemas.object));
  if (s.properties) delete s.properties.solid;
  if (s.required) s.required = s.required.filter((k) => k !== "solid");
  return [objectPreviewCard(), objectGridCard(), el("div", { class: "formcols" }, ...formOf(s, S.value))];
}

// ---------- the builder ----------

const BUILD_KINDS = ["house", "wall", "gate", "tower", "well", "stall", "lamp_post", "crates", "cart", "bench", "fence", "signpost", "flowerbed"];

function buildQuery(B, variant) {
  const q = new URLSearchParams({ kind: B.kind });
  if (B.kind === "house") {
    q.set("w", B.w); q.set("h", B.h); q.set("storeys", B.storeys);
    q.set("material", B.material); q.set("roof", B.roof); q.set("door", B.door);
  } else if (["wall", "gate", "fence"].includes(B.kind)) {
    q.set("along", B.along); q.set(B.along === "y" ? "h" : "w", B.len);
  } else if (B.kind === "stall") {
    q.set("color", B.color.replace("#", ""));
  }
  if (variant) q.set("variant", variant);
  return q.toString();
}

async function buildDialog() {
  if (dirty() && !(await askLeave())) return;
  if (!S.art) await loadArt();
  const B = { kind: "house", w: 3, h: 3, storeys: 1, material: "stone", roof: "slate", door: 1, along: "x", len: 3, color: "#d94f3a" };
  const taken = new Set([...(S.content.ids.object || []), ...S.art.kinds.sprite.images.map((i) => i.name)]);
  let nameTouched = false;
  const name = el("input", { class: "big", placeholder: t("editor.name") });
  const nameLine = el("div", { class: "hint" });
  const err = el("p", { class: "alert warn", hidden: true });
  const previews = el("div", { class: "build-previews" });
  const fields = el("div", { class: "build-fields" });
  const defaultName = () => {
    const base = B.kind === "house" ? `${B.kind}_${B.material}_${B.w}x${B.h}` : B.kind;
    let n = base, i = 2;
    while (taken.has(n) || taken.has(n + "_open") || taken.has(n + "_lit")) n = `${base}_${i++}`;
    return n;
  };
  const currentId = () => slug(name.value) || defaultName();
  const idProblem = () => {
    const id = currentId();
    return [id, id + "_open", id + "_lit"].some((n) => taken.has(n)) ? fmt("editor.build.name_taken", { id }) : "";
  };
  const showName = () => {
    const p = idProblem();
    name.placeholder = defaultName();
    nameLine.textContent = p || `${t("editor.id")}: ${currentId()}`;
    nameLine.className = "hint" + (p ? " bad" : "");
  };
  name.addEventListener("input", () => { nameTouched = true; showName(); });

  const num = (key, min, max) => el("input", { type: "number", min, max, value: B[key],
    oninput: (e) => { B[key] = Math.max(min, Math.min(max, +e.target.value || min)); refresh(); } });
  const pick = (key, values, label) => el("select", { onchange: (e) => { B[key] = e.target.value; refresh(); } },
    values.map((x) => el("option", { value: x, selected: B[key] === x }, label(x))));
  const row = (label, input) => el("label", { class: "fld" }, el("span", {}, label), input);

  const drawFields = () => {
    const f = [row(t("editor.build.kind"), pick("kind", BUILD_KINDS, (k) => t("editor.build.k." + k)))];
    if (B.kind === "house") {
      f.push(row(t("editor.build.width"), num("w", 3, 8)), row(t("editor.build.depth"), num("h", 3, 8)),
        row(t("editor.build.storeys"), num("storeys", 1, 3)),
        row(t("editor.build.material"), pick("material", ["stone", "timber"], (x) => t("editor.build.m." + x))),
        row(t("editor.build.roof"), pick("roof", ["slate", "terracotta"], (x) => t("editor.build.r." + x))),
        row(t("editor.build.door"), num("door", 1, Math.max(1, B.w - 2))));
    } else if (["wall", "gate", "fence"].includes(B.kind)) {
      f.push(row(t("editor.build.length"), num("len", B.kind === "gate" ? 3 : 1, 8)),
        row(t("editor.build.along"), pick("along", ["x", "y"], (x) => t("editor.build.a." + x))));
    } else if (B.kind === "stall") {
      f.push(row(t("editor.build.awning"), el("input", { type: "color", value: B.color, oninput: (e) => { B.color = e.target.value; refresh(); } })));
    }
    fields.replaceChildren(...f);
  };

  let seq = 0;
  const refresh = async () => {
    if (B.kind === "house") B.door = Math.max(1, Math.min(B.door, B.w - 2));
    const me = ++seq;
    if (!nameTouched) name.value = "";
    showName();
    const q = buildQuery(B);
    const r = await fetch("/api/building/info?" + q);
    const info = await r.json();
    if (me !== seq) return;
    if (!r.ok) { err.hidden = false; err.textContent = info.error; previews.replaceChildren(); return; }
    err.hidden = true;
    const shot = (variant, label) => el("figure", {}, el("img", { src: "/api/building?" + buildQuery(B, variant), alt: label }), el("figcaption", {}, label));
    previews.replaceChildren(shot("", t("editor.object.sprite")),
      ...(info.inside ? [shot("inside", t("editor.object.inside"))] : []),
      ...(info.night ? [shot("night", t("editor.object.night"))] : []),
      el("p", { class: "hint" }, fmt("editor.build.footprint", { w: info.w, h: info.h, px: info.width })));
  };
  drawFields();
  // The kind decides which fields show: redraw them when it changes.
  fields.addEventListener("change", (e) => { if (e.target.tagName === "SELECT" && e.target === fields.querySelector("select")) { drawFields(); refresh(); } });
  refresh();

  const ok = await dialog(t("editor.build.title"), [
    el("p", { class: "hint" }, t("editor.build.hint")), fields, err, previews,
    el("div", { class: "fld" }, el("label", {}, t("editor.name")), name, nameLine),
  ], [
    { label: t("editor.cancel"), value: false },
    { label: t("editor.build.save"), value: true, primary: true },
  ], { wide: true, validate: () => !err.hidden ? false : !idProblem() });
  if (!ok) return;

  const id = currentId();
  const q = buildQuery(B);
  try {
    const info = await (await fetch("/api/building/info?" + q)).json();
    const send = async (variant, sprite) => {
      const blob = await (await fetch("/api/building?" + buildQuery(B, variant))).blob();
      return api(`/api/art/sprite/objects/${encodeURIComponent(sprite)}?replace=true`, blob, true);
    };
    await send("", id);
    if (info.inside) await send("inside", id + "_open");
    if (info.night) await send("night", id + "_lit");
    const obj = { sprite: id, w: info.w, h: info.h };
    if (info.solid.length) obj.solid = info.solid;
    if (info.hides) obj.hides = true;
    if (info.inside) obj.inside = id + "_open";
    if (info.night) obj.night = id + "_lit";
    const path = kindInfo("object").path.replace("{id}", id);
    const saved = await api("/api/save", { files: [{ path, json: obj }], texts: [] });
    if (!saved.ok) throw new Error((saved.report?.errors || []).join(" · ") || t("editor.fix_first"));
    // A light (a lamp post) goes with the sprite in sprites.ron.
    if (info.light) {
      const m = await api("/api/sprite-manifest");
      m.lights = { ...(m.lights || {}), [id]: { radius: info.light.radius, color: info.light.color, strength: info.light.strength } };
      await api("/api/sprite-manifest", m);
    }
    await Promise.all([loadArt(), reloadContent()]);
    toast(t("editor.build.saved"));
    S.sel = null;
    S.cat = "object";
    await open(path);
    drawRail(); drawSide();
  } catch (e) {
    toast(e.message, "err");
  }
}
