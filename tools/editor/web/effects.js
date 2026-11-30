// Effects: bursts of particles for what happens in a fight
// (assets/effects.ron): the bursts themselves, which one shows for each
// event, and what each technique shows when cast, in flight and where it
// lands. Every burst plays in a small preview, drawn the way the game
// draws it. The client reads the file again a second after a save.

const FX = { info: null, cfg: null, saved: "" };

async function loadEffects() {
  FX.info = await api("/api/effects");
  FX.cfg = FX.info.config;
  FX.cfg.bursts ??= {};
  FX.cfg.events ??= {};
  FX.cfg.techniques ??= {};
  FX.saved = JSON.stringify(FX.cfg);
}

function effectsDirty() { return !!FX.cfg && JSON.stringify(FX.cfg) !== FX.saved; }

function burstNames() { return Object.keys(FX.cfg.bursts).sort(); }

function burstUsers(name) {
  const ev = Object.entries(FX.cfg.events).filter(([, b]) => b === name).map(([id]) => t("editor.effects.event." + id));
  const tech = Object.entries(FX.cfg.techniques)
    .filter(([, x]) => [x.cast, x.bolt, x.impact].includes(name)).map(([id]) => id);
  return [...ev, ...tech];
}

async function saveEffects() {
  try {
    await api("/api/effects", FX.cfg);
  } catch (e) {
    await say(t("editor.effects"), e.message);
    return;
  }
  await loadEffects();
  toast(t("editor.effects.saved"));
  draw();
}

// Plays bursts on a small isometric patch: `shots` is a list of
// { name, from, to, travel } in tiles; a bolt flies from `from` to `to`.
function fxPreview(shots, w = 220, h = 120) {
  const canvas = el("canvas", { width: w, height: h, class: "fx-preview" });
  const ctx = canvas.getContext("2d");
  const TW = 64, TH = 32;
  const screen = (x, y) => [w / 2 + (x - y) * TW / 2, h * 0.62 + (x + y) * TH / 2];
  let parts = [], bolts = [], start = 0, frame = 0;
  const burst = (name, at, lift, now) => {
    const b = FX.cfg.bursts[name];
    if (!b) return;
    for (let i = 0; i < Math.min(b.count, 64); i++) {
      const a = Math.random() * Math.PI * 2, v = b.speed / 100 * (0.35 + 0.65 * Math.random());
      parts.push({ at, vel: [Math.cos(a) * v, Math.sin(a) * v], lift, rise: (b.rise || 0) * (0.6 + 0.4 * Math.random()),
        g: b.gravity || 0, born: now, life: b.life * (0.7 + 0.3 * Math.random()), size: b.size,
        color: b.colors[Math.floor(Math.random() * b.colors.length)] || "#ffffff" });
    }
  };
  const fire = (now) => {
    parts = []; bolts = []; start = now;
    for (const s of shots) {
      if (s.cast) burst(s.cast, s.from, 22, now);
      if (s.bolt && s.travel > 0) bolts.push({ ...s, born: now, last: -1e9 });
      else if (s.impact) burst(s.impact, s.to, 22, now);
      if (s.name) burst(s.name, s.from, s.lift ?? 22, now);
    }
  };
  const tick = (now) => {
    if (!canvas.isConnected && frame) return;
    frame = requestAnimationFrame(tick);
    if (!start || now - start > 1600) fire(now);
    ctx.clearRect(0, 0, w, h);
    // The ground: a few tiles.
    ctx.strokeStyle = "rgba(127,127,127,.35)";
    for (let x = -2; x <= 2; x++) for (let y = -2; y <= 2; y++) {
      const [cx, cy] = screen(x, y);
      ctx.beginPath(); ctx.moveTo(cx, cy - TH / 2); ctx.lineTo(cx + TW / 2, cy); ctx.lineTo(cx, cy + TH / 2); ctx.lineTo(cx - TW / 2, cy); ctx.closePath(); ctx.stroke();
    }
    bolts = bolts.filter((b) => {
      const k = Math.min(1, (now - b.born) / b.travel);
      const head = [b.from[0] + (b.to[0] - b.from[0]) * k, b.from[1] + (b.to[1] - b.from[1]) * k];
      if (now - b.last >= 35) { b.last = now; burst(b.bolt, head, 22, now); }
      const bb = FX.cfg.bursts[b.bolt];
      if (bb) { const [sx, sy] = screen(...head); const s = bb.size * 2; ctx.fillStyle = bb.colors[0]; ctx.fillRect(sx - s / 2, sy - 22 - s / 2, s, s); }
      if (k >= 1) { if (b.impact) burst(b.impact, b.to, 22, now); return false; }
      return true;
    });
    parts = parts.filter((p) => {
      const age = now - p.born;
      if (age >= p.life) return false;
      const s = age / 1000, fade = 1 - age / p.life;
      const [sx, sy] = screen(p.at[0] + p.vel[0] * s, p.at[1] + p.vel[1] * s);
      const lift = Math.max(0, p.lift + p.rise * s - p.g * s * s / 2);
      const size = p.size * (0.5 + fade / 2);
      ctx.globalAlpha = fade; ctx.fillStyle = p.color;
      ctx.fillRect(sx - size / 2, sy - lift - size / 2, size, size);
      ctx.globalAlpha = 1;
      return true;
    });
  };
  frame = requestAnimationFrame(tick);
  return canvas;
}

function burstSelect(value, onchange) {
  return el("select", { onchange: (x) => onchange(x.target.value) },
    el("option", { value: "", selected: !value }, "— " + t("editor.effects.none")),
    burstNames().map((n) => el("option", { value: n, selected: n === value }, n)));
}

function numField(label, value, min, max, set, hint) {
  return el("div", { class: "fld" }, el("label", {}, label),
    el("input", { type: "number", min, max, value,
      onchange: (x) => { set(Math.max(min, Math.min(max, Math.round(Number(x.target.value) || 0)))); draw(); } }),
    hint ? el("p", { class: "hint" }, hint) : null);
}

function burstCard(name) {
  const b = FX.cfg.bursts[name];
  const used = burstUsers(name);
  const L = FX.info.limits;
  const card = el("section", { class: "card", id: "burst-" + name });
  card.append(el("div", { class: "lang-head" },
    el("strong", { class: "grow mono" }, name),
    el("button", { class: "ghost sm danger", disabled: used.length > 0,
      title: used.length ? t("editor.effects.in_use") + ": " + used.join(", ") : t("editor.effects.remove"),
      onclick: () => { delete FX.cfg.bursts[name]; draw(); } }, "✕")));
  const colors = el("div", { class: "btnrow" });
  b.colors.forEach((c, i) => colors.append(
    el("input", { type: "color", value: c, onchange: (x) => { b.colors[i] = x.target.value; draw(); } }),
    b.colors.length > 1 ? el("button", { class: "ghost sm danger", onclick: () => { b.colors.splice(i, 1); draw(); } }, "✕") : null));
  if (b.colors.length < L.colors) {
    colors.append(el("button", { class: "ghost sm", onclick: () => { b.colors.push(b.colors.at(-1)); draw(); } }, icon("plus", 14)));
  }
  card.append(el("div", { class: "fx-row" },
    fxPreview([{ name, from: [0, 0], lift: 22 }]),
    el("div", { class: "grow" },
      el("div", { class: "fld" }, el("label", {}, t("editor.effects.colors")), colors),
      numField(t("editor.effects.count"), b.count, 1, L.count, (v) => (b.count = v)),
      numField(t("editor.effects.size"), b.size, 1, L.size, (v) => (b.size = v)),
      numField(t("editor.effects.speed"), b.speed, 0, L.speed, (v) => (b.speed = v), t("editor.effects.speed_hint")),
      numField(t("editor.effects.rise"), b.rise, -L.rise, L.rise, (v) => (b.rise = v), t("editor.effects.rise_hint")),
      numField(t("editor.effects.gravity"), b.gravity, 0, L.gravity, (v) => (b.gravity = v)),
      numField(t("editor.effects.life"), b.life, L.life[0], L.life[1], (v) => (b.life = v), t("editor.effects.life_hint")),
      el("label", { class: "check" },
        el("input", { type: "checkbox", checked: b.glow, onchange: (x) => { b.glow = x.target.checked; draw(); } }),
        t("editor.effects.glow")))));
  return card;
}

async function addBurst() {
  const named = nameWithId("", t("editor.name"));
  const ok = await dialog(t("editor.effects.add_burst"), [
    el("div", { class: "fld" }, el("label", {}, t("editor.name")), named.input, named.line),
  ], [
    { label: t("editor.cancel"), value: false },
    { label: t("editor.effects.add_burst"), value: true, primary: true },
  ], { validate: () => !!named.id() && !FX.cfg.bursts[named.id()] });
  if (!ok) return;
  const id = named.id();
  FX.cfg.bursts[id] = { count: 8, colors: ["#ffffff"], size: 3, speed: 150, rise: 60, gravity: 300, life: 400, glow: true };
  draw();
  jump("burst-" + id);
}

function techniqueCard(id) {
  const x = FX.cfg.techniques[id];
  const known = FX.info.techniques.includes(id);
  const card = el("section", { class: "card", id: "fxt-" + id });
  card.append(el("div", { class: "lang-head" },
    el("div", { class: "grow" }, el("strong", { class: "mono" }, id),
      known ? null : el("div", { class: "hint warnline" }, t("editor.effects.unknown_technique"))),
    el("button", { class: "ghost sm danger", title: t("editor.effects.remove"), onclick: () => { delete FX.cfg.techniques[id]; draw(); } }, "✕")));
  const pick = (key, label) => el("div", { class: "fld" }, el("label", {}, label),
    burstSelect(x[key], (v) => { x[key] = v; draw(); }));
  card.append(el("div", { class: "fx-row" },
    fxPreview([{ cast: x.cast, bolt: x.bolt, impact: x.impact, travel: x.travel, from: [-1.5, 1.5], to: [1.5, -1.5] }]),
    el("div", { class: "grow" },
      pick("cast", t("editor.effects.cast")),
      pick("bolt", t("editor.effects.bolt")),
      numField(t("editor.effects.travel"), x.travel, 0, FX.info.limits.travel, (v) => (x.travel = v), t("editor.effects.travel_hint")),
      pick("impact", t("editor.effects.impact")))));
  return card;
}

function drawEffectsSide() {
  const side = $("side");
  side.replaceChildren(el("div", { class: "side-head" }, el("h2", {}, t("editor.effects"))));
  const list = el("div", { class: "list" });
  const entry = (anchor, title, n) => list.append(el("div", { class: "entry", onclick: () => jump(anchor) },
    el("div", { class: "thumb letter", style: `--s:36px;--h:${hue(anchor)}` }, icon("sparkle", 18)),
    el("div", { class: "entry-txt" }, el("div", { class: "entry-title" }, title)),
    el("span", { class: "chip" + (n ? "" : " warn") }, n)));
  entry("fx-events", t("editor.effects.events"), Object.keys(FX.cfg.events).length);
  entry("fx-techniques", t("editor.effects.techniques"), Object.keys(FX.cfg.techniques).length);
  entry("fx-bursts", t("editor.effects.bursts"), burstNames().length);
  side.append(list);
}

function drawEffects() {
  const p = $("panel");
  p.replaceChildren();
  const page = el("div", { class: "page" });
  const dirtyNow = effectsDirty();
  page.append(el("header", { class: "page-head" },
    el("div", { class: "head-txt" }, el("div", { class: "crumb" }, "assets/effects.ron"), el("h1", {}, t("editor.effects"))),
    el("div", { class: "grow" }),
    el("button", { class: "ghost", disabled: !dirtyNow, onclick: () => { FX.cfg = JSON.parse(FX.saved); draw(); } }, t("editor.looks.discard")),
    el("button", { class: "primary", disabled: !dirtyNow, onclick: saveEffects }, icon("check", 16), t("editor.save"))));
  page.append(el("p", { class: "hint" }, t("editor.effects.intro")));
  if (FX.info.warnings.length) {
    page.append(el("section", { class: "card" }, FX.info.warnings.map((w) => el("p", { class: "hint warnline" }, w))));
  }
  const events = el("div", { id: "fx-events" }, el("h2", {}, t("editor.effects.events")));
  for (const ev of FX.info.events) {
    const b = FX.cfg.events[ev];
    events.append(el("section", { class: "card" }, el("div", { class: "fx-row" },
      b ? fxPreview([{ name: b, from: [0, 0], lift: ["death", "heal", "revive", "buff"].includes(ev) ? 4 : 22 }], 160, 90) : null,
      el("div", { class: "grow" },
        el("div", { class: "fld" }, el("label", {}, t("editor.effects.event." + ev)),
          burstSelect(b, (v) => { if (v) FX.cfg.events[ev] = v; else delete FX.cfg.events[ev]; draw(); }))))));
  }
  const techniques = el("div", { id: "fx-techniques" }, el("h2", {}, t("editor.effects.techniques")),
    el("p", { class: "hint" }, t("editor.effects.techniques_hint")));
  for (const id of Object.keys(FX.cfg.techniques).sort()) techniques.append(techniqueCard(id));
  const free = FX.info.techniques.filter((id) => !FX.cfg.techniques[id]);
  const pick = el("select", {}, free.map((id) => el("option", { value: id }, id)));
  techniques.append(el("div", { class: "btnrow" }, pick,
    el("button", { class: "ghost", disabled: !free.length,
      onclick: () => { FX.cfg.techniques[pick.value] = { cast: "", bolt: "", impact: "", travel: 0 }; draw(); jump("fxt-" + pick.value); } },
    icon("plus", 16), t("editor.effects.add_technique"))));
  const bursts = el("div", { id: "fx-bursts" }, el("h2", {}, t("editor.effects.bursts")));
  for (const name of burstNames()) bursts.append(burstCard(name));
  bursts.append(el("div", { class: "btnrow" },
    el("button", { class: "ghost", onclick: addBurst }, icon("plus", 16), t("editor.effects.add_burst"))));
  page.append(events, techniques, bursts);
  p.append(page);
}
