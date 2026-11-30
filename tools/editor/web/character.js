// Character: the look a player builds from parts
// (content/appearance/appearance.ron). Each part is a layer drawn over the
// ones before it, with its options (a sprite each) and, if it is tinted, a
// palette. The preview is built from the real layers, the way the game
// draws them: light grey art multiplied by the chosen colour.
// Ids only grow: a saved part, option, palette or colour cannot be removed.

const CH = { file: null, saved: "", savedIds: null, look: [], texts: {}, dir: 0, walking: true };

async function loadCharacter() {
  const f = await api("/api/file?path=" + encodeURIComponent("appearance/appearance.ron"));
  CH.file = f.json || { parts: [], palettes: [] };
  CH.file.palettes ??= [];
  CH.saved = JSON.stringify(CH.file);
  CH.texts = {};
  CH.savedIds = idsOf(CH.file);
  CH.look = CH.file.parts.map(() => ({ option: 0, color: 0 }));
  if (!S.art) await loadArt();
  if (!S.texts) await loadTexts();
  if (!L.manifest) L.manifest = await api("/api/sprite-manifest");
}

// Every id the saved file has: these are forever.
function idsOf(file) {
  const ids = new Set();
  for (const p of file.parts) { ids.add("part:" + p.id); for (const o of p.options) ids.add(`opt:${p.id}:${o.id}`); }
  for (const p of file.palettes) { ids.add("pal:" + p.id); for (const c of p.colors) ids.add(`col:${p.id}:${c.id}`); }
  return ids;
}

function characterDirty() {
  return !!CH.file && (JSON.stringify(CH.file) !== CH.saved || Object.keys(CH.texts).length > 0);
}

function chText(key) { return CH.texts[key] ?? textOf(key); }

function paletteOf(part) { return CH.file.palettes.find((p) => p.id === part.palette); }

// The layers of the look being previewed: [sprite, tint] bottom first, as
// the client draws them (defs::AppearanceDef::layers).
function chLayers() {
  const out = [];
  CH.file.parts.forEach((part, i) => {
    const pick = CH.look[i] || { option: 0, color: 0 };
    const opt = part.options[pick.option] || part.options[0];
    const pal = paletteOf(part);
    const col = pal ? (pal.colors[pick.color] || pal.colors[0]) : null;
    const tint = col ? col.color : null;
    if (opt?.sprite) out.push([opt.sprite, tint]);
    else if (i === 0) out.push(["player", part.options.some((o) => o.sprite) ? null : tint]);
  });
  return out;
}

// The character on its tile, turning through S W N E and walking.
function chPreview() {
  const W = 260, H = 260, cx = W / 2, cy = 190, SC = 2;
  const cv = el("canvas", { width: W, height: H, class: "spreview" });
  const g = cv.getContext("2d");
  g.imageSmoothingEnabled = false;
  const t0 = performance.now();
  const frame = () => {
    if (!cv.isConnected && performance.now() - t0 > 2000) return;
    g.clearRect(0, 0, W, H);
    g.fillStyle = "rgba(120,140,110,.35)";
    g.beginPath();
    g.moveTo(cx, cy - 16 * SC); g.lineTo(cx + 32 * SC, cy); g.lineTo(cx, cy + 16 * SC); g.lineTo(cx - 32 * SC, cy);
    g.closePath(); g.fill();
    const now = performance.now() - t0;
    const dir = CH.dir >= 0 ? CH.dir : Math.floor(now / 1500) % 4;
    for (const [name, tint] of chLayers()) {
      const im = rpTinted(name, tint);
      const l = layoutOf(name);
      if (!l.w || !(im.naturalWidth || im.width)) continue;
      const f = l.frames > 1 && CH.walking ? Math.floor((now / 1000) * l.fps) % l.frames : 0;
      const row = l.directions === 4 ? dir : 0;
      g.drawImage(im, f * l.w, row * l.h, l.w, l.h, cx - l.anchor[0] * SC, cy - l.anchor[1] * SC, l.w * SC, l.h * SC);
    }
    requestAnimationFrame(frame);
  };
  requestAnimationFrame(frame);
  return cv;
}

function chRandom() {
  CH.look = CH.file.parts.map((part) => ({
    option: part.offered === false ? 0 : Math.floor(Math.random() * part.options.length),
    color: Math.floor(Math.random() * (paletteOf(part)?.colors.length || 1)),
  }));
  draw();
}

function spriteSelect(value, onchange) {
  const names = S.art.kinds.sprite.images.map((i) => i.name).sort();
  return el("select", { onchange: (x) => onchange(x.target.value) },
    el("option", { value: "", selected: !value }, "— " + t("editor.character.no_sprite")),
    names.map((n) => el("option", { value: n, selected: n === value }, n)));
}

function newId(list, base) {
  let id = base, n = 2;
  while (list.some((x) => x.id === id)) id = `${base}_${n++}`;
  return id;
}

// The id is shown, never typed: it comes from the name.
function idChip(obj) {
  return el("code", { class: "id-code" }, obj.id);
}

// The name of a part, option, palette or colour. A new one takes its id
// from the name (unique in its list) until it is saved; a saved id stays.
function namedInput(obj, list, savedKey, keyOf, onRename) {
  return el("input", { value: chText(keyOf(obj.id)), placeholder: t("editor.name"),
    onchange: (x) => {
      const text = x.target.value;
      if (!CH.savedIds.has(savedKey) && text.trim()) {
        const base = slug(text) || obj.id;
        let id = base;
        for (let n = 2; list.some((o) => o !== obj && o.id === id); n++) id = `${base}_${n}`;
        if (id !== obj.id) {
          const old = obj.id;
          delete CH.texts[keyOf(old)];
          obj.id = id;
          if (onRename) onRename(old, id);
        }
      }
      CH.texts[keyOf(obj.id)] = text;
      draw();
    } });
}

// A key's text moves with a renamed id.
function moveText(from, to) {
  if (from === to) return;
  if (CH.texts[from] !== undefined) {
    CH.texts[to] = CH.texts[from];
    delete CH.texts[from];
  }
}

function partCard(part, i) {
  const n = CH.file.parts.length;
  const pick = CH.look[i] ||= { option: 0, color: 0 };
  const pal = paletteOf(part);
  const card = el("section", { class: "card", id: "chp-" + i });
  const move = (d) => {
    const j = i + d;
    [CH.file.parts[i], CH.file.parts[j]] = [CH.file.parts[j], CH.file.parts[i]];
    [CH.look[i], CH.look[j]] = [CH.look[j], CH.look[i]];
    draw();
  };
  const fresh = !CH.savedIds.has("part:" + part.id);
  card.append(el("div", { class: "lang-head" },
    el("strong", { class: "grow" }, chText("appearance.part." + part.id) || part.id, " ",
      idChip(part)),
    el("button", { class: "ghost sm", disabled: i === 0, title: t("editor.character.up"), onclick: () => move(-1) }, "↑"),
    el("button", { class: "ghost sm", disabled: i === n - 1, title: t("editor.character.down"), onclick: () => move(1) }, "↓"),
    fresh ? el("button", { class: "ghost sm danger", title: t("editor.character.remove"),
      onclick: () => { CH.file.parts.splice(i, 1); CH.look.splice(i, 1); draw(); } }, "✕") : null));
  card.append(
    el("div", { class: "fld" }, el("label", {}, t("editor.character.name")),
      namedInput(part, CH.file.parts, "part:" + part.id, (id) => "appearance.part." + id,
        (old, id) => part.options.forEach((o) => moveText(`appearance.${old}.${o.id}`, `appearance.${id}.${o.id}`)))),
    el("div", { class: "fld" }, el("label", {}, t("editor.character.palette")),
      el("select", { onchange: (x) => { part.palette = x.target.value; pick.color = 0; draw(); } },
        el("option", { value: "", selected: !part.palette }, "— " + t("editor.character.no_palette")),
        CH.file.palettes.map((p) => el("option", { value: p.id, selected: p.id === part.palette }, p.id)))),
    el("label", { class: "check" },
      el("input", { type: "checkbox", checked: part.offered !== false, onchange: (x) => { part.offered = x.target.checked; draw(); } }),
      t("editor.character.offered")));
  const list = el("div", { class: "list" });
  part.options.forEach((o, k) => {
    const fresh = !CH.savedIds.has(`opt:${part.id}:${o.id}`);
    list.append(el("div", { class: "entry" + (pick.option === k ? " on" : ""), onclick: (e) => {
      if (["INPUT", "SELECT", "BUTTON", "OPTION"].includes(e.target.tagName)) return;
      pick.option = k; draw();
    } },
      o.sprite ? frameThumb(o.sprite, 40) : el("div", { class: "thumb letter", style: "--s:40px" }, "∅"),
      el("div", { class: "entry-txt grow" },
        el("div", { class: "btnrow" }, namedInput(o, part.options, `opt:${part.id}:${o.id}`, (id) => `appearance.${part.id}.${id}`), idChip(o)),
        spriteSelect(o.sprite, (v) => { o.sprite = v; draw(); })),
      fresh ? el("button", { class: "ghost sm danger", onclick: () => { part.options.splice(k, 1); pick.option = 0; draw(); } }, "✕") : null));
  });
  card.append(el("h3", {}, t("editor.character.options")), list,
    el("button", { class: "ghost sm", onclick: () => { part.options.push({ id: newId(part.options, "option"), sprite: "" }); draw(); } },
      icon("plus", 14), t("editor.character.add_option")));
  if (pal) {
    card.append(el("h3", {}, t("editor.character.colors")), el("div", { class: "btnrow" },
      pal.colors.map((c, k) => el("button", { class: "swatch" + (pick.color === k ? " on" : ""), style: `--c:${c.color}`,
        title: chText(`appearance.${pal.id}.${c.id}`) || c.id, onclick: () => { pick.color = k; draw(); } }))));
  }
  return card;
}

function paletteCard(pal) {
  const card = el("section", { class: "card", id: "chpal-" + pal.id });
  const users = CH.file.parts.filter((p) => p.palette === pal.id).map((p) => p.id);
  card.append(el("div", { class: "lang-head" },
    el("strong", { class: "grow" }, chText("appearance.palette." + pal.id) || pal.id, " ",
      idChip(pal)),
    el("span", { class: "hint" }, users.join(", "))));
  card.append(el("div", { class: "fld" }, el("label", {}, t("editor.character.name")),
    namedInput(pal, CH.file.palettes, "pal:" + pal.id, (id) => "appearance.palette." + id, (old, id) => {
      CH.file.parts.forEach((p) => { if (p.palette === old) p.palette = id; });
      pal.colors.forEach((c) => moveText(`appearance.${old}.${c.id}`, `appearance.${id}.${c.id}`));
    })));
  pal.colors.forEach((c, k) => {
    const fresh = !CH.savedIds.has(`col:${pal.id}:${c.id}`);
    card.append(el("div", { class: "btnrow" },
      el("input", { type: "color", value: c.color, onchange: (x) => { c.color = x.target.value; draw(); } }),
      namedInput(c, pal.colors, `col:${pal.id}:${c.id}`, (id) => `appearance.${pal.id}.${id}`),
      idChip(c),
      fresh ? el("button", { class: "ghost sm danger", onclick: () => { pal.colors.splice(k, 1); draw(); } }, "✕") : null));
  });
  card.append(el("button", { class: "ghost sm", onclick: () => { pal.colors.push({ id: newId(pal.colors, "color"), color: pal.colors.at(-1)?.color || "#808080" }); draw(); } },
    icon("plus", 14), t("editor.character.add_color")));
  return card;
}

async function saveCharacter() {
  const texts = Object.entries(CH.texts).filter(([, v]) => v.trim())
    .map(([key, text]) => ({ locale: "en", key, text: text.trim() }));
  try {
    const r = await api("/api/save", { files: [{ path: "appearance/appearance.ron", json: clean(CH.file) }], texts });
    if (!r.ok) {
      await say(t("editor.character"), (r.report?.errors || []).join("\n") || t("editor.fix_first"));
      return;
    }
  } catch (e) {
    await say(t("editor.character"), e.message);
    return;
  }
  await Promise.all([loadTexts(), loadCharacter()]);
  toast(t("editor.saved"));
  draw();
}

function drawCharacterSide() {
  const side = $("side");
  side.replaceChildren(el("div", { class: "side-head" }, el("h2", {}, t("editor.character"))));
  const list = el("div", { class: "list" });
  CH.file.parts.forEach((p, i) => list.append(el("div", { class: "entry", onclick: () => jump("chp-" + i) },
    el("div", { class: "thumb letter", style: `--s:36px;--h:${hue(p.id)}` }, String(i + 1)),
    el("div", { class: "entry-txt" }, el("div", { class: "entry-title" }, chText("appearance.part." + p.id) || p.id),
      el("div", { class: "hint mono" }, p.id)),
    el("span", { class: "chip" }, p.options.length))));
  CH.file.palettes.forEach((p) => list.append(el("div", { class: "entry", onclick: () => jump("chpal-" + p.id) },
    el("div", { class: "thumb letter", style: `--s:36px;background:${p.colors[0]?.color || "#888"}` }, ""),
    el("div", { class: "entry-txt" }, el("div", { class: "entry-title" }, chText("appearance.palette." + p.id) || p.id),
      el("div", { class: "hint mono" }, p.id)),
    el("span", { class: "chip" }, p.colors.length))));
  side.append(list);
}

function drawCharacter() {
  const p = $("panel");
  p.replaceChildren();
  const page = el("div", { class: "page" });
  const dirtyNow = characterDirty();
  page.append(el("header", { class: "page-head" },
    el("div", { class: "head-txt" }, el("div", { class: "crumb" }, "content/appearance/appearance.ron"), el("h1", {}, t("editor.character"))),
    el("div", { class: "grow" }),
    el("button", { class: "ghost", disabled: !dirtyNow, onclick: async () => { await loadCharacter(); draw(); } }, t("editor.looks.discard")),
    el("button", { class: "primary", disabled: !dirtyNow, onclick: saveCharacter }, icon("check", 16), t("editor.save"))));
  page.append(el("p", { class: "hint" }, t("editor.character.intro")));
  const dirs = el("div", { class: "seg" },
    [[-1, t("editor.character.turn")], [0, "S"], [1, "W"], [2, "N"], [3, "E"]].map(([d, label]) =>
      el("button", { class: "ghost sm" + (CH.dir === d ? " on" : ""), onclick: () => { CH.dir = d; draw(); } }, label)));
  page.append(el("section", { class: "card fx-row" }, chPreview(),
    el("div", { class: "grow" },
      el("div", { class: "fld" }, el("label", {}, t("editor.character.facing")), dirs),
      el("label", { class: "check" },
        el("input", { type: "checkbox", checked: CH.walking, onchange: (x) => { CH.walking = x.target.checked; } }),
        t("editor.character.walking")),
      el("div", { class: "btnrow" },
        el("button", { class: "ghost", onclick: chRandom }, "⚄ ", t("editor.character.random"))),
      el("p", { class: "hint" }, t("editor.character.layers_hint")))));
  page.append(el("h2", {}, t("editor.character.parts")));
  CH.file.parts.forEach((part, i) => page.append(partCard(part, i)));
  page.append(el("div", { class: "btnrow" },
    el("button", { class: "ghost", disabled: CH.file.parts.length >= 8, onclick: () => {
      CH.file.parts.push({ id: newId(CH.file.parts, "part"), palette: "", options: [{ id: "none", sprite: "" }], offered: true });
      CH.look.push({ option: 0, color: 0 });
      draw();
    } }, icon("plus", 16), t("editor.character.add_part"))));
  page.append(el("h2", {}, t("editor.character.palettes")));
  CH.file.palettes.forEach((pal) => page.append(paletteCard(pal)));
  page.append(el("div", { class: "btnrow" },
    el("button", { class: "ghost", onclick: () => { CH.file.palettes.push({ id: newId(CH.file.palettes, "palette"), colors: [{ id: "color", color: "#808080" }] }); draw(); } },
      icon("plus", 16), t("editor.character.add_palette"))));
  p.append(page);
}
