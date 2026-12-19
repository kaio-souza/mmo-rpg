//! Councils: the players of a town govern it within limits the designer set
//! ([D119](../../../docs/decisions.md)). A player puts one of the council's
//! motions to a vote (a dialogue effect), others vote yes or no, and when the
//! vote ends the motion is carried out if more said yes than no and the quorum
//! was reached. The gateway, the one place that sees every zone and the only
//! writer of the database, keeps the votes.

use super::*;
use persistence::CouncilVoteRow;
use std::collections::{BTreeMap, BTreeSet};

/// A vote that is open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Vote {
    pub(crate) ends_at: u64,
    pub(crate) yes: u32,
    pub(crate) no: u32,
    pub(crate) voters: BTreeSet<String>,
}

impl Vote {
    /// One more vote; `false` when `voter` already voted.
    pub(crate) fn cast(&mut self, voter: &str, yes: bool) -> bool {
        if !self.voters.insert(voter.to_owned()) {
            return false;
        }
        if yes {
            self.yes = self.yes.saturating_add(1);
        } else {
            self.no = self.no.saturating_add(1);
        }
        true
    }

    /// Carried out: more yes than no, and at least `quorum` votes.
    pub(crate) fn passes(&self, quorum: u16) -> bool {
        self.yes > self.no && self.yes.saturating_add(self.no) >= u32::from(quorum)
    }

    fn row(&self, town: &str, proposal: &str) -> CouncilVoteRow {
        CouncilVoteRow {
            town: town.to_owned(),
            proposal: proposal.to_owned(),
            ends_at: self.ends_at,
            yes: self.yes,
            no: self.no,
            voters: self.voters.iter().cloned().collect::<Vec<_>>().join(","),
        }
    }
}

#[derive(Default)]
pub(crate) struct CouncilLive {
    /// Open votes by `(town, motion)`.
    pub(crate) votes: BTreeMap<(String, String), Vote>,
    /// A motion may be put again at this unix second.
    pub(crate) waits: BTreeMap<(String, String), u64>,
}

impl CouncilLive {
    /// The motions being voted in a town.
    pub(crate) fn open_in(&self, town: &str) -> Vec<String> {
        self.votes
            .keys()
            .filter(|(t, _)| t == town)
            .map(|(_, p)| p.clone())
            .collect()
    }
}

impl Gateway {
    /// Reads the open votes once, before anyone enters.
    pub(super) async fn load_council(&mut self) {
        match self.repo.council_state().await {
            Ok((votes, waits)) => {
                for v in votes {
                    self.council.votes.insert(
                        (v.town, v.proposal),
                        Vote {
                            ends_at: v.ends_at,
                            yes: v.yes,
                            no: v.no,
                            voters: v
                                .voters
                                .split(',')
                                .filter(|s| !s.is_empty())
                                .map(str::to_owned)
                                .collect(),
                        },
                    );
                }
                self.council.waits = waits.into_iter().map(|(t, p, u)| ((t, p), u)).collect();
            }
            Err(e) => warn!(error = %e, "cannot read the councils' votes"),
        }
    }

    /// Who counts as one voter: the account, or the character in dev mode.
    fn voter_of(&self, player: PlayerId) -> Option<String> {
        let who = self.in_game.get(&player)?;
        Some(who.account.map_or_else(
            || format!("c{}", who.character.get()),
            |a| format!("a{}", a.get()),
        ))
    }

    /// Motions put to a vote and votes cast, in a zone's tick.
    pub(super) fn on_council_acts(&mut self, acts: Vec<sim::CouncilAct>) {
        let content = crate::content::slot_get(&self.cfg.slot);
        let cat = &content.catalog;
        let now = login::now_unix();
        for act in acts {
            let Some(town) = cat.towns().iter().find(|t| t.id == act.town) else {
                continue;
            };
            let Some(council) = &town.council else { continue };
            let Some(motion) = council.proposals.iter().find(|p| p.id == act.proposal) else {
                continue;
            };
            let Some(voter) = self.voter_of(act.player) else {
                continue;
            };
            let name = cat
                .keys()
                .id(&defs::proposal_key(&town.id, &motion.id))
                .map(|id| Arg::Ref(Box::new(TextRef::new(id))));
            let key = (act.town.clone(), act.proposal.clone());
            match act.kind {
                sim::CouncilKind::Propose => {
                    if self.council.votes.contains_key(&key) {
                        self.tell_player(act.player, "system.vote_open_already", Vec::new());
                        continue;
                    }
                    if self.council.waits.get(&key).is_some_and(|until| now < *until) {
                        self.tell_player(act.player, "system.vote_wait", Vec::new());
                        continue;
                    }
                    let (defs::Motion::LawOn(law) | defs::Motion::LawOff(law)) = &motion.motion;
                    let wanted = matches!(motion.motion, defs::Motion::LawOn(_));
                    if self.laws_in(town, cat).contains(law) == wanted {
                        self.tell_player(act.player, "system.vote_noop", Vec::new());
                        continue;
                    }
                    // The proposer's yes is the first vote.
                    let mut vote = Vote {
                        ends_at: now.saturating_add(u64::from(council.vote_secs)),
                        yes: 0,
                        no: 0,
                        voters: BTreeSet::new(),
                    };
                    vote.cast(&voter, true);
                    self.save_vote(&key, &vote);
                    self.council.votes.insert(key, vote);
                    info!(town = %act.town, motion = %act.proposal, "a vote is open");
                    if let Some(n) = name {
                        self.tell_everyone(
                            "system.vote_open",
                            vec![n, Arg::Ref(Box::new(TextRef::new(town.name)))],
                        );
                    }
                    self.send_towns(None);
                }
                sim::CouncilKind::Vote(yes) => {
                    let Some(vote) = self.council.votes.get_mut(&key) else {
                        self.tell_player(act.player, "system.vote_closed", Vec::new());
                        continue;
                    };
                    if vote.cast(&voter, yes) {
                        let vote = vote.clone();
                        self.save_vote(&key, &vote);
                        self.tell_player(act.player, "system.vote_cast", Vec::new());
                    } else {
                        self.tell_player(act.player, "system.vote_already", Vec::new());
                    }
                }
            }
        }
    }

    fn save_vote(&self, key: &(String, String), vote: &Vote) {
        let (repo, row) = (self.repo.clone(), vote.row(&key.0, &key.1));
        tokio::spawn(async move {
            if let Err(e) = repo.council_vote_save(row).await {
                warn!(error = %e, "a vote was not saved");
            }
        });
    }

    /// The town window of `town` for one player (`voter`: who they vote as).
    fn town_info(
        &self,
        town: &defs::TownDef,
        cat: &defs::ValidatedCatalog,
        voter: Option<&str>,
        home: Option<&(String, u64)>,
        now: u64,
    ) -> protocol::TownInfo {
        // Time shown to 5 s, so a ticking clock does not resend it every second.
        let round = |secs: u64| u32::try_from(secs.div_ceil(5).saturating_mul(5)).unwrap_or(u32::MAX);
        let mood = town.legitimacy.map(|l| {
            let have = self
                .towns
                .states
                .get(&town.id)
                .and_then(|t| t.legitimacy)
                .unwrap_or(l.start);
            u8::try_from(have / 200).unwrap_or(4).min(4)
        });
        let laws = self
            .laws_in(town, cat)
            .iter()
            .filter_map(|id| cat.laws().iter().find(|l| l.id == *id).map(|l| l.name))
            .collect();
        let events = cat
            .events()
            .iter()
            .filter(|e| self.towns.events.contains_key(&e.id))
            .map(|e| e.name)
            .collect();
        let unit = town.legitimacy.map_or(0, |l| l.donation_unit);
        let donate = if unit > 0 {
            vec![unit, unit.saturating_mul(10)]
        } else {
            vec![100, 1000]
        };
        let council = town.council.as_ref().map(|c| protocol::CouncilInfo {
            min_level: c.min_level,
            motions: c
                .proposals
                .iter()
                .filter_map(|p| {
                    let key = (town.id.clone(), p.id.clone());
                    let text = cat.keys().id(&defs::proposal_key(&town.id, &p.id))?;
                    let vote = self.council.votes.get(&key).map(|v| protocol::VoteInfo {
                        yes: v.yes,
                        no: v.no,
                        secs_left: round(v.ends_at.saturating_sub(now)),
                        voted: voter.is_some_and(|who| v.voters.contains(who)),
                    });
                    let wait_secs = self
                        .council
                        .waits
                        .get(&key)
                        .map_or(0, |until| round(until.saturating_sub(now)));
                    Some(protocol::MotionInfo {
                        text,
                        vote,
                        wait_secs,
                    })
                })
                .collect(),
        });
        protocol::TownInfo {
            name: town.name,
            mood,
            guards: town.guards.as_ref().map(|g| {
                let paid = self
                    .towns
                    .states
                    .get(&town.id)
                    .and_then(|t| t.guards_paid)
                    .unwrap_or(g.wanted);
                (paid.min(g.wanted), g.wanted)
            }),
            laws,
            events,
            donate,
            council,
            citizen: match home {
                None => protocol::Citizen::Nowhere,
                Some((t, _)) if *t == town.id => protocol::Citizen::Here,
                Some((t, _)) => cat
                    .towns()
                    .iter()
                    .find(|o| o.id == *t)
                    .map_or(protocol::Citizen::Nowhere, |o| {
                        protocol::Citizen::Elsewhere(o.name)
                    }),
            },
            join: town.citizenship.map(|c| protocol::JoinInfo {
                fee: c.fee,
                min_level: c.min_level,
                wait_secs: home.map_or(0, |(_, since)| {
                    round(
                        since
                            .saturating_add(u64::from(c.cooldown_secs))
                            .saturating_sub(now),
                    )
                }),
            }),
            foreign: if town.citizenship.is_some() {
                (
                    self.foreign_rate(town, cat, defs::TaxSort::ForeignShop),
                    self.foreign_rate(town, cat, defs::TaxSort::ForeignTrade),
                )
            } else {
                (0, 0)
            },
            pair: match home.and_then(|(t, _)| self.stance_of(town, cat, t)) {
                None => protocol::PairStance::Plain,
                Some(defs::Stance::Allied) => protocol::PairStance::Allied,
                Some(defs::Stance::Tariff(t)) => {
                    protocol::PairStance::Tariff(t.shop_permille, t.trade_permille)
                }
                Some(defs::Stance::Embargo) => protocol::PairStance::Embargo,
            },
        }
    }

    /// Once a second: every player in a town sees how it stands (the town
    /// window), and hears of it again only when it changed.
    pub(super) fn town_windows_second(&mut self, now: u64) {
        let content = crate::content::slot_get(&self.cfg.slot);
        let cat = &content.catalog;
        let mut sends: Vec<(ConnectionId, Option<protocol::TownInfo>)> = Vec::new();
        for (player, c) in &self.players {
            let Some(conn) = self.conns.get(c) else { continue };
            // Not before `Welcome`: between asking to enter and the zone's
            // answer the player has a zone but is not in the game yet.
            if !matches!(conn.phase, Phase::InZone(_)) {
                continue;
            }
            let Some(zone) = self.in_game.get(player).map(|w| w.zone) else {
                continue;
            };
            let home = self.in_game.get(player).and_then(|g| g.home_town.as_ref());
            let info = cat
                .town_of_zone(zone)
                .map(|(_, t)| self.town_info(t, cat, self.voter_of(*player).as_deref(), home, now));
            if info != conn.town_sent {
                sends.push((*c, info));
            }
        }
        for (c, info) in sends {
            self.net.send_msg(c, &ServerMsg::Town(info.clone().map(Box::new)));
            if let Some(conn) = self.conns.get_mut(&c) {
                conn.town_sent = info;
            }
        }
    }

    /// Once a second: the votes that ended are counted and carried out.
    pub(super) fn council_second(&mut self, now: u64) {
        let ended: Vec<(String, String)> = self
            .council
            .votes
            .iter()
            .filter(|(_, v)| now >= v.ends_at)
            .map(|(k, _)| k.clone())
            .collect();
        if ended.is_empty() {
            return;
        }
        let content = crate::content::slot_get(&self.cfg.slot);
        let cat = &content.catalog;
        for key in ended {
            let Some(vote) = self.council.votes.remove(&key) else {
                continue;
            };
            let town = cat.towns().iter().find(|t| t.id == key.0);
            let council = town.and_then(|t| t.council.as_ref());
            let motion = council.and_then(|c| c.proposals.iter().find(|p| p.id == key.1));
            let until = now.saturating_add(council.map_or(0, |c| u64::from(c.cooldown_secs)));
            self.council.waits.insert(key.clone(), until);
            let (repo, t, p) = (self.repo.clone(), key.0.clone(), key.1.clone());
            tokio::spawn(async move {
                if let Err(e) = repo.council_vote_end(t, p, until).await {
                    warn!(error = %e, "the end of a vote was not saved");
                }
            });
            let (Some(town), Some(council), Some(motion)) = (town, council, motion) else {
                continue;
            };
            let passed = vote.passes(council.quorum);
            info!(town = %key.0, motion = %key.1, yes = vote.yes, no = vote.no, passed, "a vote ended");
            if let Some(id) = cat.keys().id(&defs::proposal_key(&town.id, &motion.id)) {
                let result = if passed {
                    "system.vote_passed"
                } else {
                    "system.vote_failed"
                };
                self.tell_everyone(
                    result,
                    vec![
                        Arg::Ref(Box::new(TextRef::new(id))),
                        Arg::Int(i64::from(vote.yes)),
                        Arg::Int(i64::from(vote.no)),
                    ],
                );
            }
            if passed {
                match &motion.motion {
                    defs::Motion::LawOn(law) => self.live_law(&town.id, law, true),
                    defs::Motion::LawOff(law) => self.live_law(&town.id, law, false),
                }
            }
        }
        self.send_towns(None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open() -> Vote {
        Vote {
            ends_at: 100,
            yes: 0,
            no: 0,
            voters: BTreeSet::new(),
        }
    }

    #[test]
    fn one_vote_each_and_the_quorum_and_the_majority_decide() {
        let mut v = open();
        assert!(v.cast("a1", true));
        assert!(!v.cast("a1", false), "one vote per voter");
        assert!(!v.passes(2), "one vote is under the quorum of two");
        assert!(v.cast("a2", true));
        assert!(v.passes(2));
        assert!(v.cast("a3", false));
        assert!(v.cast("a4", false));
        assert!(!v.passes(2), "a tie does not carry");
        assert!(v.cast("a5", true));
        assert!(v.passes(2), "three against two does");
    }

    #[test]
    fn the_open_motions_of_a_town() {
        let mut c = CouncilLive::default();
        c.votes.insert(("hollow".into(), "holiday".into()), open());
        c.votes.insert(("other".into(), "x".into()), open());
        assert_eq!(c.open_in("hollow"), vec!["holiday".to_owned()]);
    }
}
