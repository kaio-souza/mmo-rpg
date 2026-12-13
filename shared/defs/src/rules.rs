//! Conditions and effects of dialogue options. Formats in
//! Kept generic: new kinds
//! (title, rank, class, time of day) are appended as variants.

use crate::quest::Names;
use base::{ItemId, QuestId, RecipeId, TechniqueId};
use serde::{Deserialize, Serialize};

/// Deepest nesting of `All`/`Any`/`Not`.
const MAX_DEPTH: u32 = 8;
/// Effects of one option.
pub const MAX_EFFECTS: usize = 16;
/// Affinity runs from -100 to 100.
pub const AFFINITY_MAX: i32 = 100;
/// Karma, the hidden morality of a character, runs from -1000 to 1000.
pub const KARMA_MAX: i32 = 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(feature = "editor", derive(schemars::JsonSchema))]
pub enum QuestStatus {
    NotStarted,
    Active,
    Completed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Condition {
    Item {
        item: ItemId,
        qty: u32,
    },
    Coins(u64),
    Quest {
        quest: QuestId,
        state: QuestStatus,
    },
    QuestReady(QuestId),
    /// Affinity with the NPC of the dialogue, at least this much.
    Affinity(i32),
    All(Vec<Condition>),
    Any(Vec<Condition>),
    Not(Box<Condition>),
    /// The player already knows this recipe (so a lesson is not offered twice).
    RecipeKnown(RecipeId),
    /// The player already knows this technique.
    TechniqueKnown(TechniqueId),
    /// The player's karma is at least this much (`Not` for at most).
    Karma(i32),
    /// This server goal (`goals/<id>.ron`) was reached.
    GoalDone(String),
    /// Night, day or a weather in the NPC's zone now.
    Moment(crate::Moment),
    /// The quest is on offer: a quest with `offer: Always` always is; a
    /// world quest only while the world asks for it.
    Offered(QuestId),
    /// The legitimacy of the town that holds the NPC's zone is below this
    /// (false where there is no town or it has no legitimacy).
    LegitimacyBelow(u16),
    /// This event (`events/<id>.ron`) is running.
    EventActive(String),
    /// The character's standing with the faction is at least this much.
    FactionStanding {
        faction: String,
        at_least: i32,
    },
    /// The vote on this motion (`council` of the town that holds the NPC's
    /// zone) is open now.
    VoteOpen(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    GiveItem {
        item: ItemId,
        qty: u32,
    },
    TakeItem {
        item: ItemId,
        qty: u32,
    },
    GiveCoins(u64),
    TakeCoins(u64),
    /// Coins to the treasury of the town that holds the NPC's zone (the
    /// town's legitimacy may rise with them).
    Donate(u64),
    /// Puts a motion of the council of the town that holds the NPC's zone to a vote.
    Propose(String),
    /// Votes on an open motion of that council.
    Vote {
        proposal: String,
        yes: bool,
    },
    /// Moves the character's standing with a faction (kept within -1000 to 1000).
    FactionChange {
        faction: String,
        delta: i32,
    },
    StartQuest(QuestId),
    CompleteQuest(QuestId),
    /// Added to the affinity with the NPC of the dialogue.
    Affinity(i32),
    /// Gives only what is missing for the player to hold `qty`
    /// (a gift that does not pile up).
    TopUpItem {
        item: ItemId,
        qty: u32,
    },
    /// Phase 8: teaches a recipe; already known is not an error.
    LearnRecipe(RecipeId),
    /// Teaches a technique at level 1 (the first magic comes
    /// from an NPC); already known is not an error.
    LearnTechnique(TechniqueId),
    /// Takes the player to this tile of the world (any zone) and ends the
    /// dialogue: a ferryman, a gate keeper.
    Teleport(base::TilePos),
    /// Added to the player's karma (hidden; clamped to the range).
    Karma(i32),
    /// A barber: the player's hair style becomes this one
    /// (`appearance.ron`).
    SetHairStyle(String),
    /// A barber: the player's hair colour becomes this one.
    SetHairColor(String),
    /// The part (first) of the player's look takes this option (second),
    /// both ids of `appearance.ron`: a tailor, a quest's reward.
    SetPart(String, String),
    /// The part (first) takes this colour of its palette (second): a dyer.
    SetPartColor(String, String),
    /// Opens a piece of lore (`lore/`) for the player to read and adds it
    /// to their journal: a sign, a lectern, a sage telling a story.
    ReadLore(String),
}

#[derive(Debug, Deserialize, Serialize)]
#[cfg_attr(feature = "editor", derive(schemars::JsonSchema))]
pub(crate) enum ConditionFile {
    Item {
        #[cfg_attr(feature = "editor", schemars(with = "crate::editor::ItemRef"))]
        item: String,
        qty: u32,
    },
    Coins(u64),
    Quest {
        #[cfg_attr(feature = "editor", schemars(with = "crate::editor::QuestRef"))]
        quest: String,
        state: QuestStatus,
    },
    QuestReady(#[cfg_attr(feature = "editor", schemars(with = "crate::editor::QuestRef"))] String),
    Affinity(i32),
    All(Vec<ConditionFile>),
    Any(Vec<ConditionFile>),
    Not(Box<ConditionFile>),
    RecipeKnown(#[cfg_attr(feature = "editor", schemars(with = "crate::editor::RecipeRef"))] String),
    TechniqueKnown(#[cfg_attr(feature = "editor", schemars(with = "crate::editor::TechniqueRef"))] String),
    Karma(i32),
    GoalDone(#[cfg_attr(feature = "editor", schemars(with = "crate::editor::GoalRef"))] String),
    Moment(crate::Moment),
    Offered(#[cfg_attr(feature = "editor", schemars(with = "crate::editor::QuestRef"))] String),
    LegitimacyBelow(u16),
    EventActive(#[cfg_attr(feature = "editor", schemars(with = "crate::editor::EventRef"))] String),
    FactionStanding {
        #[cfg_attr(feature = "editor", schemars(with = "crate::editor::FactionRef"))]
        faction: String,
        at_least: i32,
    },
    VoteOpen(String),
}

#[derive(Debug, Deserialize, Serialize)]
#[cfg_attr(feature = "editor", derive(schemars::JsonSchema))]
pub(crate) enum EffectFile {
    GiveItem {
        #[cfg_attr(feature = "editor", schemars(with = "crate::editor::ItemRef"))]
        item: String,
        qty: u32,
    },
    TakeItem {
        #[cfg_attr(feature = "editor", schemars(with = "crate::editor::ItemRef"))]
        item: String,
        qty: u32,
    },
    GiveCoins(u64),
    TakeCoins(u64),
    Donate(u64),
    Propose(String),
    Vote {
        proposal: String,
        yes: bool,
    },
    FactionChange {
        #[cfg_attr(feature = "editor", schemars(with = "crate::editor::FactionRef"))]
        faction: String,
        delta: i32,
    },
    StartQuest(#[cfg_attr(feature = "editor", schemars(with = "crate::editor::QuestRef"))] String),
    CompleteQuest(#[cfg_attr(feature = "editor", schemars(with = "crate::editor::QuestRef"))] String),
    Affinity(i32),
    TopUpItem {
        #[cfg_attr(feature = "editor", schemars(with = "crate::editor::ItemRef"))]
        item: String,
        qty: u32,
    },
    LearnRecipe(#[cfg_attr(feature = "editor", schemars(with = "crate::editor::RecipeRef"))] String),
    LearnTechnique(#[cfg_attr(feature = "editor", schemars(with = "crate::editor::TechniqueRef"))] String),
    /// Takes the player to this tile of the world and ends the dialogue.
    Teleport(base::TilePos),
    Karma(i32),
    SetHairStyle(String),
    SetHairColor(String),
    SetPart(String, String),
    SetPartColor(String, String),
    ReadLore(#[cfg_attr(feature = "editor", schemars(with = "crate::editor::LoreRef"))] String),
}

/// The part `SetHairStyle` and `SetHairColor` change (older dialogues).
pub const HAIR_PART: &str = "hair_style";

fn item(names: &Names<'_>, problems: &mut Vec<String>, id: &str, qty: u32) -> Option<ItemId> {
    if qty == 0 {
        problems.push(format!("item `{id}`: qty must be at least 1"));
    }
    let found = names.items.get(id).copied();
    if found.is_none() {
        problems.push(format!("item `{id}` not found"));
    }
    found
}

fn quest(names: &Names<'_>, problems: &mut Vec<String>, id: &str) -> Option<QuestId> {
    let found = names.quests.get(id).copied();
    if found.is_none() {
        problems.push(format!("quest `{id}` not found"));
    }
    found
}

fn affinity(problems: &mut Vec<String>, v: i32) {
    if !(-AFFINITY_MAX..=AFFINITY_MAX).contains(&v) {
        problems.push(format!("affinity {v} must be -{AFFINITY_MAX} to {AFFINITY_MAX}"));
    }
}

pub(crate) fn karma(problems: &mut Vec<String>, v: i32) {
    if !(-KARMA_MAX..=KARMA_MAX).contains(&v) {
        problems.push(format!("karma {v} must be -{KARMA_MAX} to {KARMA_MAX}"));
    }
}

pub(crate) fn condition(
    names: &Names<'_>,
    problems: &mut Vec<String>,
    file: &ConditionFile,
    depth: u32,
) -> Option<Condition> {
    if depth > MAX_DEPTH {
        problems.push(format!("condition nested deeper than {MAX_DEPTH}"));
        return None;
    }
    let list = |problems: &mut Vec<String>, v: &[ConditionFile]| -> Option<Vec<Condition>> {
        let out: Vec<Condition> = v
            .iter()
            .filter_map(|c| condition(names, problems, c, depth + 1))
            .collect();
        (out.len() == v.len()).then_some(out)
    };
    Some(match file {
        ConditionFile::Item { item: i, qty } => Condition::Item {
            item: item(names, problems, i, *qty)?,
            qty: *qty,
        },
        ConditionFile::Coins(n) => Condition::Coins(*n),
        ConditionFile::Quest { quest: q, state } => Condition::Quest {
            quest: quest(names, problems, q)?,
            state: *state,
        },
        ConditionFile::QuestReady(q) => Condition::QuestReady(quest(names, problems, q)?),
        ConditionFile::Offered(q) => Condition::Offered(quest(names, problems, q)?),
        ConditionFile::LegitimacyBelow(n) => Condition::LegitimacyBelow(*n),
        ConditionFile::FactionStanding { faction, at_least } => {
            if !names.factions.contains(faction) {
                problems.push(format!("faction `{faction}` not found"));
                return None;
            }
            Condition::FactionStanding {
                faction: faction.clone(),
                at_least: *at_least,
            }
        }
        ConditionFile::VoteOpen(p) => Condition::VoteOpen(p.clone()),
        ConditionFile::EventActive(e) => {
            if !names.events.contains(e) {
                problems.push(format!("event `{e}` not found"));
                return None;
            }
            Condition::EventActive(e.clone())
        }
        ConditionFile::Affinity(v) => {
            affinity(problems, *v);
            Condition::Affinity(*v)
        }
        ConditionFile::Karma(v) => {
            karma(problems, *v);
            Condition::Karma(*v)
        }
        ConditionFile::GoalDone(g) => {
            if !names.goals.contains_key(g) {
                problems.push(format!("goal `{g}` not found"));
                return None;
            }
            Condition::GoalDone(g.clone())
        }
        ConditionFile::Moment(m) => Condition::Moment(*m),
        ConditionFile::All(v) => Condition::All(list(problems, v)?),
        ConditionFile::Any(v) => Condition::Any(list(problems, v)?),
        ConditionFile::Not(c) => Condition::Not(Box::new(condition(names, problems, c, depth + 1)?)),
        ConditionFile::RecipeKnown(name) => match names.recipes.get(name) {
            Some(r) => Condition::RecipeKnown(*r),
            None => {
                problems.push(format!("recipe `{name}` not found"));
                return None;
            }
        },
        ConditionFile::TechniqueKnown(name) => match names.techniques.get(name) {
            Some(t) => Condition::TechniqueKnown(*t),
            None => {
                problems.push(format!("technique `{name}` not found"));
                return None;
            }
        },
    })
}

pub(crate) fn effect(names: &Names<'_>, problems: &mut Vec<String>, file: &EffectFile) -> Option<Effect> {
    Some(match file {
        EffectFile::GiveItem { item: i, qty } => Effect::GiveItem {
            item: item(names, problems, i, *qty)?,
            qty: *qty,
        },
        EffectFile::TakeItem { item: i, qty } => Effect::TakeItem {
            item: item(names, problems, i, *qty)?,
            qty: *qty,
        },
        EffectFile::GiveCoins(n) => Effect::GiveCoins(*n),
        EffectFile::TakeCoins(n) => Effect::TakeCoins(*n),
        EffectFile::Donate(n) => Effect::Donate(*n),
        EffectFile::Propose(p) => Effect::Propose(p.clone()),
        EffectFile::Vote { proposal, yes } => Effect::Vote {
            proposal: proposal.clone(),
            yes: *yes,
        },
        EffectFile::FactionChange { faction, delta } => {
            if !names.factions.contains(faction) {
                problems.push(format!("faction `{faction}` not found"));
                return None;
            }
            Effect::FactionChange {
                faction: faction.clone(),
                delta: *delta,
            }
        }
        EffectFile::StartQuest(q) => Effect::StartQuest(quest(names, problems, q)?),
        EffectFile::CompleteQuest(q) => Effect::CompleteQuest(quest(names, problems, q)?),
        EffectFile::Affinity(v) => {
            affinity(problems, *v);
            Effect::Affinity(*v)
        }
        EffectFile::TopUpItem { item: i, qty } => Effect::TopUpItem {
            item: item(names, problems, i, *qty)?,
            qty: *qty,
        },
        EffectFile::LearnRecipe(name) => match names.recipes.get(name) {
            Some(r) => Effect::LearnRecipe(*r),
            None => {
                problems.push(format!("recipe `{name}` not found"));
                return None;
            }
        },
        EffectFile::Teleport(p) => Effect::Teleport(*p),
        EffectFile::Karma(v) => {
            karma(problems, *v);
            Effect::Karma(*v)
        }
        EffectFile::SetHairStyle(id) => {
            if !names.looks.has_option(HAIR_PART, id) {
                problems.push(format!("hair style `{id}` not found in appearance.ron"));
                return None;
            }
            Effect::SetHairStyle(id.clone())
        }
        EffectFile::SetHairColor(id) => {
            if !names.looks.has_color(HAIR_PART, id) {
                problems.push(format!("hair colour `{id}` not found in appearance.ron"));
                return None;
            }
            Effect::SetHairColor(id.clone())
        }
        EffectFile::SetPart(part, id) => {
            if !names.looks.has_option(part, id) {
                problems.push(format!("part `{part}` has no option `{id}` in appearance.ron"));
                return None;
            }
            Effect::SetPart(part.clone(), id.clone())
        }
        EffectFile::SetPartColor(part, id) => {
            if !names.looks.has_color(part, id) {
                problems.push(format!("part `{part}` has no colour `{id}` in its palette"));
                return None;
            }
            Effect::SetPartColor(part.clone(), id.clone())
        }
        EffectFile::ReadLore(id) => {
            if !names.lore.contains_key(id) {
                problems.push(format!("lore `{id}` not found"));
                return None;
            }
            Effect::ReadLore(id.clone())
        }
        EffectFile::LearnTechnique(name) => match names.techniques.get(name) {
            Some(t) => Effect::LearnTechnique(*t),
            None => {
                problems.push(format!("technique `{name}` not found"));
                return None;
            }
        },
    })
}

/// The motions a condition asks about.
pub(crate) fn condition_proposals<'a>(c: &'a Condition, out: &mut Vec<&'a str>) {
    match c {
        Condition::VoteOpen(p) => out.push(p),
        Condition::All(v) | Condition::Any(v) => v.iter().for_each(|c| condition_proposals(c, out)),
        Condition::Not(c) => condition_proposals(c, out),
        _ => {}
    }
}
