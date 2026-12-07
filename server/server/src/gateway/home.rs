//! Visits to player homes ([homes](../../../../docs/player-homes.md)).
//!
//! A home is an instance copy keyed by its owner. Others come in only
//! from the social windows (`SocialMsg::VisitHome`), and only:
//!
//! - while the owner stands in that copy (D70: no visits while away);
//! - when the owner's rule (`HomeVisits`) lets them in;
//! - while the copy holds fewer than the home's `max_visitors`.
//!
//! The zone gets `Command::Visit` and sends the visitor in keyed by the
//! owner; there the visitor is a guest who tends nothing. When the owner
//! leaves the copy (a portal, logging out), everyone else goes to the exit.

use super::Gateway;
use base::{Arg, CharacterId, CharacterName, PlayerId, ZoneId};
use sim::Command;
use tracing::info;

impl Gateway {
    /// The game has homes (the social window shows the visit rule).
    pub(super) fn has_homes(&self) -> bool {
        !crate::content::slot_get(&self.cfg.slot)
            .catalog
            .homes()
            .is_empty()
    }

    /// The owner of a home copy, with its home's visitor limit.
    fn home_copy(&self, zone: ZoneId) -> Option<(PlayerId, u8)> {
        let live = self.instances.live.get(&zone)?;
        let content = crate::content::slot_get(&self.cfg.slot);
        let home = content.catalog.home_of_zone(live.template)?;
        Some((live.party, home.max_visitors))
    }

    /// Players in a copy or on their way into it.
    fn inside(&self, zone: ZoneId) -> usize {
        let waiting = self.instances.waiting.get(&zone).map_or(0, Vec::len);
        self.in_game.values().filter(|w| w.zone == zone).count() + waiting
    }

    /// `SocialMsg::VisitHome`: to `name`'s home, if they are in it and
    /// let the player in.
    pub(super) fn visit_home(&mut self, player: PlayerId, me: CharacterId, name: &CharacterName) {
        let named = Arg::Str(name.to_string());
        let owner = self
            .in_game
            .iter()
            .find(|(_, w)| w.name.eq_ignore_ascii_case(name))
            .map(|(p, w)| (*p, w.character, w.zone, w.name.clone()));
        let Some((owner, owner_char, zone, owner_name)) = owner.filter(|(p, ..)| *p != player) else {
            return self.tell_player(player, "social.visit_away", vec![named]);
        };
        let named = Arg::Str(owner_name.to_string());
        let Some((_, max)) = self.home_copy(zone).filter(|(key, _)| *key == owner) else {
            return self.tell_player(player, "social.visit_away", vec![named]);
        };
        if self.in_game.get(&player).is_some_and(|w| w.zone == zone) {
            return;
        }
        if !self.may_visit((owner, owner_char), (player, me)) {
            return self.tell_player(player, "social.visit_closed", vec![named]);
        }
        // The owner is one of those inside.
        if self.inside(zone).saturating_sub(1) >= usize::from(max) {
            return self.tell_player(player, "social.visit_full", vec![named]);
        }
        let Some(template) = self.instances.live.get(&zone).map(|l| l.template) else {
            return;
        };
        let content = crate::content::slot_get(&self.cfg.slot);
        let Some(to) = content.catalog.zone(template).map(|z| z.spawn) else {
            return;
        };
        if let Some(visitor) = self.in_game.get(&player).map(|w| w.name.to_string()) {
            self.tell_player(owner, "social.visitor", vec![Arg::Str(visitor)]);
        }
        self.to_player(player, Command::Visit { player, owner, to });
    }

    /// A hand-off into a home zone keyed by someone else is a visit: it
    /// goes in only while the owner's copy is open (else `false`).
    pub(super) fn visit_allowed(&self, template: ZoneId, party: PlayerId, player: PlayerId) -> bool {
        if party == player {
            return true;
        }
        let content = crate::content::slot_get(&self.cfg.slot);
        if content.catalog.home_of_zone(template).is_none() {
            return true;
        }
        self.instances.by_party.contains_key(&(template, party))
    }

    /// Once a second: a home copy whose owner left sends the others out.
    pub(super) fn homes_second(&mut self) {
        let mut evict = Vec::new();
        for zone in self.instances.live.keys() {
            let Some((owner, _)) = self.home_copy(*zone) else {
                continue;
            };
            let owner_in = self.in_game.get(&owner).is_some_and(|w| w.zone == *zone);
            let others = self.in_game.iter().any(|(p, w)| *p != owner && w.zone == *zone);
            if !owner_in && others {
                evict.push(*zone);
            }
        }
        for zone in evict {
            let Some(exit) = self
                .instances
                .live
                .get(&zone)
                .and_then(|l| self.cfg.content.instances.get(&l.template))
                .map(|(rule, _)| rule.exit)
            else {
                continue;
            };
            info!(zone = %self.zone_name(zone), "home owner left: visitors to the exit");
            self.to_zone(
                zone,
                crate::zone_link::ToZone::Command(Command::Evict { to: exit }),
            );
        }
    }
}
