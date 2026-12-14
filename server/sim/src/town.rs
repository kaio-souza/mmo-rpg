//! What a player does about their zone's town from the town window: give
//! coins, put a motion of the council to a vote, vote. The dialogue effects
//! of the same names do the same; here nothing but the window is needed
//! ([D120](../../../docs/decisions.md)). The zone checks what only it knows
//! (the level, the coins) and hands the act to the gateway, which holds the
//! votes and the treasury.

use crate::types::{CouncilAct, CouncilKind, Refusal, TickOutput};
use crate::zone::{PlayerComp, Zone};
use base::PlayerId;

impl Zone {
    /// A motion of the zone's town council: put to a vote or voted on.
    pub(crate) fn town_motion(
        &mut self,
        player: PlayerId,
        motion: u8,
        kind: CouncilKind,
    ) -> Result<(), Refusal> {
        let content = self.content.clone();
        let (_, town) = content
            .catalog
            .town_of_zone(self.zone_id())
            .ok_or(Refusal::RequirementsNotMet)?;
        let council = town.council.as_ref().ok_or(Refusal::RequirementsNotMet)?;
        let proposal = council
            .proposals
            .get(usize::from(motion))
            .ok_or(Refusal::RequirementsNotMet)?;
        let level = self
            .by_player
            .get(&player)
            .and_then(|h| self.world.get::<&PlayerComp>(*h).ok())
            .map_or(0, |p| p.growth.sheet.level);
        if level < council.min_level {
            return Err(Refusal::RequirementsNotMet);
        }
        self.council_acts.push(CouncilAct {
            player,
            town: town.id.clone(),
            proposal: proposal.id.clone(),
            kind,
        });
        Ok(())
    }

    /// Coins from a player to the treasury of the zone's town.
    pub(crate) fn town_donate(&mut self, player: PlayerId, coins: u32) -> Result<(), Refusal> {
        let content = self.content.clone();
        let (_, town) = content
            .catalog
            .town_of_zone(self.zone_id())
            .ok_or(Refusal::RequirementsNotMet)?;
        if coins == 0 {
            return Err(Refusal::RequirementsNotMet);
        }
        let h = *self.by_player.get(&player).ok_or(Refusal::RequirementsNotMet)?;
        let p = self
            .world
            .query_one_mut::<&mut PlayerComp>(h)
            .map_err(|_| Refusal::RequirementsNotMet)?;
        p.data
            .pay_tax(u64::from(coins))
            .map_err(|_| Refusal::NotEnoughCoins)?;
        p.dirty_bag = true;
        self.donations.push((town.id.clone(), u64::from(coins)));
        Ok(())
    }

    /// Hands a player's standing with every faction they have dealt with to
    /// the output (on entering, and when a dialogue changed it).
    pub(crate) fn push_standing(&mut self, player: PlayerId, out: &mut TickOutput) {
        let Some(&h) = self.by_player.get(&player) else {
            return;
        };
        if let Ok(p) = self.world.get::<&PlayerComp>(h) {
            out.standings.retain(|(q, _)| *q != player);
            out.standings.push((player, p.data.factions.clone()));
        }
    }
}
