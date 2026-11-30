// Publish: on a published game (editor --live) edits go to a draft.
// This screen lists what the draft changes in plain words, publishes it to
// the running game (the server reloads it within seconds), keeps every
// publish as a version with who and when, and restores an older one.
// Changes the running zones cannot take (a map of another size, a new
// zone) ask for a restart announced to the players.

const LV = { info: null, note: "", test: null, busy: false };

async function loadLive() {
  LV.info = await api("/api/live");
  LV.test = await api("/api/test-world").catch(() => null);
}

// The test world: the draft in a server of its own, played in the browser.
async function testWorld(action) {
  LV.busy = true;
  draw();
  try {
    const r = await api("/api/test-world", { action });
    LV.test = await api("/api/test-world");
    if (action !== "stop") window.open(r.link, "_blank");
  } catch (e) {
    await say(t("editor.live.test"), e.message);
  } finally {
    LV.busy = false;
    draw();
  }
}

function testCard(may) {
  const on = !!LV.test?.running;
  return el("section", { class: "card" }, el("h3", {}, t("editor.live.test")),
    el("p", { class: "hint" }, t("editor.live.test_hint")),
    el("div", { class: "btnrow" },
      el("button", { class: "primary", disabled: !may || LV.busy, onclick: () => testWorld("start") },
        icon("play", 15), t(on ? "editor.live.test_open" : "editor.live.test_start")),
      el("button", { class: "ghost", disabled: !may || LV.busy, onclick: () => testWorld("reset") }, t("editor.live.test_reset")),
      el("button", { class: "ghost", disabled: !may || LV.busy || !on, onclick: () => testWorld("stop") }, t("editor.live.test_stop"))));
}

function liveCount() { return LV.info?.live ? LV.info.preview.changes.length : 0; }

function liveWhen(at) { return new Date(at * 1000).toLocaleString(S.uiLocale); }

async function publishDraft() {
  try {
    const r = await api("/api/publish", { note: LV.note });
    LV.note = "";
    toast(fmt("editor.live.published", { n: r.version.n }));
    await loadLive();
    draw();
    if (r.restart.length) await askRestart(r.restart);
  } catch (e) {
    await say(t("editor.live.publish"), e.message);
  }
}

// A countdown the players see, then the server restarts (maintenance).
async function askRestart(zones) {
  const minutes = el("input", { type: "number", min: 1, max: 1440, value: 10 });
  const ok = await dialog(t("editor.live.restart"), [
    el("p", { class: "hint" }, fmt("editor.live.restart_hint", { zones: zones.join(", ") })),
    el("div", { class: "fld" }, el("label", {}, t("editor.live.minutes")), minutes),
  ], [
    { label: t("editor.cancel"), value: false },
    { label: t("editor.live.schedule"), value: true, primary: true },
  ]);
  if (!ok) return;
  try {
    const r = await api("/api/live/restart", { minutes: Number(minutes.value) || 10 });
    toast(r.message);
  } catch (e) {
    await say(t("editor.live.restart"), e.message);
  }
}

async function restoreVersion(v) {
  const ok = await dialog(t("editor.live.restore"), [
    el("p", { class: "hint" }, fmt("editor.live.restore_hint", { n: v.n })),
  ], [
    { label: t("editor.cancel"), value: false },
    { label: t("editor.live.restore"), value: true, primary: true },
  ]);
  if (!ok) return;
  try {
    await api(`/api/history/${v.n}/restore`, {});
    await Promise.all([loadLive(), loadTexts(), reloadContent()]);
    toast(t("editor.live.restored"));
    draw();
  } catch (e) {
    await say(t("editor.live.restore"), e.message);
  }
}

function drawLiveSide() {
  const side = $("side");
  side.replaceChildren(el("div", { class: "side-head" }, el("h2", {}, t("editor.live.publish"))));
  const list = el("div", { class: "list" });
  for (const v of [...(LV.info?.versions || [])].reverse()) {
    list.append(el("div", { class: "entry" },
      el("div", { class: "thumb letter", style: `--s:36px;--h:${hue(String(v.n))}` }, String(v.n)),
      el("div", { class: "entry-txt" }, el("div", { class: "entry-title" }, v.note || v.who),
        el("div", { class: "hint" }, `${v.who} · ${liveWhen(v.at)}`))));
  }
  side.append(list);
}

function drawLive() {
  const p = $("panel");
  p.replaceChildren();
  const page = el("div", { class: "page" });
  if (!LV.info?.live) {
    page.append(el("p", { class: "hint" }, t("editor.live.not_live")));
    p.append(page);
    return;
  }
  const pv = LV.info.preview;
  const role = S.me?.role || "admin";
  const may = ["admin", "designer"].includes(role);
  page.append(el("header", { class: "page-head" },
    el("div", { class: "head-txt" }, el("div", { class: "crumb" }, "content-draft/ → content/"), el("h1", {}, t("editor.live.publish"))),
    el("div", { class: "grow" }),
    el("button", { class: "primary", disabled: !may || !pv.changes.length || pv.removed.length > 0 || S.report.errors.length > 0,
      onclick: publishDraft }, icon("check", 16), t("editor.live.publish"))));
  page.append(el("p", { class: "hint" }, t("editor.live.intro")));
  if (S.report.errors.length) page.append(el("p", { class: "hint warnline" }, t("editor.live.fix_first")));
  const changes = el("section", { class: "card" }, el("h3", {}, fmt("editor.live.changes", { n: pv.changes.length })));
  if (!pv.changes.length) changes.append(el("p", { class: "hint" }, t("editor.live.nothing")));
  for (const c of pv.changes) {
    changes.append(el("div", { class: "btnrow" },
      el("span", { class: "chip" + (c.what === "added" ? " ok" : "") }, t("editor.live.what." + c.what)),
      el("span", {}, c.kind, " "), el("code", {}, c.id)));
  }
  for (const r of pv.removed) {
    changes.append(el("p", { class: "hint warnline" }, fmt("editor.live.removed", { path: r })));
  }
  if (pv.restart.length) {
    changes.append(el("p", { class: "hint warnline" }, fmt("editor.live.restart_needed", { zones: pv.restart.join(", ") })));
  }
  changes.append(el("div", { class: "fld" }, el("label", {}, t("editor.live.note")),
    el("input", { value: LV.note, placeholder: t("editor.live.note_hint"), oninput: (e) => { LV.note = e.target.value; } })));
  page.append(changes);
  const hist = el("section", { class: "card" }, el("h3", {}, t("editor.live.history")));
  if (!LV.info.versions.length) hist.append(el("p", { class: "hint" }, t("editor.live.no_history")));
  for (const v of [...LV.info.versions].reverse()) {
    hist.append(el("div", { class: "card lang" },
      el("div", { class: "lang-head" },
        el("strong", { class: "grow" }, `#${v.n} `, v.note || ""),
        el("span", { class: "hint" }, `${v.who} · ${liveWhen(v.at)}`),
        el("button", { class: "ghost sm", disabled: !may, onclick: () => restoreVersion(v) }, t("editor.live.restore"))),
      v.summary.length ? el("p", { class: "hint mono" }, v.summary.join(" · ")) : null));
  }
  page.append(testCard(may), hist);
  if (may) {
    page.append(el("div", { class: "btnrow" },
      el("button", { class: "ghost", onclick: () => askRestart(pv.restart.length ? pv.restart : ["—"]) }, t("editor.live.restart"))));
  }
  p.append(page);
}
