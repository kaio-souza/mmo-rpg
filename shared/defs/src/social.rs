//! `content/social/rules.ron`: the rules of what players do together —
//! chat channels, friends, group loot, mail, the market, guilds, fame,
//! bounties, mentoring and marriage. Every field has a default, so a game
//! without the file gets them all.
//!
//! ```ron
//! // content/social/rules.ron
//! (
//!     chat: (global_level: 5, trade_cooldown_secs: 30),
//!     market: (fee_permille: 50),
//!     guilds: (found_cost: 10000, found_level: 10),
//! )
//! ```
//!
//! The players' own state (friends, letters, listings, guilds) lives in the
//! server's database, never here.

use serde::{Deserialize, Serialize};

/// Longest guild name and the tag shown beside members' names.
pub const MAX_GUILD_NAME: usize = 24;
pub const MAX_GUILD_TAG: usize = 5;
/// Most friends any rules may allow.
pub const MAX_FRIENDS: u16 = 200;
/// Most attachments a letter may carry.
pub const MAX_ATTACHMENTS: u8 = 12;

#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize, Serialize)]
#[cfg_attr(feature = "editor", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields, default)]
pub struct SocialRules {
    pub chat: ChatRules,
    pub friends: FriendRules,
    pub groups: PartyRules,
    pub mail: MailRules,
    pub market: MarketRules,
    pub guilds: GuildRules,
    pub fame: FameRules,
    pub bounties: BountyRules,
    pub mentoring: MentorRules,
    pub marriage: MarriageRules,
}

/// Chat channels besides the local one and whispers: the group channel is
/// always on; the server-wide channels have a level and a pace.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(feature = "editor", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields, default)]
pub struct ChatRules {
    /// The channel every player online reads.
    pub global: bool,
    /// Level needed to speak in it (keeps new throwaway characters out).
    pub global_level: u8,
    /// Seconds between two lines of one player in it.
    pub global_cooldown_secs: u32,
    /// The channel for buying and selling.
    pub trade: bool,
    pub trade_level: u8,
    pub trade_cooldown_secs: u32,
    /// Level needed to put a link in the World or Trade channel.
    pub link_level: u8,
    /// Seconds in which the same line sent again on World or Trade is
    /// refused (0: repeats are allowed).
    pub repeat_window_secs: u32,
}

impl Default for ChatRules {
    fn default() -> Self {
        ChatRules {
            global: true,
            global_level: 3,
            global_cooldown_secs: 10,
            trade: true,
            trade_level: 3,
            trade_cooldown_secs: 20,
            link_level: 5,
            repeat_window_secs: 30,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(feature = "editor", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields, default)]
pub struct FriendRules {
    /// Friends per character (1 to 200).
    pub max: u16,
    /// Tell a character when a friend comes online or leaves.
    pub online_notice: bool,
}

impl Default for FriendRules {
    fn default() -> Self {
        FriendRules {
            max: 50,
            online_notice: true,
        }
    }
}

/// Who takes what a monster drops when a group kills it. New rules are
/// appended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Deserialize, Serialize)]
#[cfg_attr(feature = "editor", derive(schemars::JsonSchema))]
pub enum PartyLoot {
    /// The one who struck the last blow.
    #[default]
    FreeForAll,
    /// Members near the kill take turns.
    RoundRobin,
    /// The leader, when near the kill (else the one who struck).
    Leader,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(feature = "editor", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields, default)]
pub struct PartyRules {
    /// The loot rule of a new group; its leader may change it.
    pub loot: PartyLoot,
    /// A kill counts for the quests of every member near it, not only for
    /// those who earned its XP.
    pub share_kills: bool,
}

impl Default for PartyRules {
    fn default() -> Self {
        PartyRules {
            loot: PartyLoot::FreeForAll,
            share_kills: true,
        }
    }
}

/// Letters between characters, with items and coins attached. The market,
/// bounties and mentoring deliver through the mailbox too.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(feature = "editor", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields, default)]
pub struct MailRules {
    pub on: bool,
    /// Copper per letter (destroyed: a coin sink).
    pub postage: u64,
    /// Copper more per attached stack or piece.
    pub per_attachment: u64,
    /// Stacks and pieces per letter (up to 12).
    pub max_attachments: u8,
    /// Level needed to send letters (reading is always open); the Mail
    /// button shows from this level, or with the first letter.
    pub min_level: u8,
}

impl Default for MailRules {
    fn default() -> Self {
        MailRules {
            on: true,
            postage: 10,
            per_attachment: 5,
            max_attachments: 6,
            min_level: 0,
        }
    }
}

/// One market for the whole server: a seller lists a stack or a piece at a
/// price, a buyer anywhere pays it, both get a letter.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(feature = "editor", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields, default)]
pub struct MarketRules {
    pub on: bool,
    /// Copper to list, kept even when nothing sells (a coin sink).
    pub listing_cost: u64,
    /// The market keeps this much of each sale, in thousandths (a sink).
    pub fee_permille: u32,
    /// Hours a listing stays; then it comes back by letter.
    pub listing_hours: u32,
    /// Listings per character at once.
    pub max_listings: u16,
    /// Level needed to list and buy; the Market button shows from it.
    pub min_level: u8,
}

impl Default for MarketRules {
    fn default() -> Self {
        MarketRules {
            on: true,
            listing_cost: 10,
            fee_permille: 50,
            listing_hours: 48,
            max_listings: 20,
            min_level: 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(feature = "editor", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields, default)]
pub struct GuildRules {
    pub on: bool,
    /// Copper to found one (destroyed: a coin sink).
    pub found_cost: u64,
    /// Level needed to found one.
    pub found_level: u8,
    /// Members of a guild, the leader included.
    pub max_members: u16,
}

impl Default for GuildRules {
    fn default() -> Self {
        GuildRules {
            on: true,
            found_cost: 10_000,
            found_level: 10,
            max_members: 50,
        }
    }
}

/// Fame: a public number of what a character did, worked out from its
/// sheet whenever it is needed (never stored).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(feature = "editor", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields, default)]
pub struct FameRules {
    /// Fame per title owned.
    pub per_title: u32,
    /// Fame per quest completed.
    pub per_quest: u32,
    /// Fame from declared counters: `points` for every `per` counted.
    pub counters: Vec<FameCounter>,
}

impl Default for FameRules {
    fn default() -> Self {
        FameRules {
            per_title: 10,
            per_quest: 5,
            counters: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(feature = "editor", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct FameCounter {
    /// A family of `counters.ron`.
    #[cfg_attr(feature = "editor", schemars(with = "crate::editor::CounterFamilyRef"))]
    pub family: String,
    /// One key of it; empty: the whole family.
    #[cfg_attr(feature = "editor", schemars(with = "crate::editor::CounterKeyRef"))]
    #[serde(default)]
    pub key: String,
    #[cfg_attr(feature = "editor", schemars(range(min = 1)))]
    pub per: u32,
    #[cfg_attr(feature = "editor", schemars(range(min = 1)))]
    pub points: u32,
}

/// A price on a character's head: whoever defeats them in PvP ground
/// takes it, by letter.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(feature = "editor", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields, default)]
pub struct BountyRules {
    pub on: bool,
    /// Least copper one bounty may add.
    pub min: u64,
    /// The share kept when it is placed, in thousandths (a sink).
    pub fee_permille: u32,
}

impl Default for BountyRules {
    fn default() -> Self {
        BountyRules {
            on: true,
            min: 100,
            fee_permille: 100,
        }
    }
}

/// A veteran takes a newcomer as apprentice; while the apprentice levels
/// up, the mentor is paid by letter.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(feature = "editor", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields, default)]
pub struct MentorRules {
    pub on: bool,
    /// Level a mentor needs.
    pub mentor_level: u8,
    /// Levels between mentor and apprentice, at least.
    pub level_gap: u8,
    /// The apprenticeship ends at this level.
    pub graduate_level: u8,
    /// Copper to the mentor for each level the apprentice gains (created:
    /// a coin source).
    pub reward_per_level: u64,
}

impl Default for MentorRules {
    fn default() -> Self {
        MentorRules {
            on: true,
            mentor_level: 20,
            level_gap: 10,
            graduate_level: 15,
            reward_per_level: 50,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(feature = "editor", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields, default)]
pub struct MarriageRules {
    pub on: bool,
    /// Level both need.
    pub min_level: u8,
    /// Copper the one who proposes pays when the other accepts (a sink).
    pub cost: u64,
    /// The whole server hears of a wedding.
    pub tell_server: bool,
}

impl Default for MarriageRules {
    fn default() -> Self {
        MarriageRules {
            on: true,
            min_level: 5,
            cost: 1000,
            tell_server: true,
        }
    }
}

impl SocialRules {
    /// Problems a loaded file may have (the counters it names are checked
    /// by the catalog).
    pub(crate) fn problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        if self.friends.max == 0 || self.friends.max > MAX_FRIENDS {
            out.push(format!("social/rules.ron: friends.max is 1 to {MAX_FRIENDS}"));
        }
        if self.mail.max_attachments > MAX_ATTACHMENTS {
            out.push(format!(
                "social/rules.ron: mail.max_attachments is at most {MAX_ATTACHMENTS}"
            ));
        }
        if self.market.fee_permille > 1000 || self.bounties.fee_permille > 1000 {
            out.push("social/rules.ron: fee_permille is at most 1000".into());
        }
        if self.market.on && (self.market.listing_hours == 0 || self.market.max_listings == 0) {
            out.push("social/rules.ron: market.listing_hours and market.max_listings are at least 1".into());
        }
        if self.guilds.on && self.guilds.max_members < 2 {
            out.push("social/rules.ron: guilds.max_members is at least 2".into());
        }
        if self.fame.counters.iter().any(|c| c.per == 0 || c.points == 0) {
            out.push("social/rules.ron: fame counters need per and points of at least 1".into());
        }
        out
    }
}

/// The fame of a sheet: titles, quests completed and counters, by the
/// rules. `counter(family, key)` reads the sheet's counters (empty key:
/// the family's total).
pub fn fame(rules: &FameRules, titles: usize, quests: usize, counter: impl Fn(&str, &str) -> u64) -> u64 {
    let titles = u64::try_from(titles).unwrap_or(u64::MAX);
    let quests = u64::try_from(quests).unwrap_or(u64::MAX);
    let mut total = titles
        .saturating_mul(u64::from(rules.per_title))
        .saturating_add(quests.saturating_mul(u64::from(rules.per_quest)));
    for c in &rules.counters {
        let n = counter(&c.family, &c.key) / u64::from(c.per.max(1));
        total = total.saturating_add(n.saturating_mul(u64::from(c.points)));
    }
    total
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_and_checks() {
        let r: SocialRules = ron::from_str("()").unwrap();
        assert!(r.problems().is_empty());
        let bad: SocialRules = ron::from_str("(friends: (max: 0), market: (fee_permille: 2000))").unwrap();
        assert_eq!(bad.problems().len(), 2);
    }

    #[test]
    fn fame_adds_titles_quests_and_counters() {
        let rules = FameRules {
            per_title: 10,
            per_quest: 5,
            counters: vec![FameCounter {
                family: "kills".into(),
                key: String::new(),
                per: 100,
                points: 3,
            }],
        };
        let f = fame(&rules, 2, 4, |f, _| if f == "kills" { 250 } else { 0 });
        assert_eq!(f, 20 + 20 + 6);
    }
}
