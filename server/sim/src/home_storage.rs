//! The home's storage ([homes](../../../docs/content/homes.md#storage)).
//!
//! Furniture with `storage` adds slots once placed; the slots are shared by
//! every such piece of the home and kept in the owner's sheet, one stack
//! per slot. A gather on such a piece opens the storage (walking away
//! closes it, like a shop); a click on the backpack puts a stack in, a
//! click on a stored line takes it back. Items with identity stay out.

use crate::Zone;
use crate::home::FurnitureComp;
use crate::player::{PlayerData, Slot};
use crate::types::{Refusal, SavedStack, StorageView, TickOutput};
use crate::zone::{Body, PlayerComp, TALK_RADIUS};
use base::{EntityId, ItemId, PlayerId};
use defs::ValidatedCatalog;
use serde::{Deserialize, Serialize};

/// The storage a player has open: the piece it was opened from.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct StorageOpen {
    pub furniture: EntityId,
    /// The view has to be sent again at the end of the tick.
    pub dirty: bool,
}

/// Slots one piece of furniture adds.
pub(crate) fn slots_of(cat: &ValidatedCatalog, item: ItemId) -> u16 {
    cat.item(item)
        .and_then(|d| d.furniture.as_ref())
        .map_or(0, |f| f.storage)
}

/// Slots of the home: every placed piece's, as saved.
pub(crate) fn slots(cat: &ValidatedCatalog, data: &PlayerData) -> u16 {
    data.home_furniture
        .iter()
        .filter_map(|f| cat.item_by_name(&f.item))
        .fold(0u16, |n, (item, _)| n.saturating_add(slots_of(cat, item)))
}

impl Zone {
    /// A gather on furniture with storage: its owner opens the storage.
    pub(crate) fn open_storage(&mut self, player: PlayerId, target: EntityId) -> Result<(), Refusal> {
        let h = *self.by_player.get(&player).ok_or(Refusal::NothingToGather)?;
        let th = *self.by_id.get(&target).ok_or(Refusal::NothingToGather)?;
        let pos = self.pos_of_handle(h).ok_or(Refusal::NothingToGather)?;
        let at = self.pos_of_handle(th).ok_or(Refusal::NothingToGather)?;
        if pos.distance(at) > TALK_RADIUS {
            return Err(Refusal::TooFar);
        }
        let owner = self
            .world
            .get::<&FurnitureComp>(th)
            .map(|f| f.owner)
            .map_err(|_| Refusal::NothingToGather)?;
        if owner != player {
            return Err(Refusal::NothingToGather);
        }
        let _ = self.world.insert_one(
            h,
            StorageOpen {
                furniture: target,
                dirty: true,
            },
        );
        Ok(())
    }

    pub(crate) fn close_storage(&mut self, player: PlayerId, out: &mut TickOutput) {
        let Some(&h) = self.by_player.get(&player) else {
            return;
        };
        if self.world.remove_one::<StorageOpen>(h).is_ok() {
            out.storages.push((player, None));
        }
    }

    /// Puts `qty` of a backpack stack into the open storage: on stacks of
    /// the same item first, then on free slots.
    pub(crate) fn store_item(&mut self, player: PlayerId, slot: u16, qty: u32) -> Result<(), Refusal> {
        let content = self.content.clone();
        let cat = &content.catalog;
        let h = self.storage_of(player)?;
        let p = self
            .world
            .query_one_mut::<&mut PlayerComp>(h)
            .map_err(|_| Refusal::NothingToUse)?;
        let room = slots(cat, &p.data);
        let (item, have) = match p.data.slots.get(usize::from(slot)) {
            Some(Slot::Stack { item, qty }) => (*item, *qty),
            _ => return Err(Refusal::InvalidSlot),
        };
        let def = cat.item(item).ok_or(Refusal::InvalidSlot)?;
        let max = u32::from(def.max_stack);
        let mut left = qty.min(have);
        if left == 0 {
            return Err(Refusal::InvalidSlot);
        }
        let mut stored = p.data.home_storage.clone();
        for s in stored.iter_mut().filter(|s| s.item == def.id) {
            let add = left.min(max.saturating_sub(s.qty));
            s.qty = s.qty.saturating_add(add);
            left = left.saturating_sub(add);
        }
        while left > 0 && stored.len() < usize::from(room) {
            let add = left.min(max);
            stored.push(SavedStack {
                item: def.id.clone(),
                qty: add,
            });
            left = left.saturating_sub(add);
        }
        let moved = qty.min(have).saturating_sub(left);
        if moved == 0 {
            return Err(Refusal::InventoryFull);
        }
        p.data.home_storage = stored;
        if let Some(at) = p.data.slots.get_mut(usize::from(slot)) {
            *at = match have.saturating_sub(moved) {
                0 => Slot::Empty,
                n => Slot::Stack { item, qty: n },
            };
        }
        p.dirty_bag = true;
        self.storage_changed(h);
        Ok(())
    }

    /// Takes `qty` of the storage slot `index` back to the backpack.
    pub(crate) fn take_stored(&mut self, player: PlayerId, index: u16, qty: u32) -> Result<(), Refusal> {
        let content = self.content.clone();
        let cat = &content.catalog;
        let h = self.storage_of(player)?;
        let p = self
            .world
            .query_one_mut::<&mut PlayerComp>(h)
            .map_err(|_| Refusal::NothingToUse)?;
        let i = usize::from(index);
        let s = p.data.home_storage.get(i).ok_or(Refusal::InvalidSlot)?;
        // An item the running content lacks stays where it is.
        let (item, _) = cat.item_by_name(&s.item).ok_or(Refusal::InvalidSlot)?;
        let n = qty.min(s.qty);
        if n == 0 {
            return Err(Refusal::InvalidSlot);
        }
        p.data.give(cat, item, n).map_err(|_| Refusal::InventoryFull)?;
        p.dirty_bag = true;
        if let Some(s) = p.data.home_storage.get_mut(i) {
            s.qty = s.qty.saturating_sub(n);
            if s.qty == 0 {
                p.data.home_storage.remove(i);
            }
        }
        self.storage_changed(h);
        Ok(())
    }

    /// The player's handle when a storage is open.
    fn storage_of(&self, player: PlayerId) -> Result<hecs::Entity, Refusal> {
        let h = *self.by_player.get(&player).ok_or(Refusal::NothingToUse)?;
        if self.world.get::<&StorageOpen>(h).is_err() {
            return Err(Refusal::NothingToUse);
        }
        Ok(h)
    }

    fn storage_changed(&mut self, h: hecs::Entity) {
        if let Ok(o) = self.world.query_one_mut::<&mut StorageOpen>(h) {
            o.dirty = true;
        }
    }
}

/// Walking away from the piece (or the piece gone) closes the storage.
pub(crate) fn close_far(z: &mut Zone, out: &mut TickOutput) {
    let mut far = Vec::new();
    for (&player, &h) in &z.by_player {
        let Ok(open) = z.world.get::<&StorageOpen>(h) else {
            continue;
        };
        let near = match (z.world.get::<&Body>(h), z.by_id.get(&open.furniture)) {
            (Ok(me), Some(&f)) => z
                .world
                .get::<&Body>(f)
                .is_ok_and(|b| me.pos.distance(b.pos) <= TALK_RADIUS),
            _ => false,
        };
        if !near {
            far.push((player, h));
        }
    }
    for (player, h) in far {
        let _ = z.world.remove_one::<StorageOpen>(h);
        out.storages.push((player, None));
    }
}

/// `Storage` for every player whose open storage changed this tick.
pub(crate) fn flush(z: &mut Zone, out: &mut TickOutput) {
    let cat = &z.content.catalog;
    for (&player, &h) in &z.by_player {
        let Ok(mut open) = z.world.get::<&mut StorageOpen>(h) else {
            continue;
        };
        if !open.dirty {
            continue;
        }
        open.dirty = false;
        let Ok(p) = z.world.get::<&PlayerComp>(h) else {
            continue;
        };
        let items = p
            .data
            .home_storage
            .iter()
            .map(|s| cat.item_by_name(&s.item).map(|(i, _)| (i, s.qty)))
            .collect();
        out.storages.push((
            player,
            Some(StorageView {
                furniture: open.furniture,
                slots: slots(cat, &p.data),
                items,
            }),
        ));
    }
}
