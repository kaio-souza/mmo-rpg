//! Content definitions, loading of `content/` and validation.
//!
//! Phase 3 covers texts, zones,
//! NPCs, dialogues (with conditions and effects), items, quests and script
//! sources.
//!
//! The only IO in `shared/` lives in [`load`]; everything else works on text
//! already in memory.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod appearance;
mod assets;
mod catalog;
mod craft;
mod damage;
mod dungeon;
mod economy;
#[cfg(feature = "editor")]
pub mod editor;
mod effect;
mod emote;
mod event;
mod faction;
mod format;
mod formulas;
mod gift;
mod goal;
mod home;
mod item;
mod law;
mod load;
mod locales;
mod lore;
mod npc;
mod object;
pub mod premium;
mod problem;
mod progress;
mod quest;
mod rank;
mod rules;
mod signal;
mod social;
mod sound;
mod statuses;
mod tame;
mod town;
mod zone;

pub use appearance::{
    AppearanceDef, LookPartDef, MAX_LOOK_OPTIONS, Palette, PaletteColor, PartOption, SavedLook,
    look_name_key, look_palette_key, look_part_key,
};
pub use assets::AssetNames;
pub use catalog::{Catalog, ContentProblem, ValidatedCatalog};
pub use craft::{
    MAX_MATERIALS, Material, NodeDef, NodeSpawn, RecipeDef, node_name_key, recipe_desc_key, recipe_name_key,
};
pub use damage::{DamageTypeDef, RESIST_MAX, RESIST_MIN, damage_type_name_key};
pub use dungeon::{
    DungeonDef, FINDER_READY_SECS, Lockout, MAX_DUNGEON_PARTY, MAX_RAID_PARTY, MAX_STAGES, Role, RoleNeed,
    Stage, StageFile, dungeon_name_key,
};
pub use economy::{
    LootTableDef, PRICE_PERMILLE, Purse, ShopDef, ShopStock, buy_price, repair_price, sell_price,
};
pub use effect::{
    BURST_LIFE, Burst, EFFECT_EVENTS, EffectConfig, MAX_BOLT_TRAVEL, MAX_BURST_COLORS, MAX_BURST_COUNT,
    MAX_BURST_GRAVITY, MAX_BURST_RISE, MAX_BURST_SIZE, MAX_BURST_SPEED, TechniqueEffects, parse_hex_color,
};
pub use emote::{DEFAULT_EMOTE_COOLDOWN_TICKS, EmoteDef, emote_name_key};
pub use event::{EVENT_SECS, EventDef, EventEffect, event_name_key};
pub use faction::{FactionDef, STANDING_MAX, faction_name_key};
pub use format::{CONTENT_FORMAT, FORMAT_FILE, Upgraded, format_of, format_text, upgrade};
pub use formulas::{Attributes, CombatFormulas, EconomyFormulas, Formulas, ProgressionFormulas};
pub use gift::{Gift, GiftDef, MAX_GIFTS, gift_desc_key, gift_name_key};
pub use goal::{GoalDef, goal_desc_key, goal_name_key};
pub use home::{CropDef, HomeDef, MAX_PLOTS, crop_name_key, home_plot_key};
pub use item::{
    ArmorSlot, Binding, Equip, Furniture, HiddenRoll, ItemDef, ItemLight, MAX_FURNITURE_STORAGE,
    MAX_LIGHT_RADIUS, MAX_STACK, UseEffect, item_desc_key, item_name_key,
};
pub use law::{LawDef, LawEffect, TaxSort, law_desc_key, law_name_key};
pub use load::{ContentErrors, from_text, load, read_effects, read_files, read_sounds};
pub use locales::{LocaleDef, parse_locales};
pub use lore::{LoreDef, MAX_LORE_PAGES, lore_page_key, lore_title_key};
pub use npc::{DialogueDef, DialogueNode, DialogueOption, MAX_OPTIONS, NpcDef, NpcSpawn, name_key};
pub use object::{MAX_OBJECT_SIDE, ObjectDef, ObjectSpawn, PlacedObject};
pub use problem::{ProblemPart, TEMPLATES as PROBLEM_TEMPLATES, problem_parts};
pub use progress::{
    Announce, Buff, BuffStat, COUNTER_FAMILIES, COUNTER_KEYS, ClassDef, ClassReq, ClassSpecial, LootDef,
    MAX_AREA, MAX_STATUS_TICKS, MonsterDef, MonsterPhase, PercentBonus, ProficiencyDef, ProficiencyKind,
    SPECIAL_MAX, SpecialAttributeDef, Status, StatusKind, TechniqueDef, TitleBonus, TitleDef, TitleTrigger,
    UNARMED, Unique, class_name_key, counter_key_kind, title_name_key,
};
pub use quest::{
    MAX_OBJECTIVES, MAX_PATROL_POINTS, Objective, Offer, QuestDef, Rank, Reward, WorldOffer, quest_desc_key,
    quest_name_key,
};
pub use rank::{MAX_RANKING_SIZE, RankBy, RankingDef, ranking_name_key};
pub use rules::{AFFINITY_MAX, Condition, Effect, HAIR_PART, KARMA_MAX, MAX_EFFECTS, QuestStatus};
pub use signal::{Direction, Measure, SignalDef, Streak, TICKS_PER_SECOND, TownStat, WINDOW_SECS_MAX};
pub use social::{
    BountyRules, ChatRules, FameCounter, FameRules, FriendRules, GuildRules, MAX_ATTACHMENTS, MAX_FRIENDS,
    MAX_GUILD_NAME, MAX_GUILD_TAG, MailRules, MarketRules, MarriageRules, MentorRules, PartyLoot, PartyRules,
    SocialRules, fame,
};
pub use sound::{
    AmbientArea, DEFAULT_MUSIC_FADE, EventSounds, FULL_VOLUME, MAX_SOUND_VARIANTS, MUSIC_SCREENS,
    SOUND_LICENSES, SOUND_SAMPLE_RATE, ScreenMusic, SoundConfig, SoundEvent, SoundFile, ZoneMusic,
    valid_file as valid_sound_file,
};
pub use statuses::{StatusDef, status_desc_key, status_name_key};
pub use tame::{Tame, TameReq};
pub use town::{
    Citizenship, Council, Evasion, Foreign, Guards, Legitimacy, MAX_LEGITIMACY, MAX_POLICY_ROWS,
    MAX_PROPOSALS, MAX_RELATIONS, Motion, PolicyCond, PolicyDo, PolicyRow, Proposal, Relation, Stance, Taxes,
    TownDef, VOTE_SECS, proposal_key, town_name_key,
};
pub use zone::{
    DENSE_SPAWN, HANDOFF_DEPTH, InstanceRule, MAX_FLOOR, MAX_VIEW_RADIUS, MAX_ZONE_SIDE, Moment,
    MonsterSpawn, PortalDef, Rect, RegionDef, RegionKind, SEAM_BAND, TileDef, Weather, WeatherChance,
    ZoneDef, in_workshop, neighbors, region_of, weather_at, zone_at,
};
