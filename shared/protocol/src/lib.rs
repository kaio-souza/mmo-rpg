//! Messages between client and server and how they become bytes: the
//! contract between both sides.
//!
//! Message lists:
//! `protocolo-fase2.md`, `protocolo-fase3.md`.
//!
//! Frame: `u32` little endian length, then the `postcard` payload.
//! Decoding untrusted bytes never panics: bad input is a `ProtocolError`.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod account;
mod chunk;
mod frame;
mod msg;
mod social;
mod wire_locale;

pub use account::{
    CharacterSummary, DeviceToken, InvalidPassword, Password, Preference, SessionToken, proof_ok, solve_proof,
};
pub use chunk::{
    CHUNK_MARGIN, CHUNK_SIZE, CHUNK_TILES, ChunkTiles, ChunkTilesError, KEEP_CHUNKS, TILE_BLOCKS, TILE_FLOOR,
    TILE_HIDES, TILE_SWITCH, chunk_kept, chunk_of, sight_line,
};
pub use frame::{
    EncodedEntity, MAX_CLIENT_FRAME, MAX_SERVER_FRAME, ProtocolError, decode_frame, encode, encode_diff,
    encode_entity, encode_snapshot,
};
pub use msg::{
    AdminCommand, AppearanceInfo, AssetEntry, BestiaryInfo, ChatChannel, ChunkObject, Citizen, ClientMsg,
    ColorInfo, CombatEvent, CompanionInfo, CouncilInfo, Diff, DungeonInfo, Entity, EntityKind, EntityName,
    EquipInfo, EquipSlot, ErrorCode, FinderDungeon, FinderInfo, FinderReady, GiftInfo, InstanceInfo,
    InviteKind, ItemInfo, ItemSlot, JoinInfo, LightInfo, LoreInfo, MotionInfo, NamedInfo, ObjectiveView,
    PairStance, PartInfo, PartOptionInfo, PartyView, QuestEntry, QuestMarker, QuestState, RankingId,
    ReasonId, RecipeInfo, RoleInfo, ServerMsg, ShopLine, ShopView, StageInfo, StandingInfo, StatsInfo,
    StorageView, TechniqueInfo, TechniqueUse, TitleBonusInfo, TownInfo, TradeView, UseInfo, VoteInfo,
    ZoneInfo,
};
pub use social::{
    AskKind, GuildInfo, GuildName, GuildTag, HomeVisits, ListingInfo, LootRule, MailInfo, MailKind,
    MailSubject, MarketView, Person, SocialMsg, SocialRulesInfo, SocialView,
};

/// Incompatible changes bump this; the server refuses other versions.
pub const PROTOCOL_VERSION: u16 = 53;

/// Client messages per second per connection (`server-net` enforces it).
pub const MAX_CLIENT_MSGS_PER_SEC: u32 = 30;

/// Options of one dialogue node; the client numbers them 1 to 9 (`defs`
/// refuses more, `defs::MAX_OPTIONS`).
pub const MAX_DIALOGUE_OPTIONS: usize = 9;

/// Largest piece of a text pack in one `TextPack` frame, well under
/// `MAX_SERVER_FRAME`.
pub const TEXT_PACK_PART: usize = 512 * 1024;

/// Files of the asset manifest in one `AssetManifest` frame.
pub const ASSET_MANIFEST_PART: usize = 200;

/// Bytes of a file in one `AssetFile` frame, well under `MAX_SERVER_FRAME`.
pub const ASSET_FILE_PART: usize = 512 * 1024;

/// Files a client may ask for in one `RequestAssets`; it must fit
/// `MAX_CLIENT_FRAME` (a `u16` index takes at most 3 bytes).
pub const MAX_ASSET_REQUEST: usize = 128;

/// Largest file the server offers, and the client accepts.
pub const MAX_ASSET_BYTES: usize = 16 * 1024 * 1024;

/// Most files in one manifest.
pub const MAX_ASSET_FILES: usize = 8192;

/// The hash of a file's bytes in the manifest: FNV-1a, 64 bits. It tells
/// "the same file" apart from "another one"; it is not a defence against an
/// attacker (the connection is TLS).
pub fn asset_hash(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

/// The hash of a whole manifest: of every path, hash and size in order.
pub fn manifest_hash(files: &[AssetEntry]) -> u64 {
    let mut bytes = Vec::new();
    for f in files {
        bytes.extend_from_slice(f.path.as_bytes());
        bytes.push(0);
        bytes.extend_from_slice(&f.hash.to_le_bytes());
        bytes.extend_from_slice(&f.size.to_le_bytes());
    }
    asset_hash(&bytes)
}

/// A path of the manifest is safe to join under `assets/`: relative, `/`
/// separated, no empty, `.` or `..` step, no hidden file, no `\` or `:`.
pub fn valid_asset_path(path: &str) -> bool {
    !path.is_empty()
        && path.len() <= 160
        && path
            .split('/')
            .all(|s| !s.is_empty() && !s.starts_with('.') && !s.contains(['\\', ':', '\0']))
}

/// Cuts a manifest into `AssetManifest` messages, in order.
pub fn asset_manifest_parts(hash: u64, files: &[AssetEntry]) -> Vec<ServerMsg> {
    let chunks: Vec<&[AssetEntry]> = if files.is_empty() {
        vec![files]
    } else {
        files.chunks(ASSET_MANIFEST_PART).collect()
    };
    let parts = u16::try_from(chunks.len()).unwrap_or(u16::MAX);
    chunks
        .into_iter()
        .take(usize::from(parts))
        .enumerate()
        .map(|(i, c)| ServerMsg::AssetManifest {
            hash,
            part: u16::try_from(i).unwrap_or(u16::MAX),
            parts,
            files: c.to_vec(),
        })
        .collect()
}

/// Cuts one file into `AssetFile` messages, in order.
pub fn asset_file_parts(hash: u64, index: u16, data: &[u8]) -> Vec<ServerMsg> {
    let chunks: Vec<&[u8]> = if data.is_empty() {
        vec![data]
    } else {
        data.chunks(ASSET_FILE_PART).collect()
    };
    let parts = u16::try_from(chunks.len()).unwrap_or(u16::MAX);
    chunks
        .into_iter()
        .take(usize::from(parts))
        .enumerate()
        .map(|(i, c)| ServerMsg::AssetFile {
            hash,
            index,
            part: u16::try_from(i).unwrap_or(u16::MAX),
            parts,
            data: c.to_vec(),
        })
        .collect()
}

/// Cuts a compressed text pack into `TextPack` messages, in order.
pub fn text_pack_parts(
    locale: base::Locale,
    content_hash: u64,
    data: &[u8],
    part_size: usize,
) -> Vec<ServerMsg> {
    let chunks: Vec<&[u8]> = if data.is_empty() {
        vec![data]
    } else {
        data.chunks(part_size.max(1)).collect()
    };
    let parts = u16::try_from(chunks.len()).unwrap_or(u16::MAX);
    chunks
        .into_iter()
        .take(usize::from(parts))
        .enumerate()
        .map(|(i, c)| ServerMsg::TextPack {
            locale,
            content_hash,
            part: u16::try_from(i).unwrap_or(u16::MAX),
            parts,
            data: c.to_vec(),
        })
        .collect()
}

/// Farthest `Move` destination, in tiles (`server` enforces it).
pub const MAX_MOVE_DISTANCE: u32 = 32;
