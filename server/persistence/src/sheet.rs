//! Character sheet on disk: `postcard` bytes plus a version number. Every
//! change to the sheet adds a version and a `From` from the previous one;
//! old rows are migrated when read, never rewritten in place.
//!
//! Content is named by text id (`"glow_herb"`), never by numeric id

use crate::RepoError;
use serde::{Deserialize, Serialize};

/// Version written by this build.
pub const SHEET_VERSION: u16 = 19;

/// The current sheet. Name and position live in columns, not here.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct SavedSheet {
    /// Look by text id of `content/appearance/` (v13): `(part, option,
    /// colour)`, the colour empty for a part without a palette. A part not
    /// here (older sheets, parts added later) is its first option.
    pub look: Vec<(String, String, String)>,
    /// Copper.
    pub coins: u64,
    /// One entry per backpack slot.
    pub backpack: Vec<Option<SavedStack>>,
    pub quests: Vec<SavedQuest>,
    /// By NPC id; zero is not stored.
    pub affinity: Vec<(String, i32)>,
    /// Phase 4 (v3).
    pub progress: SavedProgress,
    /// Items with identity; each id is also in `item_owners`.
    pub items: Vec<SavedItem>,
    /// Recipes known (phase 8, v5).
    pub recipes: Vec<String>,
    /// Current HP (0: full).
    pub hp: u32,
    /// Unix second before which the character cannot enter.
    pub locked_until: u64,
    /// Alpha (v8): `(shop id, coins paid, unix second the purse opened)`.
    pub shop_sales: Vec<(String, u64, u64)>,
    /// Tamed monsters (v11): `(monster id, unix second it rests until,
    /// the name its owner gave it (v12))`.
    pub companions: Vec<(String, u64, Option<String>)>,
    /// The companion that follows, by position in `companions` (v11).
    pub summoned: Option<u8>,
    /// What grows in the home (v14): `(plot, crop id, world day planted)`.
    pub home_plots: Vec<(u16, String, u64)>,
    /// Furniture placed in the home (v15): `(item id, x, y)`.
    pub home_furniture: Vec<(String, i32, i32)>,
    /// What the home's storage holds (v16): `(item id, quantity)` per slot.
    pub home_storage: Vec<(String, u32)>,
    /// Lore the character has read (v17), by id, in reading order: the journal.
    pub lore_read: Vec<String>,
    /// Standing with factions (v18), by faction id, in the order first
    /// changed: `(faction, standing)`, a faction never changed is not here.
    pub factions: Vec<(String, i32)>,
    /// The character's home town (v19): `(town id, unix second it joined)`
    /// ([D121](../../../docs/decisions.md)).
    pub home_town: Option<(String, u64)>,
}

/// Level 0: never played in phase 4 (starts at level 1).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct SavedProgress {
    pub level: u8,
    pub xp: u64,
    pub max_level: u8,
    /// In `Attribute::ALL` order.
    pub attributes: [u16; 6],
    pub free_points: u16,
    pub class: Option<String>,
    pub proficiencies: Vec<(String, u8, u64)>,
    pub techniques: Vec<(String, u8, u64)>,
    pub titles: Vec<String>,
    pub counters: Vec<(String, String, u64)>,
    /// Hidden morality (sheet v10); 0 for older sheets.
    pub karma: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedItem {
    pub id: u64,
    pub item: String,
    /// `Some(0)` weapon, `Some(1)` armor; `None` in the backpack at `slot`.
    pub equipped: Option<u8>,
    pub slot: u16,
    /// `(attribute index in Attribute::ALL, bonus)`.
    pub hidden: Vec<(u8, u16)>,
    pub appraised: bool,
    /// Phase 7 (v5): durability left and the maximum of this piece.
    /// `(0, 0)` takes the item's own, whole.
    pub durability: (u32, u32),
    /// Phase 8 (v5): who crafted it.
    pub crafter: Option<String>,
    /// Phase 8 (v5): rarity rolled for this piece; `None` takes the
    /// item's own.
    pub rarity: Option<u8>,
    /// Phase 10 (v6): mastery of its crafter, in hundredths of a
    /// percent of extra durability (0: none).
    pub mastery: u16,
    /// Phase 10 (v6): the power it rolled, by text id.
    pub power: Option<SavedPower>,
}

/// A power of a piece as saved. Append only.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SavedPower {
    /// Technique by text id.
    Technique(String),
    /// `(attribute index in Attribute::ALL, bonus)`.
    Attribute(u8, u16),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedStack {
    pub item: String,
    pub qty: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedQuest {
    pub quest: String,
    pub completed: bool,
    /// Bit `i`: `Talk` objective `i` done.
    pub talked: u8,
    /// Unix second of the last completion (0: never); a repeatable quest
    /// with a cooldown starts again only after it (alpha, sheet v7).
    pub completed_at: u64,
    /// Progress of each objective that counts (kills, crafts; 1 for a
    /// place reached), by objective index; empty: none yet (sheet v9).
    pub progress: Vec<u32>,
}

/// Version 1 as written to disk. Kept frozen: changes go to a new version.
#[derive(Serialize, Deserialize)]
struct SheetV1 {
    appearance: u16,
}

/// Version 2 (phase 3): coins, backpack, quests, affinity. Frozen.
#[derive(Serialize, Deserialize)]
struct SheetV2 {
    appearance: u16,
    coins: u64,
    backpack: Vec<Option<(String, u32)>>,
    quests: Vec<(String, bool, u8)>,
    affinity: Vec<(String, i32)>,
}

/// Frozen v3 item: `(id, item, equipped, slot, hidden, appraised)`.
type ItemV3 = (u64, String, Option<u8>, u16, Vec<(u8, u16)>, bool);

/// Version 3 (phase 4): progression, items with identity, HP, death lock. Frozen.
#[derive(Serialize, Deserialize)]
struct SheetV3 {
    v2: SheetV2,
    level: u8,
    xp: u64,
    max_level: u8,
    attributes: [u16; 6],
    free_points: u16,
    class: Option<String>,
    proficiencies: Vec<(String, u8, u64)>,
    techniques: Vec<(String, u8, u64)>,
    titles: Vec<String>,
    counters: Vec<(String, String, u64)>,
    items: Vec<ItemV3>,
    hp: u32,
    locked_until: u64,
}

/// Frozen v5 item: durability, crafter and rolled rarity.
type ItemV5 = (
    u64,
    String,
    Option<u8>,
    u16,
    Vec<(u8, u16)>,
    bool,
    (u32, u32),
    Option<String>,
    Option<u8>,
);

/// Version 5 (phases 7 and 8): durability, crafter and rarity of each
/// piece, and the recipes the character knows. Frozen.
#[derive(Serialize, Deserialize)]
struct SheetV5 {
    v4: SheetV4,
    items: Vec<ItemV5>,
    recipes: Vec<String>,
}

/// Version 6 (phase 10): mastery and power of the pieces that
/// have them, by item id. Frozen.
#[derive(Serialize, Deserialize)]
struct SheetV6 {
    v5: SheetV5,
    extras: Vec<(u64, u16, Option<SavedPower>)>,
}

/// Version 7 (alpha): when each quest was last completed, by quest id, for
/// the cooldown of repeatable quests. Frozen.
#[derive(Serialize, Deserialize)]
struct SheetV7 {
    v6: SheetV6,
    completed_at: Vec<(String, u64)>,
}

/// Version 8 (alpha): what each shop paid the character in its
/// current purse period. Frozen.
#[derive(Serialize, Deserialize)]
struct SheetV8 {
    v7: SheetV7,
    shop_sales: Vec<(String, u64, u64)>,
}

/// Version 9: progress of the objectives that count (kill, craft,
/// reach), by quest id. Frozen.
#[derive(Serialize, Deserialize)]
struct SheetV9 {
    v8: SheetV8,
    progress: Vec<(String, Vec<u32>)>,
}

/// Version 11: companions and the one that follows. Frozen.
#[derive(Serialize, Deserialize)]
struct SheetV11 {
    v10: SheetV10,
    companions: Vec<(String, u64)>,
    summoned: Option<u8>,
}

impl From<SheetV11> for SavedSheet {
    fn from(v: SheetV11) -> Self {
        SavedSheet {
            companions: v.companions.into_iter().map(|(m, r)| (m, r, None)).collect(),
            summoned: v.summoned,
            ..SavedSheet::from(v.v10)
        }
    }
}

/// Version 12: the names players gave their companions, by position.
/// Frozen.
#[derive(Serialize, Deserialize)]
struct SheetV12 {
    v11: SheetV11,
    names: Vec<(u8, String)>,
}

/// Version 13: the look by part ([character parts](../../../docs/character-parts.md)).
/// The four fields of v4 become the parts `body` (body, skin) and
/// `hair_style` (hairstyle, hair colour) when read. Frozen.
#[derive(Serialize, Deserialize)]
struct SheetV13 {
    v12: SheetV12,
    look: Vec<(String, String, String)>,
}

/// Version 14: what grows in the character's home. Frozen.
#[derive(Serialize, Deserialize)]
struct SheetV14 {
    v13: SheetV13,
    home_plots: Vec<(u16, String, u64)>,
}

/// Version 15: furniture placed in the home. Frozen.
#[derive(Serialize, Deserialize)]
struct SheetV15 {
    v14: SheetV14,
    home_furniture: Vec<(String, i32, i32)>,
}

/// Version 16: the home's storage. Frozen.
#[derive(Serialize, Deserialize)]
struct SheetV16 {
    v15: SheetV15,
    home_storage: Vec<(String, u32)>,
}

/// Version 17: the lore the character has read (the journal). Frozen.
#[derive(Serialize, Deserialize)]
struct SheetV17 {
    v16: SheetV16,
    lore_read: Vec<String>,
}

/// Version 18: the standing with each faction. Frozen.
#[derive(Serialize, Deserialize)]
struct SheetV18 {
    v17: SheetV17,
    factions: Vec<(String, i32)>,
}

/// Version 19: the home town. Frozen.
#[derive(Serialize, Deserialize)]
struct SheetV19 {
    v18: SheetV18,
    home_town: Option<(String, u64)>,
}

impl From<SheetV19> for SavedSheet {
    fn from(v: SheetV19) -> Self {
        SavedSheet {
            home_town: v.home_town,
            ..SavedSheet::from(v.v18)
        }
    }
}

impl From<SheetV18> for SavedSheet {
    fn from(v: SheetV18) -> Self {
        SavedSheet {
            factions: v.factions,
            ..SavedSheet::from(v.v17)
        }
    }
}

impl From<SheetV17> for SavedSheet {
    fn from(v: SheetV17) -> Self {
        SavedSheet {
            lore_read: v.lore_read,
            ..SavedSheet::from(v.v16)
        }
    }
}

impl From<SheetV16> for SavedSheet {
    fn from(v: SheetV16) -> Self {
        SavedSheet {
            home_storage: v.home_storage,
            ..SavedSheet::from(v.v15)
        }
    }
}

impl From<SheetV15> for SavedSheet {
    fn from(v: SheetV15) -> Self {
        SavedSheet {
            home_furniture: v.home_furniture,
            ..SavedSheet::from(v.v14)
        }
    }
}

impl From<SheetV14> for SavedSheet {
    fn from(v: SheetV14) -> Self {
        SavedSheet {
            home_plots: v.home_plots,
            ..SavedSheet::from(v.v13)
        }
    }
}

impl From<SheetV13> for SavedSheet {
    fn from(v: SheetV13) -> Self {
        SavedSheet {
            look: v.look,
            ..SavedSheet::from(v.v12)
        }
    }
}

/// The v4 look as parts: `body` and `hair_style`; empty ids (sheets older
/// than v4) leave the part out.
fn parts_of_v4(look: [String; 4]) -> Vec<(String, String, String)> {
    let [body, skin, style, color] = look;
    [("body", body, skin), ("hair_style", style, color)]
        .into_iter()
        .filter(|(_, option, _)| !option.is_empty())
        .map(|(part, option, color)| (part.to_owned(), option, color))
        .collect()
}

/// The parts `body` and `hair_style` as the v4 fields, for older readers.
fn v4_of_parts(parts: &[(String, String, String)]) -> [String; 4] {
    let find = |part: &str| {
        parts
            .iter()
            .find(|(p, _, _)| p == part)
            .map(|(_, o, c)| (o.clone(), c.clone()))
            .unwrap_or_default()
    };
    let ((body, skin), (style, color)) = (find("body"), find("hair_style"));
    [body, skin, style, color]
}

impl From<SheetV12> for SavedSheet {
    fn from(v: SheetV12) -> Self {
        let mut s = SavedSheet::from(v.v11);
        for (i, name) in v.names {
            if let Some(c) = s.companions.get_mut(usize::from(i)) {
                c.2 = Some(name);
            }
        }
        s
    }
}

/// Version 10: karma, the hidden morality. Frozen.
#[derive(Serialize, Deserialize)]
struct SheetV10 {
    v9: SheetV9,
    karma: i32,
}

impl From<SheetV10> for SavedSheet {
    fn from(v: SheetV10) -> Self {
        let mut s = SavedSheet::from(v.v9);
        s.progress.karma = v.karma;
        s
    }
}

impl From<SheetV9> for SavedSheet {
    fn from(v: SheetV9) -> Self {
        let mut s = SavedSheet::from(v.v8);
        for (quest, progress) in v.progress {
            if let Some(q) = s.quests.iter_mut().find(|q| q.quest == quest) {
                q.progress = progress;
            }
        }
        s
    }
}

impl From<SheetV8> for SavedSheet {
    fn from(v: SheetV8) -> Self {
        SavedSheet {
            shop_sales: v.shop_sales,
            ..SavedSheet::from(v.v7)
        }
    }
}

impl From<SheetV7> for SavedSheet {
    fn from(v: SheetV7) -> Self {
        let mut s = SavedSheet::from(v.v6);
        for (quest, at) in v.completed_at {
            if let Some(q) = s.quests.iter_mut().find(|q| q.quest == quest) {
                q.completed_at = at;
            }
        }
        s
    }
}

impl From<SheetV6> for SavedSheet {
    fn from(v: SheetV6) -> Self {
        let mut s = SavedSheet::from(v.v5);
        for (id, mastery, power) in v.extras {
            if let Some(i) = s.items.iter_mut().find(|i| i.id == id) {
                i.mastery = mastery;
                i.power = power;
            }
        }
        s
    }
}

impl From<SheetV5> for SavedSheet {
    fn from(v: SheetV5) -> Self {
        SavedSheet {
            items: v
                .items
                .into_iter()
                .map(
                    |(id, item, equipped, slot, hidden, appraised, durability, crafter, rarity)| SavedItem {
                        id,
                        item,
                        equipped,
                        slot,
                        hidden,
                        appraised,
                        durability,
                        crafter,
                        rarity,
                        mastery: 0,
                        power: None,
                    },
                )
                .collect(),
            recipes: v.recipes,
            ..SavedSheet::from(v.v4)
        }
    }
}

/// Version 4 (phase 5): the look chosen at creation. The number
/// `appearance` of older versions is dropped: those characters get the
/// default look. Frozen.
#[derive(Serialize, Deserialize)]
struct SheetV4 {
    v3: SheetV3,
    look: [String; 4],
}

impl From<SheetV4> for SavedSheet {
    fn from(v: SheetV4) -> Self {
        SavedSheet {
            look: parts_of_v4(v.look),
            ..SavedSheet::from(v.v3)
        }
    }
}

impl From<SheetV1> for SheetV2 {
    fn from(v: SheetV1) -> Self {
        SheetV2 {
            appearance: v.appearance,
            coins: 0,
            backpack: Vec::new(),
            quests: Vec::new(),
            affinity: Vec::new(),
        }
    }
}

impl From<SheetV2> for SavedSheet {
    fn from(v: SheetV2) -> Self {
        SavedSheet {
            coins: v.coins,
            backpack: v
                .backpack
                .into_iter()
                .map(|s| s.map(|(item, qty)| SavedStack { item, qty }))
                .collect(),
            quests: v
                .quests
                .into_iter()
                .map(|(quest, completed, talked)| SavedQuest {
                    quest,
                    completed,
                    talked,
                    completed_at: 0,
                    progress: Vec::new(),
                })
                .collect(),
            affinity: v.affinity,
            ..SavedSheet::default()
        }
    }
}

impl From<SheetV3> for SavedSheet {
    fn from(v: SheetV3) -> Self {
        SavedSheet {
            progress: SavedProgress {
                level: v.level,
                xp: v.xp,
                max_level: v.max_level,
                attributes: v.attributes,
                free_points: v.free_points,
                class: v.class,
                proficiencies: v.proficiencies,
                techniques: v.techniques,
                titles: v.titles,
                counters: v.counters,
                karma: 0,
            },
            items: v
                .items
                .into_iter()
                .map(|(id, item, equipped, slot, hidden, appraised)| SavedItem {
                    id,
                    item,
                    equipped,
                    slot,
                    hidden,
                    appraised,
                    // Before phase 7 no piece had durability of its own:
                    // the zone fills it from the item on the way in.
                    durability: (0, 0),
                    crafter: None,
                    rarity: None,
                    mastery: 0,
                    power: None,
                })
                .collect(),
            hp: v.hp,
            locked_until: v.locked_until,
            ..SavedSheet::from(v.v2)
        }
    }
}

pub(crate) fn encode(sheet: &SavedSheet) -> Result<(u16, Vec<u8>), RepoError> {
    let v2 = SheetV2 {
        appearance: 0,
        coins: sheet.coins,
        backpack: sheet
            .backpack
            .iter()
            .map(|s| s.as_ref().map(|s| (s.item.clone(), s.qty)))
            .collect(),
        quests: sheet
            .quests
            .iter()
            .map(|q| (q.quest.clone(), q.completed, q.talked))
            .collect(),
        affinity: sheet.affinity.clone(),
    };
    let p = &sheet.progress;
    let v3 = SheetV3 {
        v2,
        level: p.level,
        xp: p.xp,
        max_level: p.max_level,
        attributes: p.attributes,
        free_points: p.free_points,
        class: p.class.clone(),
        proficiencies: p.proficiencies.clone(),
        techniques: p.techniques.clone(),
        titles: p.titles.clone(),
        counters: p.counters.clone(),
        items: sheet
            .items
            .iter()
            .map(|i| {
                (
                    i.id,
                    i.item.clone(),
                    i.equipped,
                    i.slot,
                    i.hidden.clone(),
                    i.appraised,
                )
            })
            .collect(),
        hp: sheet.hp,
        locked_until: sheet.locked_until,
    };
    let v4 = SheetV4 {
        v3,
        look: v4_of_parts(&sheet.look),
    };
    let v5 = SheetV5 {
        v4,
        items: sheet
            .items
            .iter()
            .map(|i| {
                (
                    i.id,
                    i.item.clone(),
                    i.equipped,
                    i.slot,
                    i.hidden.clone(),
                    i.appraised,
                    i.durability,
                    i.crafter.clone(),
                    i.rarity,
                )
            })
            .collect(),
        recipes: sheet.recipes.clone(),
    };
    let v6 = SheetV6 {
        v5,
        extras: sheet
            .items
            .iter()
            .filter(|i| i.mastery > 0 || i.power.is_some())
            .map(|i| (i.id, i.mastery, i.power.clone()))
            .collect(),
    };
    let v7 = SheetV7 {
        v6,
        completed_at: sheet
            .quests
            .iter()
            .filter(|q| q.completed_at > 0)
            .map(|q| (q.quest.clone(), q.completed_at))
            .collect(),
    };
    let v8 = SheetV8 {
        v7,
        shop_sales: sheet.shop_sales.clone(),
    };
    let v9 = SheetV9 {
        v8,
        progress: sheet
            .quests
            .iter()
            .filter(|q| q.progress.iter().any(|n| *n > 0))
            .map(|q| (q.quest.clone(), q.progress.clone()))
            .collect(),
    };
    let v10 = SheetV10 {
        v9,
        karma: sheet.progress.karma,
    };
    let v11 = SheetV11 {
        v10,
        companions: sheet.companions.iter().map(|(m, r, _)| (m.clone(), *r)).collect(),
        summoned: sheet.summoned,
    };
    let v12 = SheetV12 {
        v11,
        names: sheet
            .companions
            .iter()
            .enumerate()
            .filter_map(|(i, (_, _, n))| Some((u8::try_from(i).ok()?, n.clone()?)))
            .collect(),
    };
    let v13 = SheetV13 {
        v12,
        look: sheet.look.clone(),
    };
    let v14 = SheetV14 {
        v13,
        home_plots: sheet.home_plots.clone(),
    };
    let v15 = SheetV15 {
        v14,
        home_furniture: sheet.home_furniture.clone(),
    };
    let v16 = SheetV16 {
        v15,
        home_storage: sheet.home_storage.clone(),
    };
    let v17 = SheetV17 {
        v16,
        lore_read: sheet.lore_read.clone(),
    };
    let v18 = SheetV18 {
        v17,
        factions: sheet.factions.clone(),
    };
    let v19 = SheetV19 {
        v18,
        home_town: sheet.home_town.clone(),
    };
    postcard::to_stdvec(&v19)
        .map(|b| (SHEET_VERSION, b))
        .map_err(|e| RepoError::Corrupt(e.to_string()))
}

pub(crate) fn decode(version: u16, bytes: &[u8]) -> Result<SavedSheet, RepoError> {
    match version {
        1 => postcard::from_bytes::<SheetV1>(bytes)
            .map(|v1| SavedSheet::from(SheetV2::from(v1)))
            .map_err(|e| RepoError::Corrupt(format!("sheet v1: {e}"))),
        2 => postcard::from_bytes::<SheetV2>(bytes)
            .map(SavedSheet::from)
            .map_err(|e| RepoError::Corrupt(format!("sheet v2: {e}"))),
        3 => postcard::from_bytes::<SheetV3>(bytes)
            .map(SavedSheet::from)
            .map_err(|e| RepoError::Corrupt(format!("sheet v3: {e}"))),
        4 => postcard::from_bytes::<SheetV4>(bytes)
            .map(SavedSheet::from)
            .map_err(|e| RepoError::Corrupt(format!("sheet v4: {e}"))),
        5 => postcard::from_bytes::<SheetV5>(bytes)
            .map(SavedSheet::from)
            .map_err(|e| RepoError::Corrupt(format!("sheet v5: {e}"))),
        6 => postcard::from_bytes::<SheetV6>(bytes)
            .map(SavedSheet::from)
            .map_err(|e| RepoError::Corrupt(format!("sheet v6: {e}"))),
        7 => postcard::from_bytes::<SheetV7>(bytes)
            .map(SavedSheet::from)
            .map_err(|e| RepoError::Corrupt(format!("sheet v7: {e}"))),
        8 => postcard::from_bytes::<SheetV8>(bytes)
            .map(SavedSheet::from)
            .map_err(|e| RepoError::Corrupt(format!("sheet v8: {e}"))),
        9 => postcard::from_bytes::<SheetV9>(bytes)
            .map(SavedSheet::from)
            .map_err(|e| RepoError::Corrupt(format!("sheet v9: {e}"))),
        10 => postcard::from_bytes::<SheetV10>(bytes)
            .map(SavedSheet::from)
            .map_err(|e| RepoError::Corrupt(format!("sheet v10: {e}"))),
        11 => postcard::from_bytes::<SheetV11>(bytes)
            .map(SavedSheet::from)
            .map_err(|e| RepoError::Corrupt(format!("sheet v11: {e}"))),
        12 => postcard::from_bytes::<SheetV12>(bytes)
            .map(SavedSheet::from)
            .map_err(|e| RepoError::Corrupt(format!("sheet v12: {e}"))),
        13 => postcard::from_bytes::<SheetV13>(bytes)
            .map(SavedSheet::from)
            .map_err(|e| RepoError::Corrupt(format!("sheet v13: {e}"))),
        14 => postcard::from_bytes::<SheetV14>(bytes)
            .map(SavedSheet::from)
            .map_err(|e| RepoError::Corrupt(format!("sheet v14: {e}"))),
        15 => postcard::from_bytes::<SheetV15>(bytes)
            .map(SavedSheet::from)
            .map_err(|e| RepoError::Corrupt(format!("sheet v15: {e}"))),
        16 => postcard::from_bytes::<SheetV16>(bytes)
            .map(SavedSheet::from)
            .map_err(|e| RepoError::Corrupt(format!("sheet v16: {e}"))),
        19 => postcard::from_bytes::<SheetV19>(bytes)
            .map(SavedSheet::from)
            .map_err(|e| RepoError::Corrupt(format!("sheet v19: {e}"))),
        18 => postcard::from_bytes::<SheetV18>(bytes)
            .map(SavedSheet::from)
            .map_err(|e| RepoError::Corrupt(format!("sheet v18: {e}"))),
        17 => postcard::from_bytes::<SheetV17>(bytes)
            .map(SavedSheet::from)
            .map_err(|e| RepoError::Corrupt(format!("sheet v17: {e}"))),
        v => Err(RepoError::Corrupt(format!("unknown sheet version {v}"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v1_rows_read_as_v2() {
        let old = postcard::to_stdvec(&SheetV1 { appearance: 4 }).unwrap();
        let s = decode(1, &old).unwrap();
        assert_eq!(s, SavedSheet::default());
    }

    #[test]
    fn v2_roundtrip() {
        let s = SavedSheet {
            look: vec![
                ("body".into(), "body_a".into(), "skin_3".into()),
                ("hair_style".into(), "short".into(), "black".into()),
                ("cape".into(), "red".into(), String::new()),
            ],
            coins: 150,
            backpack: vec![
                None,
                Some(SavedStack {
                    item: "glow_herb".into(),
                    qty: 3,
                }),
            ],
            quests: vec![SavedQuest {
                quest: "first_steps".into(),
                completed: true,
                talked: 1,
                completed_at: 1_700_000_000,
                progress: vec![3, 0, 1],
            }],
            affinity: vec![("herbalist".into(), 5)],
            progress: SavedProgress {
                level: 7,
                xp: 30,
                max_level: 8,
                attributes: [10, 9, 5, 5, 5, 5],
                free_points: 2,
                class: Some("warrior".into()),
                proficiencies: vec![("sword".into(), 12, 3)],
                techniques: vec![("double_cut".into(), 2, 5)],
                titles: vec!["wolf_bane".into()],
                counters: vec![("kills".into(), "wolf".into(), 9)],
                karma: -42,
            },
            items: vec![SavedItem {
                id: 77,
                item: "sword".into(),
                equipped: Some(0),
                slot: 0,
                hidden: vec![(0, 3)],
                appraised: true,
                durability: (90, 120),
                crafter: Some("kaio".into()),
                rarity: Some(1),
                mastery: 12,
                power: Some(SavedPower::Technique("double_cut".into())),
            }],
            recipes: vec!["iron_sword".into()],
            hp: 40,
            locked_until: 99,
            shop_sales: vec![("village_store".into(), 1200, 1_700_000_100)],
            companions: vec![
                ("wolf".into(), 0, Some("Fang".into())),
                ("bear".into(), 1_700_000_200, None),
            ],
            summoned: Some(1),
            home_plots: vec![(0, "wheat".into(), 20_000), (3, "carrot".into(), 20_001)],
            home_furniture: vec![("oak_chair".into(), 503, -4)],
            home_storage: vec![("grain".into(), 12)],
            lore_read: vec!["old_road".into()],
            factions: vec![("folk".into(), 35), ("bandits".into(), -120)],
            home_town: Some(("hollow".into(), 1_700_000_300)),
        };
        let (v, bytes) = encode(&s).unwrap();
        assert_eq!(v, 19);
        assert_eq!(decode(v, &bytes).unwrap(), s);
        // The same sheet as v18 wrote it: no home town.
        let v18 = postcard::from_bytes::<SheetV19>(&bytes).unwrap().v18;
        let old18 = decode(18, &postcard::to_stdvec(&v18).unwrap()).unwrap();
        assert_eq!(old18.home_town, None);
        assert_eq!(old18.factions, s.factions);
        // The same sheet as v17 wrote it: no standing with anyone.
        let v17 = v18.v17;
        let old17 = decode(17, &postcard::to_stdvec(&v17).unwrap()).unwrap();
        assert!(old17.factions.is_empty());
        assert_eq!(old17.lore_read, s.lore_read);
        // The same sheet as v16 wrote it: nothing read yet.
        let v16 = v17.v16;
        let old16 = decode(16, &postcard::to_stdvec(&v16).unwrap()).unwrap();
        assert!(old16.lore_read.is_empty());
        assert_eq!(old16.home_storage, s.home_storage);
        // The same sheet as v15 wrote it: an empty storage.
        let v15 = v16.v15;
        let old15 = decode(15, &postcard::to_stdvec(&v15).unwrap()).unwrap();
        assert!(old15.home_storage.is_empty());
        assert_eq!(old15.home_furniture, s.home_furniture);
        // The same sheet as v14 wrote it: no furniture.
        let v14 = v15.v14;
        let old14 = decode(14, &postcard::to_stdvec(&v14).unwrap()).unwrap();
        assert!(old14.home_furniture.is_empty());
        assert_eq!(old14.home_plots, s.home_plots);
        // The same sheet as v13 wrote it: nothing grows.
        let v13 = v14.v13;
        let old13 = decode(13, &postcard::to_stdvec(&v13).unwrap()).unwrap();
        assert!(old13.home_plots.is_empty());
        assert_eq!(old13.look, s.look);
        // The same sheet as v12 wrote it: the look by part from its four
        // fields; other parts (`cape`) are not in v12 and take their first.
        let v12 = v13.v12;
        let old = decode(12, &postcard::to_stdvec(&v12).unwrap()).unwrap();
        assert_eq!(old.look, s.look[..2].to_vec());
    }

    #[test]
    fn v2_rows_read_as_v3() {
        let old = postcard::to_stdvec(&SheetV2 {
            appearance: 2,
            coins: 5,
            backpack: vec![],
            quests: vec![],
            affinity: vec![],
        })
        .unwrap();
        let s = decode(2, &old).unwrap();
        assert_eq!((s.coins, s.progress.level, s.items.len()), (5, 0, 0));
    }
}
