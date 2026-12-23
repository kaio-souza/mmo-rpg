//! Wiring of `client-ui`: theme and fonts from `assets/` (the theme file
//! is checked every second and reloaded when it changes: no rebuild), the
//! key map from the user folder, and the HUD model built from `WorldState`.

use crate::graphics::NamePlace;
use crate::hotbar::{Bind, Hotbar};
use crate::text::Texts;
use base::ItemKind;
use base::{Arg, EntityId, Fixed};
use base::{Attribute, Locale, Look, TextRef, TilePos};
use client_render::{Camera, RenderConfig, tile_to_screen};
use client_state::TICK_MS;
use client_state::WorldState;
use client_ui::{
    BagSlot, Dot, Figure, FloatKind, FloatText, Fonts, HotbarSlot, HudModel, KeyMap, LineKind, LogLine,
    LookList, MarkerKind, MenuButton, MenuWindow, Minimap, Overhead, QuestModel, SheetModel, TargetModel, Ui,
    UiText, load_theme, read_game_theme,
};
use protocol::{DeviceToken, EntityKind, EntityName, ObjectiveView, QuestMarker, QuestState, TILE_BLOCKS};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::{Duration, SystemTime};
use tracing::{info, warn};
use web_time::Instant;

const CHECK_EVERY: Duration = Duration::from_secs(1);
/// Lines kept in the log.
const LOG_KEEP: usize = 200;
/// Tiles on each side of the minimap.
const MINIMAP_SIDE: u16 = 48;

pub struct Assets {
    dir: PathBuf,
    /// `--theme`: wins over the game's theme.
    forced: Option<String>,
    /// The theme last loaded.
    theme: String,
    locale: Locale,
    stamp: Option<SystemTime>,
    checked: Instant,
}

impl Assets {
    pub fn new(dir: PathBuf, forced: Option<String>, locale: Locale) -> Assets {
        let mut a = Assets {
            dir,
            forced,
            theme: client_ui::FALLBACK_THEME.into(),
            locale,
            stamp: None,
            checked: Instant::now(),
        };
        a.theme = a.wanted_theme();
        a
    }

    /// `--theme`, else the theme `assets/theme.ron` names (set in the
    /// editor), else the fallback.
    fn wanted_theme(&self) -> String {
        if let Some(t) = &self.forced {
            return t.clone();
        }
        let path = self.dir.join(client_ui::GAME_THEME_FILE);
        match client_ui::defaults::read_to_string(&self.dir, client_ui::GAME_THEME_FILE)
            .ok_or_else(|| "no theme.ron in the game or the kit".to_owned())
            .and_then(|t| read_game_theme(&t).map_err(|e| e.to_string()))
        {
            Ok(id) => id,
            Err(e) => {
                warn!(path = %path.display(), "game theme not read, using {}: {e}", client_ui::FALLBACK_THEME);
                client_ui::FALLBACK_THEME.into()
            }
        }
    }

    fn theme_path(&self) -> PathBuf {
        self.dir.join("themes").join(format!("{}.ron", self.theme))
    }

    /// Theme and fonts; `None` if the theme file is missing or broken.
    fn load(&mut self) -> Option<(client_ui::UiTheme, Fonts)> {
        let path = self.theme_path();
        self.stamp = client_files::modified(&path);
        let rel = format!("themes/{}.ron", self.theme);
        let Some(text) = client_ui::defaults::read_to_string(&self.dir, &rel) else {
            warn!(path = %path.display(), "theme not read: not in the game or the kit");
            return None;
        };
        let theme = match load_theme(&text) {
            Ok(t) => t,
            Err(e) => {
                warn!(path = %path.display(), "{e}");
                return None;
            }
        };
        let dir = self.dir.clone();
        let (fonts, problems) = Fonts::load(&theme, self.locale.code(), &mut |p: &str| {
            client_ui::defaults::read(&dir, p)
        });
        for p in problems {
            warn!("{p}");
        }
        info!(theme = %theme.id, "theme loaded");
        Some((theme, fonts))
    }

    /// The interface with the game's theme, or the built-in one when the
    /// game has none that loads.
    pub fn ui(&mut self) -> Result<Ui, String> {
        let (theme, fonts) = match self.load() {
            Some(loaded) => loaded,
            None => {
                let text = kit::text(&format!("themes/{}.ron", client_ui::FALLBACK_THEME))
                    .ok_or("the kit has no default theme")?;
                let theme = load_theme(text).map_err(|e| format!("built-in theme: {e}"))?;
                let (fonts, _) = Fonts::load(&theme, "en", &mut |_| None);
                (theme, fonts)
            }
        };
        Ok(Ui::new(theme, fonts, UiText::new(self.locale)))
    }

    /// Another language: its fonts (CJK faces differ) and interface texts.
    pub fn set_locale(&mut self, locale: Locale, ui: &mut Ui) {
        self.locale = locale;
        if let Some((theme, fonts)) = self.load() {
            ui.set_theme(theme, fonts);
        }
        ui.set_text(UiText::new(locale));
    }

    /// Reloads the theme when its file changed on disk or the game's theme
    /// (`assets/theme.ron`) changed.
    pub fn reload_if_changed(&mut self, ui: &mut Ui) {
        if self.checked.elapsed() < CHECK_EVERY {
            return;
        }
        self.checked = Instant::now();
        // The editor may switch the game to another theme.
        let wanted = self.wanted_theme();
        let switched = wanted != self.theme;
        if switched {
            self.theme = wanted;
        }
        let stamp = client_files::modified(self.theme_path());
        if stamp.is_some()
            && (switched || stamp != self.stamp)
            && let Some((theme, fonts)) = self.load()
        {
            ui.set_theme(theme, fonts);
        }
    }
}

/// The user folder: `~/.config/<game>/` on Linux, `%APPDATA%\<game>\`
/// on Windows, `<game>` being [`client_ui::game_id`].
pub fn config_dir() -> Option<PathBuf> {
    client_files::config_base().map(|b| b.join(client_ui::game_id()))
}

/// `login.ron` in the user folder: the server list (the official one
/// first), the language, the account name if "remember account" was on,
/// and this device's token per server and account. Never the
/// password. Readable only by its owner on Unix.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct LoginConfig {
    pub servers: Vec<String>,
    pub account: Option<String>,
    pub locale: Option<String>,
    /// `"server|account"` → token in hex.
    pub devices: BTreeMap<String, String>,
}

impl LoginConfig {
    pub fn load() -> LoginConfig {
        let Some(path) = config_dir().map(|d| d.join("login.ron")) else {
            return LoginConfig::default();
        };
        match client_files::read_to_string(&path) {
            Ok(text) => ron::from_str(&text).unwrap_or_else(|e| {
                warn!(path = %path.display(), "{e}");
                LoginConfig::default()
            }),
            Err(_) => LoginConfig::default(),
        }
    }

    pub fn save(&self) {
        let Some(dir) = config_dir() else { return };
        let text = match ron::ser::to_string_pretty(self, ron::ser::PrettyConfig::default()) {
            Ok(t) => t,
            Err(e) => return warn!("login.ron: {e}"),
        };
        let written = client_files::create_dir_all(&dir)
            .and_then(|()| client_files::write_private(dir.join("login.ron"), &text));
        if let Err(e) = written {
            warn!(dir = %dir.display(), "cannot save login.ron: {e}");
        }
    }

    fn device_key(server: &str, account: &str) -> String {
        format!("{}|{}", server.trim(), account.trim().to_ascii_lowercase())
    }

    pub fn device(&self, server: &str, account: &str) -> Option<DeviceToken> {
        let hex = self.devices.get(&Self::device_key(server, account))?;
        let bytes = from_hex(hex)?;
        Some(DeviceToken(bytes.try_into().ok()?))
    }

    pub fn set_device(&mut self, server: &str, account: &str, token: &DeviceToken) {
        self.devices
            .insert(Self::device_key(server, account), to_hex(&token.0));
    }
}

fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn from_hex(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) {
        return None;
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok())
        .collect()
}

/// `keybinds.ron` in the user folder; missing file: the defaults.
pub fn key_map() -> KeyMap {
    let Some(path) = config_dir().map(|d| d.join("keybinds.ron")) else {
        return KeyMap::default();
    };
    match client_files::read_to_string(&path) {
        Ok(text) => {
            let (map, problems) = KeyMap::load(&text);
            for p in problems {
                warn!(path = %path.display(), "{p}");
            }
            map
        }
        Err(_) => KeyMap::default(),
    }
}

/// The log of the HUD: System messages, combat, chat, errors.
#[derive(Default)]
pub struct Log {
    pub lines: Vec<LogLine>,
    /// System messages that arrived since the last frame (System window).
    pub system_new: Vec<String>,
    /// Errors that arrived since the last frame (shown over the hotbar).
    pub error_new: Vec<String>,
}

impl Log {
    pub fn push(&mut self, kind: LineKind, text: String) {
        if kind == LineKind::System {
            self.system_new.push(text.clone());
        }
        if kind == LineKind::Error {
            self.error_new.push(text.clone());
        }
        self.lines.push(LogLine { kind, text });
        if self.lines.len() > LOG_KEEP {
            self.lines.drain(..self.lines.len() - LOG_KEEP);
        }
    }
}

/// `0xRRGGBB` as a color.
fn rgb(c: u32) -> client_ui::Color {
    let ch = |shift: u32| ((c >> shift) & 0xff) as f32 / 255.0;
    [ch(16), ch(8), ch(0), 1.0]
}

/// The rows of the creation screen (names from the text pack): for each
/// part offered, its options when one of them is drawn, and its palette
/// when the part is drawn or is the first (it tints the placeholder). A
/// row with one choice is left out.
pub fn look_lists(state: &WorldState, texts: &Texts) -> Vec<LookList> {
    let name = |id| texts.show(&TextRef::new(id));
    let mut rows = Vec::new();
    for (i, part) in state.appearances().parts.iter().enumerate() {
        if !part.offered {
            continue;
        }
        let drawn = part.options.iter().any(|o| !o.sprite.is_empty());
        // Only the options with art are offered: one without a sprite
        // draws nothing (or the placeholder), so it is no real choice.
        // Except a part's single option without art past the first part:
        // that is "none" (no clothes over a top and legs), a real choice.
        let bare: Vec<usize> = (0..part.options.len())
            .filter(|&k| part.options[k].sprite.is_empty())
            .collect();
        let shown: Vec<usize> = (0..part.options.len())
            .filter(|&k| !part.options[k].sprite.is_empty() || (i > 0 && bare.len() == 1 && bare[0] == k))
            .collect();
        if drawn && shown.len() > 1 {
            rows.push(LookList {
                part: i,
                color: false,
                label: name(part.name),
                names: shown.iter().map(|&k| name(part.options[k].name)).collect(),
                colors: Vec::new(),
                index: shown.iter().map(|&k| u8::try_from(k).unwrap_or(0)).collect(),
            });
        }
        if let Some(palette) = part
            .palette
            .filter(|_| (drawn || i == 0) && part.colors.len() > 1)
        {
            rows.push(LookList {
                part: i,
                color: true,
                label: name(palette),
                names: part.colors.iter().map(|c| name(c.name)).collect(),
                colors: part.colors.iter().map(|c| rgb(c.color)).collect(),
                index: Vec::new(),
            });
        }
    }
    rows
}

/// Drawn for a player whose first part has no sprite (see `look_layers`).
pub const PLAYER_SPRITE: &str = "player";

/// The tone a part of `look` takes (`None`: no palette).
fn tone(part: &protocol::PartInfo, look: Look, i: usize) -> Option<u32> {
    let at = usize::from(look.part(i).color);
    part.colors.get(at).or(part.colors.first()).map(|c| c.color)
}

/// The sprites of a look, bottom first, each with the tone that tints it
/// (`None`: as drawn): every part's chosen option in its colour; an option
/// without a sprite draws nothing. When the first part's option has no
/// sprite, the game's `player` sprite stands in: in the part's colour
/// when no option of it has art (the whole figure is then a
/// placeholder), else as drawn, since it is a finished character a tint
/// would recolour whole. The world view, the creation preview and the
/// character list all draw these, so the preview is the character.
pub fn look_layers(state: &WorldState, look: Look) -> Vec<(&str, Option<u32>)> {
    worn_layers(state, look, &[])
}

/// `look_layers` with pieces worn on parts: each of `worn` is a part's
/// index, the piece's sprite and whether it takes the colour the wearer
/// chose for that part (else it is drawn as it is), in the part's place.
pub fn worn_layers<'a>(
    state: &'a WorldState,
    look: Look,
    worn: &[(usize, &'a str, bool)],
) -> Vec<(&'a str, Option<u32>)> {
    let parts = &state.appearances().parts;
    let mut out = Vec::with_capacity(parts.len());
    for (i, part) in parts.iter().enumerate() {
        if let Some(&(_, sprite, tinted)) = worn.iter().rev().find(|w| w.0 == i) {
            out.push((sprite, if tinted { tone(part, look, i) } else { None }));
            continue;
        }
        let at = usize::from(look.part(i).option);
        let sprite = part
            .options
            .get(at)
            .or(part.options.first())
            .map_or("", |o| o.sprite.as_str());
        let tone = tone(part, look, i);
        if !sprite.is_empty() {
            out.push((sprite, tone));
        } else if i == 0 {
            let layered = part.options.iter().any(|o| !o.sprite.is_empty());
            out.push((PLAYER_SPRITE, tone.filter(|_| !layered)));
        }
    }
    if out.is_empty() {
        out.push((PLAYER_SPRITE, None));
    }
    out
}

/// A look as the game draws it; `None` before the parts arrive.
pub fn figure_of(state: &WorldState, gfx: &crate::graphics::Graphics, look: Look) -> Option<Figure> {
    let parts = &state.appearances().parts;
    let first = parts.first()?;
    let layers = look_layers(state, look)
        .into_iter()
        .filter_map(|(name, tone)| {
            Some(client_ui::FigureLayer {
                sprite: gfx.sheet_sprite(name)?,
                tint: tone.map_or([1.0; 4], rgb),
            })
        })
        .collect();
    // The placeholder: the first part's colour is the skin, the next
    // tinted part the hair.
    let hair = parts
        .iter()
        .enumerate()
        .skip(1)
        .find(|(_, p)| p.palette.is_some())
        .and_then(|(i, p)| tone(p, look, i))
        .map(rgb);
    Some(Figure {
        layers,
        body: client_ui::PLACEHOLDER_BODY,
        skin: tone(first, look, 0).map_or([0.5, 0.5, 0.5, 1.0], rgb),
        hair,
        broad: look.part(0).option % 2 == 1,
    })
}

/// Colour of a look's first part (the skin) in the world view (`None`:
/// parts not here yet, or no palette).
pub fn skin_of(state: &WorldState, look: Look) -> Option<u32> {
    tone(state.appearances().parts.first()?, look, 0)
}

fn name_of(state: &WorldState, texts: &Texts, name: &EntityName) -> String {
    let _ = state;
    match name {
        EntityName::Player(n) => n.as_str().to_owned(),
        EntityName::Npc(t) | EntityName::Monster(t) | EntityName::Node(t) => texts.show(&TextRef::new(*t)),
    }
}

pub fn entity_name(state: &WorldState, texts: &Texts, id: base::EntityId) -> String {
    state
        .entity(id)
        .map_or_else(|| format!("#{}", id.get()), |e| name_of(state, texts, &e.name))
}

/// Label of a key for the hotbar (`Digit1` → `1`).
pub fn key_label(code: &str) -> String {
    code.strip_prefix("Digit")
        .or_else(|| code.strip_prefix("Key"))
        .unwrap_or(code)
        .to_owned()
}

/// Seconds of `ticks`, with one decimal (`7.5`).
fn seconds(ticks: f64) -> Arg {
    Arg::Fixed(Fixed::from_millis(
        (ticks * TICK_MS).round().min(f64::from(i32::MAX)) as i32,
    ))
}

/// The hotbar slot of a technique: name, tooltip, cooldown and whether it
/// can be used now.
/// What a hotbar slot holds: the techniques of the sheet, in order, then
/// the usable consumables of the backpack (phase 7).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HotbarEntry {
    Technique(base::TechniqueId),
    /// `(backpack slot holding it, item)`; `None`: none left, the slot
    /// stays in the bar, dimmed, until more arrive.
    Item(Option<u16>, base::ItemId),
}

/// The entry of hotbar slot `i`, the same way the model and the keys see it:
/// the player's layout, with techniques the character knows and
/// consumables found in the backpack.
pub fn hotbar_entry(state: &WorldState, bar: &Hotbar, i: usize) -> Option<HotbarEntry> {
    match bar.get(i)? {
        Bind::Technique(t) => {
            let t = base::TechniqueId::new(t);
            let known = state.stats()?.techniques.iter().any(|(x, _)| *x == t);
            known.then_some(HotbarEntry::Technique(t))
        }
        Bind::Item(item) => {
            let item = base::ItemId::new(item);
            state.item(item)?.use_effect?;
            let slot = state.inventory().and_then(|inv| {
                inv.slots
                    .iter()
                    .position(|s| s.as_ref().is_some_and(|s| s.item == item))
                    .and_then(|p| u16::try_from(p).ok())
            });
            Some(HotbarEntry::Item(slot, item))
        }
    }
}

/// What a backpack slot holds, as a hotbar binding, if it can go there.
pub fn bag_bind(state: &WorldState, slot: u16) -> Option<Bind> {
    let held = state.inventory()?.slots.get(usize::from(slot))?.as_ref()?;
    state.item(held.item)?.use_effect?;
    Some(Bind::Item(held.item.get()))
}

/// A consumable in the hotbar (phase 7).
fn hotbar_item(
    state: &WorldState,
    texts: &Texts,
    ui: &UiText,
    slot: u16,
    item: base::ItemId,
    now_ms: f64,
    gfx: &crate::graphics::Graphics,
) -> Option<HotbarSlot> {
    let _ = slot;
    let def = state.item(item)?;
    let use_effect = def.use_effect?;
    let count = state
        .inventory()
        .and_then(|i| {
            i.slots
                .iter()
                .flatten()
                .filter(|s| s.item == item)
                .map(|s| s.qty)
                .reduce(u32::saturating_add)
        })
        .unwrap_or(0);
    // Nothing left: the slot shows as empty (the bar forgets it on its next sync).
    if count == 0 {
        return None;
    }
    let mut tooltip = vec![texts.show(&TextRef::new(def.description))];
    if use_effect.hp > 0 {
        tooltip.push(ui.t_args("ui.item.use_hp", &[Arg::Int(i64::from(use_effect.hp))]));
    }
    if use_effect.vigor > 0 {
        tooltip.push(ui.t_args("ui.item.use_vigor", &[Arg::Int(i64::from(use_effect.vigor))]));
    }
    if use_effect.revive_permille > 0 {
        tooltip.push(ui.t_args(
            "ui.item.use_revive",
            &[Arg::Int(i64::from(use_effect.revive_permille / 10))],
        ));
    }
    if use_effect.cooldown_ticks > 0 {
        tooltip.push(ui.t_args(
            "ui.tip.cooldown",
            &[seconds(f64::from(use_effect.cooldown_ticks))],
        ));
    }
    tooltip.push(ui.t_args("ui.hotbar.count", &[Arg::Int(i64::from(count))]));
    // The same sweep and countdown as a technique.
    let left = state.item_cooldown_left_ms(item, now_ms);
    let total = (f64::from(use_effect.cooldown_ticks) * TICK_MS)
        .max(left)
        .max(1.0);
    Some(HotbarSlot {
        name: texts.show(&TextRef::new(def.name)),
        tooltip,
        cooldown: (left / total) as f32,
        cooldown_text: (left > 0.0).then(|| format!("{:.0}", (left / 1000.0).ceil())),
        usable: count > 0,
        icon: gfx.icon_uv(state.icon_name(def.icon), "generic_item"),
        count: Some(count.to_string()),
    })
}

fn hotbar_slot(
    state: &WorldState,
    texts: &Texts,
    ui: &UiText,
    (t, level): (base::TechniqueId, u8),
    has_target: bool,
    now_ms: f64,
    gfx: &crate::graphics::Graphics,
) -> Option<HotbarSlot> {
    let info = state.technique_info(t)?;
    let s = state.stats()?;
    let mut tooltip = vec![
        ui.t_args("ui.technique.level", &[Arg::Int(i64::from(level))]),
        texts.show(&TextRef::new(info.description)),
    ];
    let grown = |base: u32| {
        base.saturating_add(
            info.growth_permille
                .saturating_mul(u32::from(level.saturating_sub(1))),
        )
    };
    // Support needs no enemy; a heal falls back on oneself.
    let support = info.heal_permille > 0 || info.revive_permille > 0 || info.buff_ticks > 0;
    let has_target = has_target || support;
    if info.damage_permille > 0 {
        let damage = grown(info.damage_permille);
        tooltip.push(ui.t_args("ui.technique.damage", &[Arg::Int(i64::from(damage / 10))]));
    }
    if info.heal_permille > 0 {
        let heal = grown(info.heal_permille).min(1000);
        tooltip.push(ui.t_args("ui.technique.heal", &[Arg::Int(i64::from(heal / 10))]));
    }
    if info.buff_ticks > 0 {
        // The vow; faith (through light) adds to it on the server.
        tooltip.push(ui.t_args(
            "ui.technique.buff_defense",
            &[
                Arg::Int(i64::from(grown(info.buff_permille) / 10)),
                seconds(f64::from(info.buff_ticks)),
            ],
        ));
    }
    if info.revive_permille > 0 {
        tooltip.push(ui.t_args(
            "ui.technique.revive",
            &[Arg::Int(i64::from(info.revive_permille / 10))],
        ));
    }
    if info.vigor > 0 {
        tooltip.push(ui.t_args("ui.technique.vigor", &[Arg::Int(i64::from(info.vigor))]));
    }
    if info.mp > 0 {
        tooltip.push(ui.t_args("ui.technique.mp", &[Arg::Int(i64::from(info.mp))]));
    }
    tooltip.push(ui.t_args("ui.tip.cooldown", &[seconds(f64::from(info.cooldown_ticks))]));
    tooltip.push(ui.t_args("ui.technique.range", &[Arg::Int(i64::from(info.range))]));
    let fits = state.weapon_fits(t);
    if !fits {
        tooltip.push(match info.proficiency.and_then(|p| state.proficiency_info(p)) {
            Some(p) => ui.t_args(
                "ui.technique.needs_weapon",
                &[Arg::Str(texts.show(&TextRef::new(p.name)))],
            ),
            None => ui.t("ui.technique.needs_hands"),
        });
    }
    if !has_target {
        tooltip.push(ui.t("ui.technique.no_target"));
    }
    let left = state.cooldown_left_ms(t, now_ms);
    let total = (f64::from(info.cooldown_ticks) * TICK_MS).max(left).max(1.0);
    Some(HotbarSlot {
        name: texts.show(&TextRef::new(info.name)),
        tooltip,
        cooldown: (left / total) as f32,
        cooldown_text: (left > 0.0).then(|| format!("{:.0}", (left / 1000.0).ceil())),
        usable: left <= 0.0 && s.vigor >= info.vigor && s.mp >= info.mp && has_target && fits,
        icon: gfx.icon_uv(state.icon_name(info.icon), "generic_technique"),
        count: None,
    })
}

/// The hidden bonus of a piece once appraised (`+3 Strength +1 Agility`).
/// A title's description and what it gives, for its tooltip.
fn title_tip(state: &WorldState, texts: &Texts, ui: &UiText, t: base::TitleId) -> Vec<String> {
    use protocol::TitleBonusInfo as B;
    let mut lines: Vec<String> = state
        .title_info(t)
        .and_then(|i| i.description)
        .map(|d| texts.show(&TextRef::new(d)))
        .into_iter()
        .collect();
    let int = |v: u16| Arg::Int(i64::from(v));
    let until = |key: &str, v: u16, level: Option<u8>| match level {
        Some(l) => ui.t_args(&format!("{key}_until"), &[int(v), Arg::Int(i64::from(l))]),
        None => ui.t_args(key, &[int(v)]),
    };
    for b in state.title_bonuses(t) {
        lines.push(match b {
            B::Attribute(a, v) => ui.t_args(
                "ui.bonus.attribute",
                &[int(*v), Arg::Str(attribute_label(ui, *a))],
            ),
            B::MaxHp(v) => ui.t_args("ui.bonus.max_hp", &[Arg::Int(i64::from(*v))]),
            B::MaxVigor(v) => ui.t_args("ui.bonus.max_vigor", &[Arg::Int(i64::from(*v))]),
            B::DamagePercent(v, l) => until("ui.bonus.damage", *v, *l),
            B::XpPercent(v, l) => until("ui.bonus.xp", *v, *l),
            B::MaxMpPercent(v, l) => until("ui.bonus.max_mp", *v, *l),
            B::LastStand(secs) => ui.t_args("ui.bonus.last_stand", &[Arg::Int(i64::from(*secs))]),
            B::Special(name, v) => ui.t_args(
                "ui.bonus.special",
                &[int(u16::from(*v)), Arg::Str(texts.show(&TextRef::new(*name)))],
            ),
            B::Resist(name, v) => resist_line(texts, ui, *name, *v),
        });
    }
    lines
}

fn appraised_line(ui: &UiText, p: &protocol::InstanceInfo) -> Option<String> {
    p.hidden.as_ref().map(|bonus| {
        bonus
            .iter()
            .map(|(a, v)| format!("+{v} {}", attribute_label(ui, *a)))
            .collect::<Vec<_>>()
            .join(" ")
    })
}

/// Resistance to a damage type in whole percent (negative: a weakness).
fn resist_line(texts: &Texts, ui: &UiText, name: base::TextId, permille: i16) -> String {
    ui.t_args(
        "ui.bonus.resist",
        &[
            Arg::Int(i64::from(permille) / 10),
            Arg::Str(texts.show(&TextRef::new(name))),
        ],
    )
}

/// What a piece does when worn, how long it lasts and what it weighs.
fn equip_lines(state: &WorldState, texts: &Texts, ui: &UiText, d: &protocol::ItemInfo) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(e) = d.equip {
        if e.damage.1 > 0 {
            let attr = base::Attribute::ALL
                .get(usize::from(e.attribute))
                .map_or_else(String::new, |a| attribute_label(ui, *a));
            out.push(ui.t_args(
                "ui.item.damage",
                &[
                    Arg::Int(i64::from(e.damage.0)),
                    Arg::Int(i64::from(e.damage.1)),
                    Arg::Str(attr),
                ],
            ));
            out.push(ui.t_args("ui.item.speed", &[seconds(f64::from(e.attack_ticks))]));
            if e.range > 1 {
                out.push(ui.t_args("ui.item.range", &[Arg::Int(i64::from(e.range))]));
            }
        }
        if e.defense > 0 {
            out.push(ui.t_args("ui.item.defense", &[Arg::Int(i64::from(e.defense))]));
        }
    }
    if let Some(t) = d.damage_type {
        out.push(ui.t_args("ui.item.damage_type", &[Arg::Str(texts.show(&TextRef::new(t)))]));
    }
    for (name, v) in &d.resist {
        out.push(resist_line(texts, ui, *name, *v));
    }
    if let Some(p) = d.weapon.and_then(|p| state.proficiency_info(p)) {
        out.push(ui.t_args("ui.item.trains", &[Arg::Str(texts.show(&TextRef::new(p.name)))]));
    }
    if d.durability > 0 {
        out.push(ui.t_args("ui.item.durability", &[Arg::Int(i64::from(d.durability))]));
    }
    if d.weight > 0 {
        out.push(ui.t_args(
            "ui.item.weight",
            &[Arg::Fixed(Fixed::from_millis(
                i32::try_from(d.weight).unwrap_or(i32::MAX),
            ))],
        ));
    }
    out
}

/// What using a consumable does, for tooltips.
fn use_lines(d: &protocol::ItemInfo, ui: &UiText) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(u) = d.use_effect {
        if u.hp > 0 {
            out.push(ui.t_args("ui.item.use_hp", &[Arg::Int(i64::from(u.hp))]));
        }
        if u.vigor > 0 {
            out.push(ui.t_args("ui.item.use_vigor", &[Arg::Int(i64::from(u.vigor))]));
        }
        if u.mp > 0 {
            out.push(ui.t_args("ui.item.use_mp", &[Arg::Int(i64::from(u.mp))]));
        }
        if u.revive_permille > 0 {
            out.push(ui.t_args(
                "ui.item.use_revive",
                &[Arg::Int(i64::from(u.revive_permille / 10))],
            ));
        }
        if u.cooldown_ticks > 0 {
            out.push(ui.t_args("ui.tip.cooldown", &[seconds(f64::from(u.cooldown_ticks))]));
        }
    }
    out
}

/// Phase 11: the light an item gives and how fast it burns.
fn light_lines(d: &protocol::ItemInfo, ui: &UiText) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(l) = d.light {
        out.push(ui.t_args("ui.item.light", &[Arg::Int(i64::from(l.radius))]));
    }
    if d.burn > 0 {
        out.push(ui.t_args("ui.item.burn", &[Arg::Int(i64::from(d.burn))]));
    }
    out
}

/// Description and what using an item does, for its tooltip.
fn item_details(
    state: &WorldState,
    texts: &Texts,
    ui: &UiText,
    item: base::ItemId,
    unique: bool,
) -> (String, Vec<String>, bool) {
    let Some(d) = state.item(item) else {
        return (String::new(), Vec::new(), false);
    };
    let mut details = Vec::new();
    if d.kind == ItemKind::Quest {
        details.push(ui.t("ui.item.quest"));
    }
    if let Some(u) = d.use_effect {
        if u.hp > 0 {
            details.push(ui.t_args("ui.item.use_hp", &[Arg::Int(i64::from(u.hp))]));
        }
        if u.vigor > 0 {
            details.push(ui.t_args("ui.item.use_vigor", &[Arg::Int(i64::from(u.vigor))]));
        }
        if u.mp > 0 {
            details.push(ui.t_args("ui.item.use_mp", &[Arg::Int(i64::from(u.mp))]));
        }
        if u.revive_permille > 0 {
            details.push(ui.t_args(
                "ui.item.use_revive",
                &[Arg::Int(i64::from(u.revive_permille / 10))],
            ));
        }
        if u.cooldown_ticks > 0 {
            details.push(ui.t_args("ui.tip.cooldown", &[seconds(f64::from(u.cooldown_ticks))]));
        }
        details.push(ui.t("ui.item.click_use"));
    }
    details.extend(equip_lines(state, texts, ui, d));
    details.extend(light_lines(d, ui));
    if unique {
        details.push(ui.t("ui.item.click_equip"));
    }
    (
        texts.show(&TextRef::new(d.description)),
        details,
        d.use_effect.is_some(),
    )
}

/// Names, health bars and quest markers over the beings on screen.
pub fn overhead(
    state: &WorldState,
    texts: &Texts,
    target: Option<EntityId>,
    (cfg, cam, juice): (&RenderConfig, &Camera, &crate::juice::Juice),
    (gfx, names): (&crate::graphics::Graphics, bool),
    now_ms: f64,
) -> Vec<Overhead> {
    let me = state.my_id();
    state
        .entities()
        .filter(|e| Some(e.id) != me)
        .filter_map(|e| {
            let (x, y) = e.visual_pos(now_ms);
            let (sx, sy) = tile_to_screen(cfg, cam, x as f32, y as f32);
            if sx < 0.0 || sy < 0.0 || sx > cam.screen.0 || sy > cam.screen.1 {
                return None;
            }
            let is_target = Some(e.id) == target;
            // The bar shows the glided value, so it stays up while it moves.
            let drawn = juice.shown_health(e.id, e.health);
            let hurt = drawn < 100;
            // A quest comes first; a shop shows when there is no quest.
            let marker = state
                .marker(e.id)
                .map(|m| match m {
                    QuestMarker::Available => MarkerKind::Available,
                    QuestMarker::Talk => MarkerKind::Talk,
                    QuestMarker::Ready => MarkerKind::Ready,
                })
                .or_else(|| state.keeps_shop(e.id).then_some(MarkerKind::Shop));
            let (name, health) = match e.kind {
                // A node wears its name so the player knows what it is.
                EntityKind::Npc | EntityKind::Node => (true, None),
                EntityKind::Player => (true, (hurt || is_target).then_some(drawn)),
                // A companion wears its name and shows its health when hurt.
                EntityKind::Companion => (true, (hurt || is_target).then_some(drawn)),
                EntityKind::Monster => (is_target || hurt, (hurt || is_target).then_some(drawn)),
            };
            // The sprite says where its name goes (`name` in sprites.ron);
            // a player, drawn in layers, keeps the fixed height.
            let face = sy - cfg.tile_h * cam.zoom * 1.1;
            let place = match e.kind {
                EntityKind::Player => None,
                _ => state.sprite_name(e.appearance).and_then(|n| gfx.name_place(n)),
            };
            let (head, name_at, shown) = match place {
                Some((NamePlace::Above, top)) => (sy - top * cam.zoom, None, true),
                Some((NamePlace::Below, top)) => (sy - top * cam.zoom, Some((sx, sy + 2.0 * cam.zoom)), true),
                Some((NamePlace::Hidden, top)) => (sy - top * cam.zoom, None, false),
                Some((NamePlace::Face, _)) | None => (face, None, true),
            };
            Some(Overhead {
                at: (sx, head),
                name_at,
                name: (name && shown && names).then(|| name_of(state, texts, &e.name)),
                health,
                marker,
                target: is_target,
            })
        })
        .collect()
}

/// A blow worth a rising number, waiting to fade.
#[derive(Clone, Debug)]
pub struct Float {
    pub on: EntityId,
    pub text: String,
    pub kind: FloatKind,
    pub crit: bool,
    pub born_ms: f64,
    /// An emote with a picture (protocol 20).
    pub icon: Option<[f32; 4]>,
}

/// How long a damage number stays.
pub const FLOAT_MS: f64 = 1200.0;

/// How long an emote bubble stays.
pub const EMOTE_MS: f64 = 2600.0;

/// How long an item gained stays.
pub const GAINED_MS: f64 = 1800.0;

impl Float {
    /// How long this float stays on screen.
    pub fn lasts_ms(&self) -> f64 {
        match self.kind {
            FloatKind::Emote => EMOTE_MS,
            FloatKind::Gained => GAINED_MS,
            _ => FLOAT_MS,
        }
    }
}

/// Damage numbers at the beings they belong to.
pub fn floats(
    state: &WorldState,
    list: &[Float],
    (cfg, cam): (&RenderConfig, &Camera),
    now_ms: f64,
) -> Vec<FloatText> {
    list.iter()
        // A gain queued behind another waits for its turn.
        .filter(|f| now_ms >= f.born_ms)
        .filter_map(|f| {
            let e = state.entity(f.on)?;
            let (x, y) = e.visual_pos(now_ms);
            let (sx, sy) = tile_to_screen(cfg, cam, x as f32, y as f32);
            Some(FloatText {
                at: (sx, sy - cfg.tile_h * cam.zoom * 1.6),
                text: f.text.clone(),
                kind: f.kind,
                crit: f.crit,
                age: ((now_ms - f.born_ms) / f.lasts_ms()) as f32,
                icon: f.icon,
            })
        })
        .collect()
}

pub struct ModelInput<'a> {
    pub keys: &'a KeyMap,
    /// Icons (phase 6b).
    pub gfx: &'a crate::graphics::Graphics,
    pub target: Option<EntityId>,
    pub now_ms: f64,
    /// The player's hotbar layout.
    pub bar: &'a Hotbar,
    pub pending: client_ui::Pending,
}

pub fn model(
    state: &WorldState,
    texts: &Texts,
    ui_text: &UiText,
    log: &mut Log,
    input: &ModelInput<'_>,
) -> HudModel {
    let (keys, target, now_ms) = (input.keys, input.target, input.now_ms);
    let has_target = target.is_some_and(|t| state.entity(t).is_some_and(|e| e.health > 0));
    let show = |id: base::TextId| texts.show(&TextRef::new(id));
    let mut m = HudModel {
        log: log.lines.clone(),
        system: std::mem::take(&mut log.system_new),
        errors: std::mem::take(&mut log.error_new),
        help: help(keys, ui_text),
        hotbar_keys: (0..10)
            .map(|i| {
                keys.chord_of(client_ui::Action::Hotbar(i))
                    .map_or_else(String::new, |c| key_label(&c.key))
            })
            .collect(),
        ..HudModel::default()
    };
    if let Some(me) = state.me() {
        m.name = name_of(state, texts, &me.name);
    }
    if let Some(s) = state.stats() {
        m.level = s.level;
        m.hp = (u64::from(s.hp), u64::from(s.max_hp));
        m.vigor = (u64::from(s.vigor), u64::from(s.max_vigor));
        m.mp = (u64::from(s.mp), u64::from(s.max_mp));
        m.xp = (s.xp, s.xp_next);
        m.fallen = s.fallen;
        // Techniques first, then the consumables of the backpack: the bar
        // holds both.
        m.hotbar = (0..10)
            .map(|i| match hotbar_entry(state, input.bar, i) {
                Some(HotbarEntry::Technique(t)) => {
                    let level = s.techniques.iter().find(|(x, _)| *x == t).map_or(1, |(_, l)| *l);
                    hotbar_slot(state, texts, ui_text, (t, level), has_target, now_ms, input.gfx)
                }
                Some(HotbarEntry::Item(slot, item)) => hotbar_item(
                    state,
                    texts,
                    ui_text,
                    slot.unwrap_or(u16::MAX),
                    item,
                    now_ms,
                    input.gfx,
                ),
                None => None,
            })
            .collect();
        // Window K: every technique known, with the same tooltip as the bar.
        m.techniques = s
            .techniques
            .iter()
            .filter_map(|&(t, level)| {
                let slot = hotbar_slot(state, texts, ui_text, (t, level), true, now_ms, input.gfx)?;
                Some(client_ui::TechniqueModel {
                    id: t,
                    name: slot.name,
                    level,
                    icon: slot.icon,
                    tooltip: slot.tooltip,
                    in_bar: input.bar.contains(Bind::Technique(t.get())),
                })
            })
            .collect();
        m.companions = s
            .companions
            .iter()
            .enumerate()
            .map(|(i, c)| client_ui::CompanionModel {
                name: c.given.as_ref().map_or_else(|| show(c.name), ToString::to_string),
                given: c.given.as_ref().map(ToString::to_string),
                icon: input.gfx.icon_uv(state.icon_name(c.icon), "generic_item"),
                level: c.level,
                out: c.out,
                rest_secs: state.companion_rest_secs(i, now_ms),
            })
            .collect();
        m.bestiary = s
            .bestiary
            .iter()
            .map(|b| client_ui::BestiaryModel {
                name: show(b.name),
                icon: input.gfx.icon_uv(state.icon_name(b.icon), "generic_item"),
                level: b.level,
                kills: b.kills,
                tames: b.tames,
                details: bestiary_details(state, texts, ui_text, b),
            })
            .collect();
        m.resting = s.resting;
        m.pending = input.pending;
        m.sheet = SheetModel {
            attributes: s.attributes,
            base_attributes: s.base_attributes,
            title_tips: s
                .titles
                .iter()
                .map(|t| title_tip(state, texts, ui_text, *t))
                .collect(),
            free_points: s.free_points,
            class: s.class.and_then(|c| state.class_info(c)).map(|i| show(i.name)),
            classes_available: s
                .classes_available
                .iter()
                .filter_map(|c| state.class_info(*c))
                .map(|i| show(i.name))
                .collect(),
            titles: s
                .titles
                .iter()
                .filter_map(|t| state.title_info(*t))
                .map(|i| show(i.name))
                .collect(),
            proficiencies: s
                .proficiencies
                .iter()
                .filter_map(|(p, v)| state.proficiency_info(*p).map(|i| (show(i.name), *v)))
                .collect(),
            defense: s.defense,
            specials: s.specials.iter().map(|(n, v)| (show(*n), *v)).collect(),
            rank: defs_rank_letter(s.adventurer_rank),
            fame: s.fame,
        };
        m.equipped = s
            .equipment
            .iter()
            .map(|(slot, item)| {
                let def = state.item(*item);
                let slot = match slot {
                    protocol::EquipSlot::Weapon => 0,
                    protocol::EquipSlot::Armor => 1,
                    protocol::EquipSlot::Offhand => 2,
                    protocol::EquipSlot::Head => 3,
                    protocol::EquipSlot::Feet => 4,
                };
                // The server lists the worn pieces weapon first, then armor.
                let piece = state.worn().iter().find(|p| p.slot == u16::from(slot));
                client_ui::EquippedModel {
                    slot,
                    name: def.map_or_else(|| format!("#{}", item.get()), |d| show(d.name)),
                    icon: input
                        .gfx
                        .icon_uv(def.and_then(|d| state.icon_name(d.icon)), "generic_item"),
                    details: def
                        .map(|d| show(d.description))
                        .into_iter()
                        .chain(def.map(|d| light_lines(d, ui_text)).into_iter().flatten())
                        .chain(
                            piece
                                .map(|p| crate::social::piece_lines(state, texts, ui_text, p, *item))
                                .into_iter()
                                .flatten(),
                        )
                        // The appraised bonus stays in sight once worn.
                        .chain(piece.and_then(|p| appraised_line(ui_text, p)))
                        .collect(),
                    rarity: piece
                        .map_or_else(|| def.map_or(base::Rarity::Common, |d| d.rarity), |p| p.rarity),
                    durability: piece.map(|p| p.durability).filter(|(_, max)| *max > 0),
                }
            })
            .collect();
    }
    if let Some(inv) = state.inventory() {
        m.coins = inv.coins;
        m.bag = inv
            .slots
            .iter()
            .enumerate()
            .map(|(i, slot)| {
                slot.as_ref().map(|s| {
                    let inst = state.instances().iter().find(|inst| usize::from(inst.slot) == i);
                    let (description, mut details, usable) =
                        item_details(state, texts, ui_text, s.item, inst.is_some());
                    // Phase 7 and 8: what is left of this very piece, who made
                    // it, and whether the open shop deals in it. The prices
                    // stay on the server: a shop varies them by city and the
                    // System line says what was paid.
                    let def = state.item(s.item);
                    let shop = state.shop();
                    let worn = inst.map(|i| i.durability).filter(|(_, max)| *max > 0);
                    if let Some(p) = inst {
                        details.extend(crate::social::piece_lines(state, texts, ui_text, p, s.item));
                    }
                    let can_sell =
                        shop.is_some() && def.is_some_and(|d| d.value > 0 && d.kind != ItemKind::Quest);
                    let can_repair = shop.is_some_and(|sh| sh.repair_permille > 0)
                        && worn.is_some_and(|(cur, max)| cur < max);
                    // Only a piece not appraised yet; a production class
                    // appraises it alone, the others at a shop.
                    let unappraised = inst.is_some_and(|i| i.hidden.is_none());
                    BagSlot {
                        durability: worn,
                        can_sell,
                        can_repair,
                        can_appraise: unappraised && state.stats().is_some_and(|s| s.appraises),
                        can_shop_appraise: unappraised && shop.is_some_and(|sh| sh.appraise_permille > 0),
                        can_self_repair: worn.is_some_and(|(cur, max)| cur < max)
                            && state.stats().is_some_and(|s| s.self_repairs),
                        icon: input.gfx.icon_uv(
                            state.item(s.item).and_then(|d| state.icon_name(d.icon)),
                            "generic_item",
                        ),
                        description,
                        details,
                        usable,
                        name: state
                            .item(s.item)
                            .map_or_else(|| format!("#{}", s.item.get()), |d| show(d.name)),
                        count: s.qty,
                        // A crafted piece carries its own rolled rarity.
                        rarity: inst
                            .map_or_else(|| def.map_or(base::Rarity::Common, |d| d.rarity), |i| i.rarity),
                        unique: inst.is_some(),
                        equippable: inst.is_some()
                            || def.is_some_and(|d| {
                                matches!(
                                    d.kind,
                                    base::ItemKind::Weapon | base::ItemKind::Armor | base::ItemKind::Offhand
                                )
                            }),
                        appraised: inst.and_then(|i| appraised_line(ui_text, i)),
                    }
                })
            })
            .collect();
    }
    if let Some(t) = target.and_then(|id| state.entity(id)) {
        m.target = Some(TargetModel {
            name: name_of(state, texts, &t.name),
            level: t.level,
            health: t.health,
        });
    }
    if let Some(d) = state.dialogue() {
        m.dialogue = Some((
            texts.show(&d.text),
            d.options.iter().map(|o| texts.show(o)).collect(),
        ));
        let esc = keys
            .chord_of(client_ui::Action::Menu)
            .map_or_else(|| "Esc".to_owned(), |c| key_label(&c.key));
        m.dialogue_close = ui_text.t_args("ui.dialogue.close", &[Arg::Str(esc)]);
    }
    m.quests = quests(state, texts, ui_text);
    m.minimap = minimap(state);
    m.shop = shop_model(state, texts, ui_text, input.gfx);
    m.storage = storage_model(state, texts, ui_text, input.gfx);
    m.journal = state.journal().iter().map(|l| lore_model(l, texts)).collect();
    m.town = state.town().map(|t| town_model(t, m.level, texts));
    m.dungeon = state.dungeon().map(|d| client_ui::DungeonModel {
        name: show(d.name),
        stages: d.stages.iter().map(|s| (show(s.monster), s.count)).collect(),
        stage: d.stage,
        kills: d.kills,
        secs_left: state.dungeon_secs_left(now_ms),
        roles: d.roles.iter().map(|r| (r.role, r.have, r.want)).collect(),
        players: d.players,
        raid: d.raid,
    });
    m.finder = state
        .finder()
        .filter(|f| !f.dungeons.is_empty())
        .map(|f| client_ui::FinderModel {
            dungeons: f
                .dungeons
                .iter()
                .map(|d| client_ui::FinderDungeonModel {
                    name: show(d.name),
                    level: d.level,
                    party: d.party,
                    queued: d.queued,
                    waiting: d.waiting,
                    raid: d.raid,
                })
                .collect(),
            ready: f.ready.as_ref().map(|r| client_ui::FinderReadyModel {
                dungeon: show(r.dungeon),
                secs_left: state.finder_secs_left(now_ms).unwrap_or(r.secs_left),
                accepted: r.accepted,
                size: r.size,
                answered: r.answered,
            }),
        });
    m.standing = state
        .standing()
        .iter()
        .map(|s| (texts.show(&TextRef::new(s.faction)), s.band))
        .collect();
    m.party = crate::social::party(state, texts);
    m.emotes = crate::social::emotes(state, texts, input.gfx);
    let (guild_invite, mentor, marriage) = crate::social::social_support(state);
    m.support = client_ui::Support {
        heal: state.stats().is_some_and(|s| {
            s.techniques
                .iter()
                .any(|(t, _)| state.technique_info(*t).is_some_and(|i| i.heal_permille > 0))
        }),
        guild_invite,
        mentor,
        marriage,
        tame: state.stats().is_some_and(|s| s.can_tame),
        homes: state.social().is_some_and(|v| v.home_visits.is_some()),
    };
    m.social = crate::social::social_model(state, texts);
    m.mail = crate::social::mail_models(state, texts, ui_text, input.gfx);
    m.market = crate::social::market_model(state, texts, ui_text, input.gfx);
    m.ask = crate::social::ask(state, ui_text);
    m.chat_channels = crate::social::chat_channels(state, ui_text);
    m.invite = crate::social::invite(state, texts, ui_text);
    m.trade = crate::social::trade(state, texts, ui_text, input.gfx);
    m.recipes = recipe_models(state, texts, ui_text, input.gfx);
    m.no_recipes = ui_text.t("ui.crafting.none");
    m.weather = state.weather(now_ms);
    m.menu = menu(&m, keys, input.gfx);
    m.guide = first_steps(state, &m, keys, ui_text);
    m
}

/// A hint for a newcomer over the hotbar: with no quest yet and someone in
/// sight who offers one, how to talk to them. Gone with the first quest.
fn first_steps(state: &WorldState, m: &HudModel, keys: &client_ui::KeyMap, ui: &UiText) -> Option<String> {
    if !m.quests.is_empty() || m.dialogue.is_some() || m.shop.is_some() {
        return None;
    }
    let offered = state
        .entities()
        .any(|e| e.kind == EntityKind::Npc && state.marker(e.id) == Some(QuestMarker::Available));
    if !offered {
        return None;
    }
    let key = keys
        .chord_of(client_ui::Action::Interact)
        .map_or_else(String::new, |c| key_label(&c.key));
    Some(ui.t_args("ui.hint.talk", &[base::Arg::Str(key)]))
}

/// The help window: what each key does (with the player's own keys) and tips.
fn help(keys: &client_ui::KeyMap, ui: &UiText) -> client_ui::HelpModel {
    use client_ui::Action as A;
    let key = |a: A| keys.chord_of(a).map_or_else(String::new, |c| key_label(&c.key));
    let mut rows = Vec::new();
    let walk: Vec<String> = [A::MoveUp, A::MoveLeft, A::MoveDown, A::MoveRight]
        .into_iter()
        .map(key)
        .filter(|k| !k.is_empty())
        .collect();
    if !walk.is_empty() {
        rows.push((ui.t("ui.help.move"), walk.join(" ")));
    }
    rows.push((
        ui.t("ui.help.hotbar"),
        format!("{}-{}", key(A::Hotbar(0)), key(A::Hotbar(9))),
    ));
    for (a, k) in [
        (A::TargetNext, "ui.help.target_next"),
        (A::TargetClear, "ui.help.target_clear"),
        (A::Interact, "ui.help.interact"),
        (A::Stop, "ui.help.stop"),
        (A::ChatOpen, "ui.help.chat_open"),
        (A::OpenInventory, "ui.help.open_inventory"),
        (A::OpenSheet, "ui.help.open_sheet"),
        (A::OpenTechniques, "ui.help.open_techniques"),
        (A::OpenCompanions, "ui.help.open_companions"),
        (A::OpenBestiary, "ui.help.open_bestiary"),
        (A::OpenJournal, "ui.help.open_journal"),
        (A::OpenTown, "ui.help.open_town"),
        (A::OpenDungeon, "ui.help.open_dungeon"),
        (A::OpenSocial, "ui.help.open_social"),
        (A::OpenMail, "ui.help.open_mail"),
        (A::OpenMarket, "ui.help.open_market"),
        (A::Rest, "ui.help.rest"),
        (A::OpenQuests, "ui.help.open_quests"),
        (A::OpenCrafting, "ui.help.open_crafting"),
        (A::OpenHelp, "ui.help.open_help"),
        (A::OpenOptions, "ui.help.open_options"),
        (A::ToggleMute, "ui.help.toggle_mute"),
        (A::ShowNames, "ui.help.show_names"),
    ] {
        let label = key(a);
        if !label.is_empty() {
            rows.push((ui.t(k), label));
        }
    }
    client_ui::HelpModel {
        keys: rows,
        tips: [
            "ui.help.tip_left",
            "ui.help.tip_right",
            "ui.help.tip_wheel",
            "ui.help.tip_drag",
            "ui.help.tip_markers",
            "ui.help.tip_chat",
        ]
        .into_iter()
        .map(|k| ui.t(k))
        .collect(),
    }
}

/// The menu bar: one button per window, with its icon and key. The
/// crafting button shows up once the character knows a recipe.
fn menu(m: &HudModel, keys: &client_ui::KeyMap, gfx: &crate::graphics::Graphics) -> Vec<MenuButton> {
    use client_ui::Action as A;
    let alert_sheet = m.sheet.free_points > 0 || !m.sheet.classes_available.is_empty();
    [
        (MenuWindow::Inventory, A::OpenInventory, "ui_inventory", false),
        (MenuWindow::Sheet, A::OpenSheet, "ui_sheet", alert_sheet),
        (MenuWindow::Techniques, A::OpenTechniques, "ui_techniques", false),
        (MenuWindow::Quests, A::OpenQuests, "ui_quests", false),
        (MenuWindow::Crafting, A::OpenCrafting, "ui_crafting", false),
        (MenuWindow::Companions, A::OpenCompanions, "ui_companions", false),
        (MenuWindow::Bestiary, A::OpenBestiary, "ui_bestiary", false),
        (MenuWindow::Journal, A::OpenJournal, "ui_journal", false),
        (MenuWindow::Town, A::OpenTown, "ui_town", false),
        (MenuWindow::Dungeon, A::OpenDungeon, "ui_dungeon", false),
        (MenuWindow::Social, A::OpenSocial, "ui_social", false),
        (
            MenuWindow::Mail,
            A::OpenMail,
            "ui_mail",
            m.social.as_ref().is_some_and(|s| s.unread_mail > 0),
        ),
        (MenuWindow::Market, A::OpenMarket, "ui_market", false),
        (MenuWindow::Help, A::OpenHelp, "ui_help", false),
        (MenuWindow::Options, A::OpenOptions, "ui_options", false),
    ]
    .into_iter()
    .filter(|(w, ..)| *w != MenuWindow::Crafting || !m.recipes.is_empty())
    // The companions button shows up with the first tamed monster.
    .filter(|(w, ..)| *w != MenuWindow::Companions || !m.companions.is_empty())
    .filter(|(w, ..)| *w != MenuWindow::Bestiary || !m.bestiary.is_empty())
    // The town button shows up in a town, or once a faction has a standing.
    .filter(|(w, ..)| *w != MenuWindow::Town || m.town.is_some() || !m.standing.is_empty())
    // The dungeon button shows up inside a run, or with a finder.
    .filter(|(w, ..)| *w != MenuWindow::Dungeon || m.dungeon.is_some() || m.finder.is_some())
    // The journal button shows up with the first piece read.
    .filter(|(w, ..)| *w != MenuWindow::Journal || !m.journal.is_empty())
    // Mail and market show up when the rules have them, from their level
    // (a new player meets fewer buttons); a letter shows mail sooner.
    .filter(|(w, ..)| {
        *w != MenuWindow::Mail
            || m.social
                .as_ref()
                .is_some_and(|s| s.rules.mail && (m.level >= s.rules.mail_level || s.unread_mail > 0))
    })
    .filter(|(w, ..)| {
        *w != MenuWindow::Market
            || m.social
                .as_ref()
                .is_some_and(|s| s.rules.market && m.level >= s.rules.market_level)
    })
    .map(|(window, action, icon, alert)| MenuButton {
        window,
        icon: gfx.icon_uv(Some(icon), "generic_item"),
        key: keys
            .chord_of(action)
            .map_or_else(String::new, |c| key_label(&c.key)),
        alert,
    })
    .collect()
}

/// The open shop as the window shows it (phase 7).
fn shop_model(
    state: &WorldState,
    texts: &Texts,
    ui: &UiText,
    gfx: &crate::graphics::Graphics,
) -> Option<client_ui::ShopModel> {
    let view = state.shop()?;
    let coins = state.inventory().map_or(0, |i| i.coins);
    let lines = view
        .stock
        .iter()
        .map(|l| {
            let def = state.item(l.item);
            let mut tooltip = Vec::new();
            if let Some(d) = def {
                tooltip.push(texts.show(&TextRef::new(d.description)));
                // Everything that helps decide: what it does, lasts, weighs.
                tooltip.extend(use_lines(d, ui));
                tooltip.extend(equip_lines(state, texts, ui, d));
                tooltip.extend(light_lines(d, ui));
            }
            tooltip.push(ui.t("ui.shop.click_buy"));
            client_ui::ShopLineModel {
                name: def.map_or_else(
                    || format!("#{}", l.item.get()),
                    |d| texts.show(&TextRef::new(d.name)),
                ),
                icon: gfx.icon_uv(def.and_then(|d| state.icon_name(d.icon)), "generic_item"),
                price: l.price,
                qty: l.qty,
                affordable: coins >= l.price,
                tooltip,
                rarity: def.map_or(base::Rarity::Common, |d| d.rarity),
            }
        })
        .collect();
    Some(client_ui::ShopModel {
        title: entity_name(state, texts, view.npc),
        lines,
        repairs: view.repair_permille > 0,
        appraises: view.appraise_permille > 0,
        // The purse counts down from the moment it was sent.
        purse: view.purse.map(|(coins, secs)| {
            ui.t_args(
                "ui.shop.purse",
                &[
                    Arg::Int(i64::try_from(coins).unwrap_or(i64::MAX)),
                    Arg::Int(i64::from(secs.div_ceil(60).max(1))),
                ],
            )
        }),
        coins: ui.t_args(
            "ui.shop.coins",
            &[Arg::Int(i64::try_from(coins).unwrap_or(i64::MAX))],
        ),
        close: ui.t("ui.shop.close"),
    })
}

/// A piece of lore in the player's language.
/// The town window's content: names and sentences in the player's language.
fn town_model(t: &protocol::TownInfo, level: u8, texts: &Texts) -> client_ui::TownModel {
    let show = |id: &base::TextId| texts.show(&TextRef::new(*id));
    client_ui::TownModel {
        name: show(&t.name),
        mood: t.mood,
        guards: t.guards,
        laws: t.laws.iter().map(show).collect(),
        events: t.events.iter().map(show).collect(),
        donate: t.donate.clone(),
        council: t.council.as_ref().map(|c| client_ui::CouncilModel {
            min_level: c.min_level,
            level,
            motions: c
                .motions
                .iter()
                .map(|mo| client_ui::MotionModel {
                    text: show(&mo.text),
                    vote: mo.vote.as_ref().map(|v| client_ui::VoteModel {
                        yes: v.yes,
                        no: v.no,
                        secs_left: v.secs_left,
                        voted: v.voted,
                    }),
                    wait_secs: mo.wait_secs,
                })
                .collect(),
        }),
        citizen: match &t.citizen {
            protocol::Citizen::Nowhere => client_ui::CitizenOf::Nowhere,
            protocol::Citizen::Here => client_ui::CitizenOf::Here,
            protocol::Citizen::Elsewhere(name) => client_ui::CitizenOf::Elsewhere(show(name)),
        },
        join: t.join.as_ref().map(|j| client_ui::JoinModel {
            fee: j.fee,
            min_level: j.min_level,
            wait_secs: j.wait_secs,
        }),
        foreign: t.foreign,
        pair: match t.pair {
            protocol::PairStance::Plain => client_ui::PairModel::Plain,
            protocol::PairStance::Allied => client_ui::PairModel::Allied,
            protocol::PairStance::Tariff(s, r) => client_ui::PairModel::Tariff(s, r),
            protocol::PairStance::Embargo => client_ui::PairModel::Embargo,
        },
    }
}

pub fn lore_model(l: &protocol::LoreInfo, texts: &Texts) -> client_ui::LoreModel {
    client_ui::LoreModel {
        title: texts.show(&TextRef::new(l.title)),
        pages: l.pages.iter().map(|p| texts.show(&TextRef::new(*p))).collect(),
    }
}

/// The open home storage as the window shows it.
fn storage_model(
    state: &WorldState,
    texts: &Texts,
    ui: &UiText,
    gfx: &crate::graphics::Graphics,
) -> Option<client_ui::StorageModel> {
    let view = state.storage()?;
    let lines = view
        .items
        .iter()
        .map(|line| {
            let def = line.and_then(|(item, _)| state.item(item));
            let mut tooltip = Vec::new();
            if let Some(d) = def {
                tooltip.push(texts.show(&TextRef::new(d.description)));
                tooltip.extend(use_lines(d, ui));
                tooltip.extend(light_lines(d, ui));
            }
            client_ui::StorageLineModel {
                name: def.map_or_else(
                    || ui.t("ui.storage.unknown"),
                    |d| texts.show(&TextRef::new(d.name)),
                ),
                icon: gfx.icon_uv(def.and_then(|d| state.icon_name(d.icon)), "generic_item"),
                qty: line.map_or(0, |(_, q)| q),
                rarity: def.map_or(base::Rarity::Common, |d| d.rarity),
                tooltip,
                known: def.is_some(),
            }
        })
        .collect();
    Some(client_ui::StorageModel {
        furniture: view.furniture,
        lines,
        used: ui.t_args(
            "ui.storage.used",
            &[Arg::Int(view.items.len() as i64), Arg::Int(i64::from(view.slots))],
        ),
        pick_up: ui.t("ui.storage.pick_up"),
        close: ui.t("ui.storage.close"),
    })
}

/// The recipes this character knows (phase 8).
fn recipe_models(
    state: &WorldState,
    texts: &Texts,
    ui: &UiText,
    gfx: &crate::graphics::Graphics,
) -> Vec<client_ui::RecipeModel> {
    let Some(stats) = state.stats() else {
        return Vec::new();
    };
    let count = |item: base::ItemId| {
        state.inventory().map_or(0, |inv| {
            inv.slots
                .iter()
                .flatten()
                .filter(|s| s.item == item)
                .map(|s| s.qty)
                .fold(0u32, u32::saturating_add)
        })
    };
    stats
        .recipes
        .iter()
        .filter_map(|id| {
            let r = state.recipe(*id)?;
            let points = stats
                .proficiencies
                .iter()
                .find(|(p, _)| *p == r.proficiency)
                .map_or(0, |(_, v)| *v);
            let materials: Vec<(String, u32, u32)> = r
                .materials
                .iter()
                .map(|(item, need)| {
                    (
                        state.item(*item).map_or_else(
                            || format!("#{}", item.get()),
                            |d| texts.show(&TextRef::new(d.name)),
                        ),
                        count(*item),
                        *need,
                    )
                })
                .collect();
            let enough = materials.iter().all(|(_, have, need)| have >= need);
            let skilled = points >= r.min_points;
            let result = state.item(r.result);
            let craft = state
                .proficiency_info(r.proficiency)
                .map_or_else(String::new, |i| texts.show(&TextRef::new(i.name)));
            Some(client_ui::RecipeModel {
                id: *id,
                name: texts.show(&TextRef::new(r.name)),
                description: texts.show(&TextRef::new(r.description)),
                icon: gfx.icon_uv(result.and_then(|d| state.icon_name(d.icon)), "generic_item"),
                group: craft,
                kind: result.map_or(ItemKind::Material, |d| d.kind),
                qty: r.qty,
                rarity: result.map_or(base::Rarity::Common, |d| d.rarity),
                materials,
                can: enough && skilled,
                blocked: if skilled {
                    ui.t("ui.crafting.missing")
                } else {
                    ui.t_args(
                        "ui.crafting.proficiency",
                        &[
                            Arg::Str(
                                state
                                    .proficiency_info(r.proficiency)
                                    .map_or_else(String::new, |i| texts.show(&TextRef::new(i.name))),
                            ),
                            Arg::Int(i64::from(r.min_points)),
                        ],
                    )
                },
            })
        })
        .collect()
}

/// One objective written out (`Glowing herb: 1/3`, `Talk to Mira`).
pub fn objective_text(state: &WorldState, texts: &Texts, ui: &UiText, o: &ObjectiveView) -> String {
    match o {
        ObjectiveView::Item { item, have, need } => {
            let name = state.item(*item).map_or_else(
                || format!("#{}", item.get()),
                |d| texts.show(&TextRef::new(d.name)),
            );
            ui.t_args(
                "ui.quests.item",
                &[
                    base::Arg::Str(name),
                    base::Arg::Int(i64::from((*have).min(*need))),
                    base::Arg::Int(i64::from(*need)),
                ],
            )
        }
        ObjectiveView::Talk { npc, .. } => ui.t_args(
            "ui.quests.talk",
            &[base::Arg::Str(texts.show(&TextRef::new(*npc)))],
        ),
        ObjectiveView::Kill { monster, have, need } => ui.t_args(
            "ui.quests.kill",
            &[
                base::Arg::Str(texts.show(&TextRef::new(*monster))),
                base::Arg::Int(i64::from((*have).min(*need))),
                base::Arg::Int(i64::from(*need)),
            ],
        ),
        ObjectiveView::Craft { item, have, need } => {
            let name = state.item(*item).map_or_else(
                || format!("#{}", item.get()),
                |d| texts.show(&TextRef::new(d.name)),
            );
            ui.t_args(
                "ui.quests.craft",
                &[
                    base::Arg::Str(name),
                    base::Arg::Int(i64::from((*have).min(*need))),
                    base::Arg::Int(i64::from(*need)),
                ],
            )
        }
        ObjectiveView::Reach { .. } => ui.t_args("ui.quests.reach", &[]),
        ObjectiveView::Patrol { have, need } => ui.t_args(
            "ui.quests.patrol",
            &[
                base::Arg::Int(i64::from((*have).min(*need))),
                base::Arg::Int(i64::from(*need)),
            ],
        ),
    }
}

/// The quest log: active quests first, in the order taken.
fn quests(state: &WorldState, texts: &Texts, ui: &UiText) -> Vec<QuestModel> {
    let mut list: Vec<QuestModel> = state
        .quests()
        .iter()
        .map(|q| QuestModel {
            name: texts.show(&TextRef::new(q.name)),
            description: texts.show(&TextRef::new(q.description)),
            completed: q.state == QuestState::Completed,
            objectives: q
                .objectives
                .iter()
                .map(|o| {
                    let done = match o {
                        ObjectiveView::Item { have, need, .. }
                        | ObjectiveView::Kill { have, need, .. }
                        | ObjectiveView::Craft { have, need, .. }
                        | ObjectiveView::Patrol { have, need } => have >= need,
                        ObjectiveView::Talk { done, .. } | ObjectiveView::Reach { done, .. } => *done,
                    };
                    (objective_text(state, texts, ui, o), done)
                })
                .collect(),
            goal: (q.state != QuestState::Completed)
                .then_some(q.goal)
                .flatten()
                .and_then(|g| goal_text(state, ui, g)),
        })
        .collect();
    list.sort_by_key(|q| q.completed);
    list
}

/// "up-right, 40 tiles" toward a quest's next place, as the
/// screen shows it (the map is drawn turned 45 degrees).
fn goal_text(state: &WorldState, ui: &UiText, goal: TilePos) -> Option<String> {
    let me = state.me()?.pos;
    let (dx, dy) = (goal.x - me.x, goal.y - me.y);
    let tiles = me.distance(goal);
    if tiles <= 2 {
        return Some(ui.t("ui.quests.goal_here"));
    }
    let dir = screen_direction(dx, dy);
    Some(ui.t_args(
        "ui.quests.goal",
        &[
            base::Arg::Str(ui.t(&format!("ui.dir.{dir}"))),
            base::Arg::Int(i64::from(tiles)),
        ],
    ))
}

/// One of eight screen directions (`n` is up) for a tile offset: on screen
/// x grows with `dx - dy` and y with `dx + dy` (half as much).
fn screen_direction(dx: i32, dy: i32) -> &'static str {
    let sx = 2.0 * (dx - dy) as f32;
    let sy = (dx + dy) as f32;
    // Clockwise from up, in eighths of a turn.
    let angle = sx.atan2(-sy).to_degrees().rem_euclid(360.0);
    const DIRS: [&str; 8] = ["n", "ne", "e", "se", "s", "sw", "w", "nw"];
    DIRS.get(((angle + 22.5) / 45.0) as usize % 8)
        .copied()
        .unwrap_or("n")
}

/// Goals of the active quests on the minimap: where they are, or on the
/// edge toward them.
fn goal_dots(state: &WorldState, me: TilePos, half: i32) -> Vec<(i16, i16, Dot)> {
    state
        .quests()
        .iter()
        .filter(|q| q.state != QuestState::Completed)
        .filter_map(|q| q.goal)
        .map(|g| {
            let (dx, dy) = (g.x - me.x, g.y - me.y);
            let far = dx.abs().max(dy.abs());
            let edge = half - 1;
            let (x, y) = if far > edge {
                // Same direction, pulled in to the edge.
                (dx * edge / far, dy * edge / far)
            } else {
                (dx, dy)
            };
            (x as i16, y as i16, Dot::Goal)
        })
        .collect()
}

fn attribute_label(ui: &UiText, a: Attribute) -> String {
    ui.t(&format!("ui.attr.{}", format!("{a:?}").to_lowercase()))
}

fn minimap(state: &WorldState) -> Minimap {
    let Some(me) = state.me() else {
        return Minimap::default();
    };
    let side = MINIMAP_SIDE;
    let half = i32::from(side) / 2;
    let mut tiles = Vec::with_capacity(usize::from(side) * usize::from(side));
    for dy in -half..half {
        for dx in -half..half {
            tiles.push(match state.tile(TilePos::new(me.pos.x + dx, me.pos.y + dy)) {
                None => 0,
                Some(w) if w & TILE_BLOCKS != 0 => 2,
                Some(_) => 1,
            });
        }
    }
    let dots = state
        .entities()
        .filter_map(|e| {
            let (dx, dy) = (e.pos.x - me.pos.x, e.pos.y - me.pos.y);
            if dx.abs() >= half || dy.abs() >= half {
                return None;
            }
            let kind = if e.id == me.id {
                Dot::Me
            } else {
                match e.kind {
                    EntityKind::Player | EntityKind::Companion => Dot::Player,
                    EntityKind::Npc if state.marker(e.id).is_some() => Dot::Quest,
                    EntityKind::Npc | EntityKind::Node => Dot::Npc,
                    EntityKind::Monster => Dot::Monster,
                }
            };
            Some((dx as i16, dy as i16, kind))
        })
        .chain(goal_dots(state, me.pos, half))
        .collect();
    Minimap { side, tiles, dots }
}

/// The lines under a monster of the bestiary: HP, whether it attacks
/// first, what it drops and whether it can be tamed.
fn bestiary_details(
    state: &WorldState,
    texts: &Texts,
    ui: &UiText,
    b: &protocol::BestiaryInfo,
) -> Vec<String> {
    let mut out = vec![ui.t_args("ui.bestiary.hp", &[Arg::Int(i64::from(b.hp))])];
    out.push(ui.t(if b.aggressive {
        "ui.bestiary.aggressive"
    } else {
        "ui.bestiary.peaceful"
    }));
    let drops: Vec<String> = b
        .drops
        .iter()
        .filter_map(|i| state.item(*i).map(|d| texts.show(&TextRef::new(d.name))))
        .collect();
    if !drops.is_empty() {
        out.push(ui.t_args("ui.bestiary.drops", &[Arg::Str(drops.join(", "))]));
    }
    out.push(ui.t(if b.tameable {
        "ui.bestiary.tameable"
    } else {
        "ui.bestiary.not_tameable"
    }));
    if let Some(t) = b.damage_type {
        out.push(ui.t_args("ui.item.damage_type", &[Arg::Str(texts.show(&TextRef::new(t)))]));
    }
    for (name, v) in &b.resist {
        out.push(resist_line(texts, ui, *name, *v));
    }
    out
}

/// The adventurer rank `0..=8` as its letter (F to SSS).
fn defs_rank_letter(rank: u8) -> String {
    ["F", "E", "D", "C", "B", "A", "S", "SS", "SSS"]
        .get(usize::from(rank))
        .copied()
        .unwrap_or("F")
        .to_owned()
}

#[cfg(test)]
mod layer_tests {
    use super::*;
    use base::{LookPart, TextId};
    use protocol::{AppearanceInfo, ColorInfo, PartInfo, PartOptionInfo, ServerMsg};

    fn part(sprites: &[&str], colors: &[u32]) -> PartInfo {
        PartInfo {
            name: TextId::new(1),
            options: sprites
                .iter()
                .map(|s| PartOptionInfo {
                    name: TextId::new(2),
                    sprite: (*s).into(),
                })
                .collect(),
            palette: (!colors.is_empty()).then(|| TextId::new(3)),
            colors: colors
                .iter()
                .map(|c| ColorInfo {
                    name: TextId::new(4),
                    color: *c,
                })
                .collect(),
            offered: true,
        }
    }

    /// The state on the creation screen: the parts have come with the
    /// session, `Definitions` (sprite numbers) not yet.
    fn world(parts: Vec<PartInfo>) -> WorldState {
        let mut w = WorldState::new();
        w.apply(ServerMsg::Appearances(AppearanceInfo { parts }), 0.0);
        w
    }

    fn texts() -> Texts {
        Texts::new(base::Locale::EN)
    }

    #[test]
    fn a_look_is_its_parts_in_their_tones() {
        let w = world(vec![
            part(&["body_a", ""], &[0x112233, 0x223344]),
            part(&["clothes_a"], &[]),
            part(&["hair_short", ""], &[0x445566, 0x556677]),
        ]);
        let look = Look::default();
        assert_eq!(
            look_layers(&w, look),
            vec![
                ("body_a", Some(0x112233)),
                ("clothes_a", None),
                ("hair_short", Some(0x445566)),
            ]
        );
        // The second hairstyle has no sprite: bald.
        let mut bald = look;
        bald.parts[2] = LookPart { option: 1, color: 1 };
        assert_eq!(look_layers(&w, bald).len(), 2);
        // A body without art next to bodies with it: the finished `player`
        // sprite, not tinted by the skin.
        let mut bare = look;
        bare.parts[0].option = 1;
        assert_eq!(look_layers(&w, bare)[0], (PLAYER_SPRITE, None));
        // Rows: the body's second option draws nothing and the body is the
        // first part, so it is no choice: only its skins; the hair's single
        // option without art is "bald", a choice, so it has both rows; the
        // clothes have one option and no palette, so they are no row at all.
        let rows: Vec<(usize, bool)> = look_lists(&w, &texts())
            .iter()
            .map(|l| (l.part, l.color))
            .collect();
        assert_eq!(rows, vec![(0, true), (2, false), (2, true)]);
    }

    #[test]
    fn an_armour_takes_the_place_of_its_part() {
        let w = world(vec![
            part(&["body_a"], &[0x112233]),
            part(&["top_tunic", ""], &[0x778899]),
            part(&["hair_short"], &[0x445566]),
        ]);
        let look = Look::default();
        // Worn on the second part: that layer is the armour as drawn,
        // still between the body and the hair.
        assert_eq!(
            worn_layers(&w, look, &[(1, "armor_leather", false)]),
            vec![
                ("body_a", Some(0x112233)),
                ("armor_leather", None),
                ("hair_short", Some(0x445566)),
            ]
        );
        // It covers a part that drew nothing too.
        let mut none = look;
        none.parts[1].option = 1;
        assert_eq!(
            worn_layers(&w, none, &[(1, "armor_leather", false)])[1].0,
            "armor_leather"
        );
        assert_eq!(worn_layers(&w, look, &[]), look_layers(&w, look));
    }

    #[test]
    fn without_layer_art_the_player_sprite_and_only_skins() {
        let w = world(vec![
            part(&["", ""], &[0x112233, 0x1]),
            part(&[""], &[0x445566, 0x2]),
        ]);
        assert_eq!(
            look_layers(&w, Look::default()),
            vec![(PLAYER_SPRITE, Some(0x112233))]
        );
        let rows: Vec<(usize, bool)> = look_lists(&w, &texts())
            .iter()
            .map(|l| (l.part, l.color))
            .collect();
        assert_eq!(rows, vec![(0, true)]);
    }
}
