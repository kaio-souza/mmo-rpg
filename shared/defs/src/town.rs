//! Towns (`content/towns/<id>.ron`): a treasury, taxes and a ceiling for the
//! zones a town holds ([towns](../../../docs/towns-and-politics.md)). A tax is
//! a share of what already changes hands there: of each NPC shop purchase
//! and of the coins a player trade moves. The share goes to the treasury
//! instead of being destroyed; prices do not change ([D56](../../../docs/decisions.md)).
//! Above the ceiling, the overflow is destroyed (a sink).
//!
//! ```ron
//! // content/towns/hollow.ron
//! (
//!     zones: ["meadow"],
//!     treasury: 5000,     // coins the town starts with
//!     ceiling: 200000,    // above it, the overflow is destroyed
//!     taxes: (shop_permille: 50, trade_permille: 20),
//! )
//! ```
//!
//! A town may also pay guards and have a legitimacy, which is how it falls
//! into (and climbs out of) a spiral: an empty treasury cannot pay the guards,
//! legitimacy falls, taxes are evaded, less is collected ([D115](../../../docs/decisions.md)).
//!
//! ```ron
//!     guards: Some((npc: Some("guard"), wanted: 4, wage: 20, pay_every_secs: 3600)),
//!     legitimacy: Some((start: 700, unpaid_guard: -15, quest_completed: 5, recover_per_window: 1, window_secs: 600)),
//!     evasion: [(below: 400, permille: 300), (below: 200, permille: 700)],
//! ```
//!
//! A town may react on its own with a **policy table** ([D118](../../../docs/decisions.md)):
//! rows that turn one of the designer's laws on and off, or start one of
//! the designer's events, by what the town measures (treasury, legitimacy,
//! a signal). The leader never gets a power the file did not list.
//!
//! ```ron
//!     policy: [
//!         // Treasury under 300: the heavy levy is on, until it is over 800.
//!         (on: TreasuryBelow(300), off: Some(TreasuryAbove(800)), then: Law("levy")),
//!         // People lose trust (under 250): the town holds a fair (again only after trust came back).
//!         (on: LegitimacyBelow(250), then: Event("harvest_fair")),
//!     ],
//! ```
//!
//! A town may be governed by its players, within limits the designer sets
//! (a **council**, [D119](../../../docs/decisions.md)): a closed list of motions
//! a player may put to a vote, a vote that lasts a while and needs a quorum,
//! and the motion is carried out only if more say yes than no.
//!
//! ```ron
//!     council: Some((vote_secs: 600, quorum: 3, min_level: 5, cooldown_secs: 3600, proposals: [
//!         (id: "holiday", motion: LawOn("tax_holiday")),
//!         (id: "end_holiday", motion: LawOff("tax_holiday")),
//!     ])),
//! ```
//!
//! A character may be a **citizen** of one town, its home town
//! ([D121](../../../docs/decisions.md)): it joins from the town window, the
//! fee is destroyed, and it may join another only after the cooldown. Those
//! who are not citizens pay `foreign` rates on top: a shop costs them more,
//! a trade takes more of the coins they receive; it goes to the treasury.
//!
//! ```ron
//!     citizenship: Some((fee: 500, min_level: 3, cooldown_secs: 604800)),
//!     foreign: (shop_permille: 50, trade_permille: 20),
//! ```
//!
//! A town may also say how it treats the citizens of **another town**
//! ([D122](../../../docs/decisions.md)): an alliance (they count as its own
//! citizens), a tariff of its own instead of `foreign`, or an embargo (they
//! may neither buy from its shops nor trade in its zones).
//!
//! ```ron
//!     relations: [
//!         (town: "harbor", stance: Allied),
//!         (town: "ridge", stance: Tariff((shop_permille: 150, trade_permille: 80))),
//!         (town: "ashfall", stance: Embargo),
//!     ],
//! ```
//!
//! Texts: `town.<id>.name`, and `town.<id>.proposal.<proposal id>` for each motion.

use crate::npc::valid_id;
use base::{TextId, ZoneId};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Tax rates in thousandths (0..=1000).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, Default)]
#[cfg_attr(feature = "editor", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields, default)]
pub struct Taxes {
    /// Of each NPC shop purchase in the town's zones.
    pub shop_permille: u16,
    /// Of the coins each side gives in a player trade in the town's zones.
    pub trade_permille: u16,
}

/// What a player who is not a citizen of the town pays on top, in
/// thousandths: of a shop price (the player pays more) and of the coins
/// they receive in a trade ([D121](../../../docs/decisions.md)). It goes to
/// the treasury, less what the town's people evade.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, Default)]
#[cfg_attr(feature = "editor", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields, default)]
pub struct Foreign {
    pub shop_permille: u16,
    pub trade_permille: u16,
}

/// How a town treats the citizens of another one (D122).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(feature = "editor", derive(schemars::JsonSchema))]
pub enum Stance {
    /// They count as its own citizens: no foreign rate.
    Allied,
    /// They pay these foreign rates instead of the town's own.
    Tariff(Foreign),
    /// They may not buy from its shops nor trade in its zones.
    Embargo,
}

/// One relation: how the town treats the citizens of `town`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(feature = "editor", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Relation {
    #[cfg_attr(feature = "editor", schemars(with = "crate::editor::TownRef"))]
    pub town: String,
    pub stance: Stance,
}

/// Most relations a town lists.
pub const MAX_RELATIONS: usize = 16;

/// How a character becomes a citizen of the town (its home town, one at
/// a time). The fee is destroyed (a sink); a character that joined a town
/// waits `cooldown_secs` before it may join another.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(feature = "editor", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Citizenship {
    pub fee: u64,
    #[serde(default)]
    pub min_level: u8,
    #[serde(default)]
    pub cooldown_secs: u32,
}

/// Guards the town pays out of its treasury. The NPC that stands for them
/// (`npc`, placed in the town's zones like any NPC) is on duty in the share
/// of its places that the pay covers.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(feature = "editor", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Guards {
    /// The NPC that stands for a guard (none: only paid, never seen).
    #[serde(default)]
    #[cfg_attr(feature = "editor", schemars(with = "Option<crate::editor::NpcRef>"))]
    pub npc: Option<String>,
    /// How many it pays.
    pub wanted: u16,
    /// Coins per guard per pay.
    pub wage: u32,
    /// Seconds between pays.
    pub pay_every_secs: u32,
}

/// How legitimacy moves (0..=1000).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(feature = "editor", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Legitimacy {
    /// Where it starts and where it drifts back to.
    pub start: u16,
    /// Added for each guard left unpaid at a pay (negative).
    pub unpaid_guard: i16,
    /// Added when a world quest this town funded is completed.
    #[serde(default)]
    pub quest_completed: u16,
    /// Steps toward `start` each window when nothing else happens.
    #[serde(default)]
    pub recover_per_window: u16,
    /// Seconds per window.
    pub window_secs: u32,
    /// Every `donation_unit` coins donated to the town (`Donate`) add
    /// `donation_gain` (0: a donation only fills the treasury).
    #[serde(default)]
    pub donation_unit: u32,
    #[serde(default)]
    pub donation_gain: u16,
}

/// Taxes not collected while legitimacy is below `below`: the share goes
/// to the sink instead of the treasury.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(feature = "editor", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Evasion {
    pub below: u16,
    /// Of the tax that is not collected (0 to 1000).
    pub permille: u16,
}

/// Legitimacy range.
pub const MAX_LEGITIMACY: u16 = 1000;
/// Most motions a council may vote on.
pub const MAX_PROPOSALS: usize = 8;
/// Shortest and longest a vote may last, in seconds.
pub const VOTE_SECS: (u32, u32) = (60, 7 * 24 * 60 * 60);

/// What a motion does when it passes.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(feature = "editor", derive(schemars::JsonSchema))]
pub enum Motion {
    /// The law is switched on in the town.
    LawOn(#[cfg_attr(feature = "editor", schemars(with = "crate::editor::LawRef"))] String),
    /// The law is switched off in the town.
    LawOff(#[cfg_attr(feature = "editor", schemars(with = "crate::editor::LawRef"))] String),
}

/// One motion players may put to a vote.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(feature = "editor", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Proposal {
    /// A name for the motion, `[a-z0-9_]`, unique in the town.
    pub id: String,
    pub motion: Motion,
}

/// How a town's players govern it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(feature = "editor", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Council {
    /// How long a vote stays open.
    pub vote_secs: u32,
    /// Votes (yes and no) a vote needs to count.
    pub quorum: u16,
    /// Level a character needs to propose or vote.
    #[serde(default)]
    pub min_level: u8,
    /// A motion may be put again only this long after its vote ended.
    #[serde(default)]
    pub cooldown_secs: u32,
    pub proposals: Vec<Proposal>,
}
/// Most rows of a policy table.
pub const MAX_POLICY_ROWS: usize = 16;

/// What a policy row looks at.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(feature = "editor", derive(schemars::JsonSchema))]
pub enum PolicyCond {
    /// Coins in the treasury are below this.
    TreasuryBelow(u64),
    /// Coins in the treasury are above this.
    TreasuryAbove(u64),
    /// The town's legitimacy is below this (the town needs `legitimacy`).
    LegitimacyBelow(u16),
    /// The town's legitimacy is above this.
    LegitimacyAbove(u16),
    /// This [signal](crate::signal) is on (high for its patience).
    SignalOn(#[cfg_attr(feature = "editor", schemars(with = "crate::editor::SignalRef"))] String),
    /// This signal is not on.
    SignalCalm(#[cfg_attr(feature = "editor", schemars(with = "crate::editor::SignalRef"))] String),
}

/// What a policy row does.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(feature = "editor", derive(schemars::JsonSchema))]
pub enum PolicyDo {
    /// The law is on in this town while the row holds (it is the
    /// designer's live switch that wins over the row).
    Law(#[cfg_attr(feature = "editor", schemars(with = "crate::editor::LawRef"))] String),
    /// The event starts when the row begins to hold, and may start again
    /// only after the row stopped holding.
    Event(#[cfg_attr(feature = "editor", schemars(with = "crate::editor::EventRef"))] String),
}

/// One row of a policy table.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(feature = "editor", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct PolicyRow {
    /// The row begins to hold when this does.
    pub on: PolicyCond,
    /// It stops holding when this does; without it, when `on` stops.
    #[serde(default)]
    pub off: Option<PolicyCond>,
    /// What it does.
    pub then: PolicyDo,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TownDef {
    pub id: String,
    /// `town.<id>.name`.
    pub name: TextId,
    pub zones: Vec<ZoneId>,
    /// Coins the treasury starts with.
    pub treasury: u64,
    /// Above this the treasury overflows and the excess is destroyed.
    pub ceiling: u64,
    pub taxes: Taxes,
    pub guards: Option<Guards>,
    pub legitimacy: Option<Legitimacy>,
    /// By `below`, ascending.
    pub evasion: Vec<Evasion>,
    /// The laws it starts with (the designer turns them on and off live).
    pub laws: Vec<String>,
    /// How it reacts on its own.
    pub policy: Vec<PolicyRow>,
    /// How its players govern it.
    pub council: Option<Council>,
    /// How a character becomes its citizen.
    pub citizenship: Option<Citizenship>,
    /// What those who are not its citizens pay on top.
    pub foreign: Foreign,
    /// How it treats the citizens of other towns.
    pub relations: Vec<Relation>,
}

impl TownDef {
    /// How the town treats the citizens of `home` (`None`: no relation, the
    /// `foreign` rates apply).
    pub fn stance_to(&self, home: &str) -> Option<Stance> {
        self.relations.iter().find(|r| r.town == home).map(|r| r.stance)
    }

    /// The thousandths of a tax that are not collected at this legitimacy:
    /// of the lowest band the town is under.
    pub fn evasion_at(&self, legitimacy: u16) -> u16 {
        self.evasion
            .iter()
            .find(|e| legitimacy < e.below)
            .map_or(0, |e| e.permille)
    }

    /// The part of `amount` a tax of `permille` takes (rounded down).
    pub fn share(amount: u64, permille: u16) -> u64 {
        let p = u128::from(permille.min(1000));
        u64::try_from(u128::from(amount) * p / 1000).unwrap_or(0)
    }
}

#[derive(Debug, Deserialize, Serialize)]
#[cfg_attr(feature = "editor", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub(crate) struct TownFile {
    /// The zones whose shops and trades pay this town's taxes.
    #[cfg_attr(feature = "editor", schemars(with = "Vec<crate::editor::ZoneRef>"))]
    pub zones: Vec<String>,
    /// Coins the treasury starts with.
    #[serde(default)]
    pub treasury: u64,
    /// Above this the overflow is destroyed.
    pub ceiling: u64,
    #[serde(default)]
    pub taxes: Taxes,
    /// Guards the town pays.
    #[serde(default)]
    pub guards: Option<Guards>,
    /// How its legitimacy moves.
    #[serde(default)]
    pub legitimacy: Option<Legitimacy>,
    /// Taxes evaded at low legitimacy.
    #[serde(default)]
    pub evasion: Vec<Evasion>,
    /// Laws in force from the start.
    #[serde(default)]
    #[cfg_attr(feature = "editor", schemars(with = "Vec<crate::editor::LawRef>"))]
    pub laws: Vec<String>,
    /// Rows that turn laws on and off and start events by what the town measures.
    #[serde(default)]
    pub policy: Vec<PolicyRow>,
    /// Motions the town's players may vote on.
    #[serde(default)]
    pub council: Option<Council>,
    /// How a character becomes its citizen.
    #[serde(default)]
    pub citizenship: Option<Citizenship>,
    /// What those who are not its citizens pay on top.
    #[serde(default)]
    pub foreign: Foreign,
    /// How it treats the citizens of other towns.
    #[serde(default)]
    pub relations: Vec<Relation>,
}

/// `town.<town>.proposal.<proposal>`: the sentence a motion is voted by.
pub fn proposal_key(town: &str, proposal: &str) -> String {
    format!("town.{town}.proposal.{proposal}")
}

pub fn town_name_key(id: &str) -> String {
    format!("town.{id}.name")
}

pub(crate) fn parse_town(id: &str, text: &str) -> Result<TownFile, String> {
    if !valid_id(id) {
        return Err(format!("town id `{id}` must be [a-z0-9_]"));
    }
    let f: TownFile = ron::from_str(text).map_err(|e| format!("{id}.ron: {e}"))?;
    if f.zones.is_empty() {
        return Err("a town holds at least one zone".into());
    }
    if f.ceiling == 0 {
        return Err("the ceiling must be at least 1".into());
    }
    if f.treasury > f.ceiling {
        return Err("the starting treasury is above the ceiling".into());
    }
    for (name, v) in [
        ("taxes.shop_permille", f.taxes.shop_permille),
        ("taxes.trade_permille", f.taxes.trade_permille),
        ("foreign.shop_permille", f.foreign.shop_permille),
        ("foreign.trade_permille", f.foreign.trade_permille),
    ] {
        if v > 1000 {
            return Err(format!("{name} is {v}: a rate is 0 to 1000 thousandths"));
        }
    }
    if let Some(c) = &f.citizenship
        && c.fee == 0
    {
        return Err("citizenship: the fee is at least 1".into());
    }
    if f.foreign != Foreign::default() && f.citizenship.is_none() {
        return Err("foreign rates need citizenship: else no one could avoid them".into());
    }
    if f.relations.len() > MAX_RELATIONS {
        return Err(format!("at most {MAX_RELATIONS} relations"));
    }
    let mut seen = std::collections::BTreeSet::new();
    for r in &f.relations {
        if r.town == id || !seen.insert(r.town.as_str()) {
            return Err(format!(
                "relation with `{}`: not the town itself, and once per town",
                r.town
            ));
        }
        if let Stance::Tariff(t) = r.stance
            && (t.shop_permille > 1000 || t.trade_permille > 1000)
        {
            return Err("a tariff is 0 to 1000 thousandths".into());
        }
    }
    if let Some(g) = &f.guards
        && (g.wanted == 0 || g.wage == 0 || g.pay_every_secs < 10)
    {
        return Err("guards: wanted and wage at least 1, pay_every_secs at least 10".into());
    }
    if let Some(l) = &f.legitimacy {
        if l.start > MAX_LEGITIMACY || l.window_secs < 10 {
            return Err(format!(
                "legitimacy: start goes to {MAX_LEGITIMACY}, window_secs is at least 10"
            ));
        }
        if l.unpaid_guard > 0 {
            return Err("legitimacy: unpaid_guard is a loss (zero or negative)".into());
        }
    }
    if !f.evasion.is_empty() && f.legitimacy.is_none() {
        return Err("evasion needs legitimacy".into());
    }
    let mut last = 0;
    for e in &f.evasion {
        if e.permille > 1000 || e.below > MAX_LEGITIMACY || e.below <= last {
            return Err(
                "evasion: bands go by ascending `below` (1 to 1000) with a permille of 0 to 1000".into(),
            );
        }
        last = e.below;
    }
    Ok(f)
}

/// Towns, checked, sorted by id. `zone_id` finds a zone by name; a zone
/// belongs to one town at most.
#[allow(clippy::too_many_arguments)]
pub(crate) fn validate_towns(
    files: &BTreeMap<String, String>,
    keys: &i18n::KeyTable,
    zone_id: impl Fn(&str) -> Option<ZoneId>,
    npc_exists: impl Fn(&str) -> bool,
    law_exists: impl Fn(&str) -> bool,
    signal_exists: impl Fn(&str) -> bool,
    event_exists: impl Fn(&str) -> bool,
    mut err: impl FnMut(String, String),
) -> Vec<TownDef> {
    let mut out: Vec<TownDef> = Vec::with_capacity(files.len());
    let mut held: BTreeMap<ZoneId, String> = BTreeMap::new();
    for (id, text) in files {
        let path = format!("towns/{id}.ron");
        let f = match parse_town(id, text) {
            Ok(f) => f,
            Err(m) => {
                err(path, m);
                continue;
            }
        };
        let mut zones = Vec::new();
        let mut ok = true;
        if f.policy.len() > MAX_POLICY_ROWS {
            err(
                path.clone(),
                format!("a policy has at most {MAX_POLICY_ROWS} rows"),
            );
            ok = false;
        }
        for (i, row) in f.policy.iter().enumerate() {
            let at = format!("policy row {}", i + 1);
            for cond in std::iter::once(&row.on).chain(row.off.as_ref()) {
                match cond {
                    PolicyCond::LegitimacyBelow(_) | PolicyCond::LegitimacyAbove(_)
                        if f.legitimacy.is_none() =>
                    {
                        err(path.clone(), format!("{at}: the town has no legitimacy"));
                        ok = false;
                    }
                    PolicyCond::SignalOn(sig) | PolicyCond::SignalCalm(sig) if !signal_exists(sig) => {
                        err(path.clone(), format!("{at}: signal `{sig}` not found"));
                        ok = false;
                    }
                    _ => {}
                }
            }
            match &row.then {
                PolicyDo::Law(l) if !law_exists(l) => {
                    err(path.clone(), format!("{at}: law `{l}` not found"));
                    ok = false;
                }
                PolicyDo::Event(e) if !event_exists(e) => {
                    err(path.clone(), format!("{at}: event `{e}` not found"));
                    ok = false;
                }
                _ => {}
            }
        }
        if let Some(c) = &f.council {
            if !(VOTE_SECS.0..=VOTE_SECS.1).contains(&c.vote_secs) || c.quorum == 0 {
                err(
                    path.clone(),
                    format!(
                        "council: vote_secs goes from {} to {}, quorum is at least 1",
                        VOTE_SECS.0, VOTE_SECS.1
                    ),
                );
                ok = false;
            }
            if c.proposals.is_empty() || c.proposals.len() > MAX_PROPOSALS {
                err(path.clone(), format!("council: 1 to {MAX_PROPOSALS} proposals"));
                ok = false;
            }
            let mut seen = std::collections::BTreeSet::new();
            for p in &c.proposals {
                if !valid_id(&p.id) || !seen.insert(p.id.as_str()) {
                    err(
                        path.clone(),
                        format!("council: proposal id `{}` must be [a-z0-9_] and unique", p.id),
                    );
                    ok = false;
                }
                let (Motion::LawOn(l) | Motion::LawOff(l)) = &p.motion;
                if !law_exists(l) {
                    err(path.clone(), format!("council: law `{l}` not found"));
                    ok = false;
                }
                let key = proposal_key(id, &p.id);
                if keys.id(&key).is_none() {
                    err(path.clone(), format!("text `{key}` missing"));
                    ok = false;
                }
            }
        }
        for r in &f.relations {
            match files.get(&r.town).map(|t| parse_town(&r.town, t)) {
                Some(Ok(o)) if o.citizenship.is_some() => {}
                Some(_) => {
                    err(
                        path.clone(),
                        format!("relation: town `{}` takes no citizens, so it has none", r.town),
                    );
                    ok = false;
                }
                None => {
                    err(path.clone(), format!("relation: town `{}` not found", r.town));
                    ok = false;
                }
            }
        }
        for law in f.laws.iter().filter(|l| !law_exists(l)) {
            err(path.clone(), format!("law `{law}` not found"));
            ok = false;
        }
        if let Some(npc) = f.guards.as_ref().and_then(|g| g.npc.as_deref())
            && !npc_exists(npc)
        {
            err(path.clone(), format!("guards: npc `{npc}` not found"));
            ok = false;
        }
        for name in &f.zones {
            let Some(z) = zone_id(name) else {
                err(path.clone(), format!("zone `{name}` not found"));
                ok = false;
                continue;
            };
            if let Some(other) = held.get(&z) {
                err(
                    path.clone(),
                    format!("zone `{name}` already belongs to the town `{other}`"),
                );
                ok = false;
            } else {
                held.insert(z, id.clone());
                zones.push(z);
            }
        }
        let Some(name) = keys.id(&town_name_key(id)) else {
            err(path, format!("text `{}` missing", town_name_key(id)));
            continue;
        };
        if ok {
            out.push(TownDef {
                id: id.clone(),
                name,
                zones,
                treasury: f.treasury,
                ceiling: f.ceiling,
                taxes: f.taxes,
                guards: f.guards,
                legitimacy: f.legitimacy,
                evasion: f.evasion,
                laws: f.laws,
                policy: f.policy,
                council: f.council,
                citizenship: f.citizenship,
                foreign: f.foreign,
                relations: f.relations,
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_checks_the_numbers() {
        let ok = r#"(zones: ["meadow"], treasury: 10, ceiling: 100, taxes: (shop_permille: 50))"#;
        let f = parse_town("hollow", ok).unwrap();
        assert_eq!(
            (
                f.treasury,
                f.ceiling,
                f.taxes.shop_permille,
                f.taxes.trade_permille
            ),
            (10, 100, 50, 0)
        );
        for bad in [
            r#"(zones: [], ceiling: 100)"#,
            r#"(zones: ["a"], ceiling: 0)"#,
            r#"(zones: ["a"], treasury: 101, ceiling: 100)"#,
            r#"(zones: ["a"], ceiling: 100, taxes: (shop_permille: 1001))"#,
            r#"(zones: ["a"], ceiling: 100, colour: 1)"#,
        ] {
            assert!(parse_town("hollow", bad).is_err(), "{bad}");
        }
        assert!(parse_town("Bad", ok).is_err());
    }

    #[test]
    fn guards_legitimacy_and_evasion_are_checked() {
        let ok = r#"(zones: ["a"], ceiling: 100,
            guards: Some((wanted: 2, wage: 5, pay_every_secs: 60)),
            legitimacy: Some((start: 700, unpaid_guard: -50, window_secs: 600)),
            evasion: [(below: 200, permille: 700), (below: 400, permille: 300)])"#;
        let f = parse_town("hollow", ok).unwrap();
        let town = TownDef {
            id: "hollow".into(),
            name: base::TextId::new(0),
            zones: Vec::new(),
            treasury: 0,
            ceiling: 100,
            taxes: Taxes::default(),
            guards: f.guards,
            legitimacy: f.legitimacy,
            evasion: f.evasion,
            laws: f.laws,
            policy: f.policy,
            council: f.council,
            citizenship: f.citizenship,
            foreign: f.foreign,
            relations: f.relations,
        };
        // The lowest band the town is under; none at 400 or more.
        assert_eq!(
            [100, 199, 200, 399, 400, 1000].map(|l| town.evasion_at(l)),
            [700, 700, 300, 300, 0, 0]
        );
        for bad in [
            r#"(zones: ["a"], ceiling: 100, guards: Some((wanted: 0, wage: 5, pay_every_secs: 60)))"#,
            r#"(zones: ["a"], ceiling: 100, legitimacy: Some((start: 1001, unpaid_guard: -1, window_secs: 60)))"#,
            r#"(zones: ["a"], ceiling: 100, legitimacy: Some((start: 500, unpaid_guard: 5, window_secs: 60)))"#,
            r#"(zones: ["a"], ceiling: 100, evasion: [(below: 400, permille: 300)])"#,
            r#"(zones: ["a"], ceiling: 100, legitimacy: Some((start: 500, unpaid_guard: -1, window_secs: 60)), evasion: [(below: 400, permille: 300), (below: 200, permille: 700)])"#,
        ] {
            assert!(parse_town("hollow", bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn relations_are_read_and_checked() {
        let ok = r#"(zones: ["a"], ceiling: 100, relations: [
            (town: "b", stance: Allied),
            (town: "c", stance: Tariff((shop_permille: 150))),
            (town: "d", stance: Embargo)])"#;
        let f = parse_town("hollow", ok).unwrap();
        assert_eq!(f.relations.len(), 3);
        assert_eq!(
            f.relations[1].stance,
            Stance::Tariff(Foreign {
                shop_permille: 150,
                trade_permille: 0
            })
        );
        for bad in [
            r#"(zones: ["a"], ceiling: 100, relations: [(town: "hollow", stance: Allied)])"#,
            r#"(zones: ["a"], ceiling: 100, relations: [(town: "b", stance: Allied), (town: "b", stance: Embargo)])"#,
            r#"(zones: ["a"], ceiling: 100, relations: [(town: "b", stance: Tariff((shop_permille: 1001)))])"#,
        ] {
            assert!(parse_town("hollow", bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_council_is_read_and_checked() {
        let ok = r#"(zones: ["a"], ceiling: 100,
            council: Some((vote_secs: 600, quorum: 3, min_level: 5, cooldown_secs: 60,
                proposals: [(id: "holiday", motion: LawOn("tax_holiday")), (id: "end", motion: LawOff("tax_holiday"))])))"#;
        let f = parse_town("hollow", ok).unwrap();
        let c = f.council.unwrap();
        assert_eq!((c.quorum, c.proposals.len()), (3, 2));
        assert_eq!(c.proposals[1].motion, Motion::LawOff("tax_holiday".into()));
        assert!(
            parse_town(
                "hollow",
                r#"(zones: ["a"], ceiling: 100, council: Some((vote_secs: 600, quorum: 1, proposals: [(id: "x", motion: Burn("a"))])))"#
            )
            .is_err(),
            "a motion outside the closed list"
        );
    }

    #[test]
    fn a_policy_table_is_read() {
        let ok = r#"(zones: ["a"], ceiling: 100,
            legitimacy: Some((start: 500, unpaid_guard: -1, window_secs: 60)),
            policy: [
                (on: TreasuryBelow(30), off: Some(TreasuryAbove(80)), then: Law("levy")),
                (on: LegitimacyBelow(250), then: Event("fair")),
            ])"#;
        let f = parse_town("hollow", ok).unwrap();
        assert_eq!(f.policy.len(), 2);
        assert_eq!(f.policy[0].then, PolicyDo::Law("levy".into()));
        assert_eq!(f.policy[1].off, None);
        // A row that names something else is an error of the file.
        assert!(
            parse_town(
                "hollow",
                r#"(zones: ["a"], ceiling: 100, policy: [(on: Rich, then: Law("a"))])"#
            )
            .is_err()
        );
        assert!(
            parse_town(
                "hollow",
                r#"(zones: ["a"], ceiling: 100, policy: [(on: TreasuryBelow(1))])"#
            )
            .is_err()
        );
    }

    #[test]
    fn citizenship_and_foreign_rates_are_checked() {
        let ok = r#"(zones: ["a"], ceiling: 100,
            citizenship: Some((fee: 500, min_level: 3, cooldown_secs: 3600)),
            foreign: (shop_permille: 50))"#;
        let f = parse_town("hollow", ok).unwrap();
        assert_eq!(f.citizenship.map(|c| (c.fee, c.min_level)), Some((500, 3)));
        assert_eq!((f.foreign.shop_permille, f.foreign.trade_permille), (50, 0));
        for bad in [
            r#"(zones: ["a"], ceiling: 100, foreign: (trade_permille: 10))"#,
            r#"(zones: ["a"], ceiling: 100, citizenship: Some((fee: 0)))"#,
            r#"(zones: ["a"], ceiling: 100, citizenship: Some((fee: 1)), foreign: (shop_permille: 1001))"#,
        ] {
            assert!(parse_town("hollow", bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_share_rounds_down_and_never_overflows() {
        assert_eq!(TownDef::share(1000, 50), 50);
        assert_eq!(TownDef::share(19, 50), 0);
        assert_eq!(TownDef::share(u64::MAX, 1000), u64::MAX);
        assert_eq!(TownDef::share(100, 5000), 100);
    }
}
