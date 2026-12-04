//! Lore read in game ([lore](../../../docs/content/lore.md)).
//!
//! A dialogue effect (`ReadLore`) or a book (an item with `lore`) opens a
//! piece for its player; the first reading adds it to the character's
//! journal, which the client keeps to read again. Opened pieces wait in
//! the zone until the end of the tick, then reach the output.

use crate::Zone;
use crate::player::PlayerData;
use crate::types::TickOutput;
use base::PlayerId;

/// Most pieces a journal keeps; a game with more stops adding.
pub const MAX_JOURNAL: usize = 1024;

/// Adds `id` to the journal; true when it was not there yet.
pub(crate) fn note_read(data: &mut PlayerData, id: &str) -> bool {
    if data.lore_read.len() >= MAX_JOURNAL || data.lore_read.iter().any(|r| r == id) {
        return false;
    }
    data.lore_read.push(id.to_owned());
    true
}

impl Zone {
    /// Hands the pieces opened this tick to the output, with the journal
    /// of each player whose journal grew.
    pub(crate) fn flush_lore(&mut self, out: &mut TickOutput) {
        for (player, id, new) in std::mem::take(&mut self.lore_opened) {
            if new {
                self.push_journal(player, out);
            }
            out.lore.push((player, id));
        }
    }

    /// Sends the whole journal of `player` (on entering, or when it grew).
    pub(crate) fn push_journal(&mut self, player: PlayerId, out: &mut TickOutput) {
        let Some(&h) = self.by_player.get(&player) else {
            return;
        };
        if let Ok(p) = self.world.get::<&crate::zone::PlayerComp>(h) {
            out.journals.retain(|(q, _)| *q != player);
            out.journals.push((player, p.data.lore_read.clone()));
        }
    }
}
