//! The `commands` system: every [`Command`] of the tick, applied in the
//! order it arrived.
//!
//! Entering and leaving are commands too, so replaying the command list
//! rebuilds the zone ([ ]).

use super::*;

impl Zone {
    pub(super) fn apply(&mut self, cmd: &Command, out: &mut TickOutput) {
        match cmd {
            Command::Enter { player, sheet, pos } => {
                if self.by_player.contains_key(player) {
                    return;
                }
                let id = EntityId::new(self.next_id);
                self.next_id = self.next_id.saturating_add(1);
                // A saved tile taken by someone else: the nearest free one.
                let pos = pos
                    .map(|p| self.nearest_free(p))
                    .filter(|p| self.free(*p))
                    .unwrap_or_else(|| self.spawn_point(id));
                self.enter_player(*player, id, pos, sheet, out);
            }
            Command::Arrive { player, arrival } => {
                if self.by_player.contains_key(player) || self.by_id.contains_key(&arrival.entity) {
                    return;
                }
                let id = arrival.entity;
                let pos = Some(self.nearest_free(arrival.pos))
                    .filter(|p| self.free(*p))
                    .unwrap_or_else(|| self.spawn_point(id));
                let Some(h) = self.enter_player(*player, id, pos, &arrival.sheet, out) else {
                    return;
                };
                let (from, grid) = (pos, &self.grid);
                let steps = arrival.destination.and_then(|to| {
                    world::path_avoiding(&self.map, from, to, PATH_MAX_NODES, |t| {
                        crate::movement::occupied_near(grid, from, to, t)
                    })
                });
                // The tick in transit counts toward the wait: the walk keeps
                // its pace across the seam (no step on arrival).
                let ready = self.tick.0.saturating_add(arrival.step_wait.saturating_sub(1));
                // In a home copy keyed by someone else: a visitor.
                let guest = arrival.party.is_some_and(|o| o != *player)
                    && self.content.catalog.home_of_zone(self.zone_id()).is_some();
                if let Ok((f, body, walk, p)) =
                    self.world
                        .query_one_mut::<(&mut Fighter, &mut Body, &mut Walk, &mut PlayerComp)>(h)
                {
                    f.vigor = arrival.vigor.min(f.max_vigor);
                    f.mp = arrival.mp.min(f.max_mp);
                    body.facing = arrival.facing;
                    walk.steps = steps.map(VecDeque::from).unwrap_or_default();
                    walk.ready = ready;
                    // The client already holds this backpack. Quests and
                    // shops stay dirty: their markers name this zone's NPCs.
                    p.dirty_bag = false;
                    p.guest = guest;
                }
            }
            Command::Ghosts { from, diff } => self.apply_ghosts(*from, diff),
            Command::EscrowDeposit {
                player,
                from,
                items,
                coins,
                to,
                fee,
                tag,
            } => {
                if let Err(reason) =
                    self.escrow_deposit(*player, *from, items, *coins, to.as_ref(), *fee, *tag, out)
                {
                    out.refused.push((*player, reason));
                }
            }
            Command::EscrowDone { ticket, ok } => self.escrow_done(*ticket, *ok, out),
            Command::Deliver {
                player,
                escrow,
                parcel,
            } => self.deliver(*player, *escrow, parcel, out),
            Command::Evict { to } => crate::portal::evict(self, *to, out),
            Command::StoreItem { player, slot, qty } => {
                if let Err(reason) = self.store_item(*player, *slot, *qty) {
                    out.refused.push((*player, reason));
                }
            }
            Command::TakeStored { player, index, qty } => {
                if let Err(reason) = self.take_stored(*player, *index, *qty) {
                    out.refused.push((*player, reason));
                }
            }
            Command::CloseStorage { player } => self.close_storage(*player, out),
            Command::PickUp { player, target } => {
                if let Err(reason) = self.pick_up(*player, *target, out) {
                    out.refused.push((*player, reason));
                }
            }
            Command::Visit { player, owner, to } => {
                // A fallen player stays where they fell.
                match self.by_player.get(player).copied() {
                    Some(h) if !self.standing(h) => out.refused.push((*player, Refusal::Fallen)),
                    Some(_) => crate::portal::teleport_as(self, *player, *to, Some(*owner), out),
                    None => {}
                }
            }
            Command::GoalsDone { ids } => {
                self.goals_done = ids.iter().cloned().collect();
            }
            Command::Towns { rows, events } => {
                self.events_now = events.iter().cloned().collect();
                self.towns_now = rows.iter().map(|t| (t.town.clone(), t.clone())).collect();
                self.apply_guard_duty();
                // A guard says other things when the town trusts less.
                for h in self.by_player.values().copied().collect::<Vec<_>>() {
                    if let Ok(p) = self.world.query_one_mut::<&mut PlayerComp>(h) {
                        p.dirty_quests = true;
                    }
                }
            }
            Command::WorldQuests { ids } => {
                self.offered_names = ids.iter().cloned().collect();
                self.resolve_offered();
                // Players see the quests the world offers: markers change.
                for h in self.by_player.values().copied().collect::<Vec<_>>() {
                    if let Ok(p) = self.world.query_one_mut::<&mut PlayerComp>(h) {
                        p.dirty_quests = true;
                    }
                }
            }
            Command::TakenItems { keys } => {
                let cat = &self.content.catalog;
                self.taken_items = keys
                    .iter()
                    .filter_map(|k| cat.item_by_name(k.strip_prefix("item:")?).map(|(id, _)| id))
                    .collect();
            }
            Command::Taken { player, keys } => {
                let content = self.content.clone();
                match self.by_player.get(player) {
                    Some(&h) => {
                        if let Ok(p) = self.world.query_one_mut::<&mut PlayerComp>(h) {
                            p.growth.set_taken(keys, &content.catalog);
                            p.dirty_stats = true;
                        }
                    }
                    None => {
                        self.early_taken.insert(*player, keys.clone());
                    }
                }
            }
            Command::Revoke { player, key } => {
                let content = self.content.clone();
                let cat = &content.catalog;
                let Some(&h) = self.by_player.get(player) else {
                    return;
                };
                if let Some((item, def)) = key.strip_prefix("item:").and_then(|i| cat.item_by_name(i)) {
                    // Another piece was made first: this one goes.
                    if crate::fight::remove_piece(self, h, item) {
                        let arg = base::Arg::Ref(Box::new(base::TextRef::new(def.name)));
                        self.tell(out, *player, "system.unique_lost", smallvec::smallvec![arg]);
                    }
                    return;
                }
                let Ok(p) = self.world.query_one_mut::<&mut PlayerComp>(h) else {
                    return;
                };
                if !p.growth.revoke(key, cat) {
                    return;
                }
                p.dirty_stats = true;
                let name = if let Some((_, t)) = key.strip_prefix("title:").and_then(|t| cat.title_by_name(t))
                {
                    Some(t.name)
                } else {
                    key.strip_prefix("class:")
                        .and_then(|c| cat.class_by_name(c))
                        .map(|(_, c)| c.name)
                };
                fight::refresh_player(self, h);
                if let Some(name) = name {
                    let arg = base::Arg::Ref(Box::new(base::TextRef::new(name)));
                    self.tell(out, *player, "system.unique_lost", smallvec::smallvec![arg]);
                }
            }
            Command::Tame { player, target } => {
                if let Err(e) = self.tame(*player, *target, out) {
                    out.refused.push((*player, e));
                }
            }
            Command::Summon { player, index } => {
                if let Err(e) = self.summon(*player, *index, out) {
                    out.refused.push((*player, e));
                }
            }
            Command::Dismiss { player } => self.dismiss(*player),
            Command::Rest { player, on } => self.rest(*player, *on),
            Command::TownPropose { player, motion } => {
                if let Err(e) = self.town_motion(*player, *motion, crate::CouncilKind::Propose) {
                    out.refused.push((*player, e));
                }
            }
            Command::TownVote { player, motion, yes } => {
                if let Err(e) = self.town_motion(*player, *motion, crate::CouncilKind::Vote(*yes)) {
                    out.refused.push((*player, e));
                }
            }
            Command::TownDonate { player, coins } => {
                if let Err(e) = self.town_donate(*player, *coins) {
                    out.refused.push((*player, e));
                }
            }
            // Refusals are told by `finder_join` itself, with the reason.
            Command::FinderJoin { player, dungeon } => {
                if let Ok(members) = self.finder_join(*player, dungeon, out) {
                    out.finder_joins.push((members, dungeon.clone()));
                }
            }
            Command::FinderGo { player, to, leader } => {
                crate::portal::teleport_past_door(self, *player, *to, *leader, out);
            }
            Command::DungeonLeave { player } => {
                if let Err(e) = self.dungeon_leave(*player, out) {
                    out.refused.push((*player, e));
                }
            }
            Command::TownJoin { player } => match self.town_join(*player) {
                Ok(()) => self.push_citizen(*player, out),
                Err(e) => out.refused.push((*player, e)),
            },
            Command::NameCompanion { player, index, name } => {
                if let Err(e) = self.name_companion(*player, *index, name.clone()) {
                    out.refused.push((*player, e));
                }
            }
            Command::ReleaseCompanion { player, index } => {
                if let Err(e) = self.release_companion(*player, *index) {
                    out.refused.push((*player, e));
                }
            }
            Command::Leave { player } => {
                if let Some((sheet, pos, _)) = self.take_player(*player) {
                    out.left.push((*player, sheet, pos));
                }
            }
            Command::Move { player, destination } => {
                let Some(&handle) = self.by_player.get(player) else {
                    return;
                };
                if !self.standing(handle) {
                    return;
                }
                self.cancel_attack(handle);
                let Ok((body, walk)) = self.world.query_one_mut::<(&Body, &mut Walk)>(handle) else {
                    return;
                };
                if body.pos.distance(*destination) > MAX_MOVE_DISTANCE {
                    return;
                }

                let (from, to, grid) = (body.pos, *destination, &self.grid);
                walk.steps = world::path_avoiding(&self.map, from, to, PATH_MAX_NODES, |t| {
                    crate::movement::occupied_near(grid, from, to, t)
                })
                .map(VecDeque::from)
                .unwrap_or_default();
                walk.blocked = 0;
            }
            Command::Stop { player } => {
                let Some(&handle) = self.by_player.get(player) else {
                    return;
                };
                if let Ok(walk) = self.world.query_one_mut::<&mut Walk>(handle) {
                    walk.steps.clear();
                }
                self.cancel_attack(handle);
            }
            Command::Talk { player, target } => {
                let result = self.talk(*player, *target);
                out.dialogue
                    .push(result.unwrap_or_else(|reason| DialogueOut::Refused {
                        player: *player,
                        reason,
                    }));
            }
            Command::ChooseOption { player, option } => {
                let content = self.content.clone();
                let rank_of = |z: &Zone| {
                    z.by_player
                        .get(player)
                        .and_then(|h| z.world.get::<&PlayerComp>(*h).ok())
                        .map(|p| p.data.adventurer_rank(&content.catalog))
                };
                let rank_before = rank_of(self);
                let done_of = |z: &Self| -> Vec<base::QuestId> {
                    z.by_player
                        .get(player)
                        .and_then(|h| z.world.get::<&PlayerComp>(*h).ok())
                        .map(|p| {
                            p.data
                                .quests
                                .iter()
                                .filter(|q| q.completed)
                                .map(|q| q.quest)
                                .collect()
                        })
                        .unwrap_or_default()
                };
                let done_before = done_of(self);
                let result = self.choose(*player, *option);
                // A quest completed by this answer may give experience.
                let xp: u64 = done_of(self)
                    .iter()
                    .filter(|q| !done_before.contains(q))
                    .filter_map(|q| content.catalog.quest(*q))
                    .map(|d| d.xp())
                    .sum();
                if xp > 0
                    && let Some(&h) = self.by_player.get(player)
                {
                    fight::grant_xp(self, h, xp, out);
                }
                let rank_after = rank_of(self);
                if let (Some(before), Some(after)) = (rank_before, rank_after)
                    && after > before
                {
                    if let Some(&h) = self.by_player.get(player)
                        && let Ok(p) = self.world.query_one_mut::<&mut PlayerComp>(h)
                    {
                        p.dirty_stats = true;
                    }
                    let letter = base::Arg::Str(format!("{after:?}"));
                    self.tell(out, *player, "system.rank_up", smallvec::smallvec![letter]);
                }
                out.dialogue
                    .push(result.unwrap_or_else(|reason| DialogueOut::Refused {
                        player: *player,
                        reason,
                    }));
                // An answer may move karma: titles that read it are checked.
                if let Some(&h) = self.by_player.get(player) {
                    let content = self.content.clone();
                    if let Ok(p) = self.world.query_one_mut::<&mut PlayerComp>(h) {
                        let titles = p.growth.check_titles(&content.catalog);
                        if !titles.is_empty() {
                            p.dirty_stats = true;
                            fight::refresh_player(self, h);
                            fight::announce(self, *player, &titles, out);
                        }
                    }
                }
            }
            Command::OpenShop { player, target } => {
                if let Err(reason) = self.open_shop(*player, *target) {
                    out.refused.push((*player, reason));
                }
            }
            Command::CloseShop { player } => self.close_shop(*player, out),
            Command::ChangeLook { player, target, look } => {
                if let Err(reason) = self.change_look(*player, *target, *look) {
                    out.refused.push((*player, reason));
                }
            }
            Command::Buy { player, index, qty } => {
                if let Err(reason) = self.buy(*player, *index, *qty, out) {
                    out.refused.push((*player, reason));
                }
            }
            Command::Sell { player, slot, qty } => {
                if let Err(reason) = self.sell(*player, *slot, *qty, out) {
                    out.refused.push((*player, reason));
                }
            }
            Command::Repair { player, slot } => {
                if let Err(reason) = self.repair(*player, *slot, out) {
                    out.refused.push((*player, reason));
                }
            }
            Command::ShopAppraise { player, slot } => {
                if let Err(reason) = self.shop_appraise(*player, *slot, out) {
                    out.refused.push((*player, reason));
                }
            }
            Command::SelfRepair { player, slot } => {
                if let Err(reason) = self.self_repair(*player, *slot, out) {
                    out.refused.push((*player, reason));
                }
            }
            Command::Craft { player, recipe } => {
                if let Err(reason) = self.craft(*player, *recipe, out) {
                    out.refused.push((*player, reason));
                }
            }
            Command::Gather { player, target } => {
                if let Err(reason) = self.gather(*player, *target, out) {
                    out.refused.push((*player, reason));
                }
            }
            Command::UseTile { player, pos } => {
                if let Err(reason) = self.use_tile(*player, *pos, out) {
                    out.refused.push((*player, reason));
                }
            }
            Command::PartyInvite { player, target } => {
                if let Err(reason) = self.party_invite(*player, *target, out) {
                    out.refused.push((*player, reason));
                }
            }
            Command::AnswerInvite { player, accept } => {
                if let Err(reason) = self.answer_invite(*player, *accept, out) {
                    out.refused.push((*player, reason));
                }
            }
            Command::LeaveParty { player } => self.leave_party(*player, out),
            Command::PartyKick { player, target } => {
                if let Err(reason) = self.party_kick(*player, *target, out) {
                    out.refused.push((*player, reason));
                }
            }
            Command::PartyLead { player, target } => {
                if let Err(reason) = self.party_lead(*player, *target) {
                    out.refused.push((*player, reason));
                }
            }
            Command::PartyLoot { player, loot } => {
                if let Err(reason) = self.party_loot(*player, *loot) {
                    out.refused.push((*player, reason));
                }
            }
            Command::TradeRequest { player, target } => {
                if let Err(reason) = self.trade_request(*player, *target, out) {
                    out.refused.push((*player, reason));
                }
            }
            Command::TradeOffer { player, items, coins } => {
                if let Err(reason) = self.trade_offer(*player, items, *coins) {
                    out.refused.push((*player, reason));
                }
            }
            Command::TradeConfirm { player } => {
                if let Err(reason) = self.trade_confirm(*player, out) {
                    out.refused.push((*player, reason));
                }
            }
            Command::TradeCancel { player } => self.trade_cancel(*player, out),
            Command::Emote { player, emote } => {
                if let Err(reason) = self.emote(*player, *emote, out) {
                    out.refused.push((*player, reason));
                }
            }
            Command::CloseDialogue { player } => {
                let Some(&handle) = self.by_player.get(player) else {
                    return;
                };
                if let Ok(open) = self.world.remove_one::<DialogueComp>(handle) {
                    out.dialogue.push(DialogueOut::End {
                        player: *player,
                        npc: open.npc,
                    });
                }
            }
            Command::MoveItem { player, from, to } => {
                let Some(&handle) = self.by_player.get(player) else {
                    return;
                };
                if let Some(r) = self.move_held(handle, *from, *to) {
                    if let Err(e) = r {
                        out.refused.push((*player, e));
                    }
                    return;
                }
                let content = self.content.clone();
                let Ok(p) = self.world.query_one_mut::<&mut PlayerComp>(handle) else {
                    return;
                };
                match p
                    .data
                    .move_item(&content.catalog, usize::from(*from), usize::from(*to))
                {
                    Ok(()) => p.dirty_bag = true,
                    Err(_) => out.refused.push((*player, Refusal::InvalidSlot)),
                }
            }
            other => {
                if let Err((player, e)) = self.apply_fight(other, out) {
                    out.refused.push((player, e));
                }
            }
        }
    }

    /// Puts a player in the zone with this id on this tile (`Enter` and
    /// `Arrive`).
    fn enter_player(
        &mut self,
        player: PlayerId,
        id: EntityId,
        pos: TilePos,
        sheet: &CharacterSheet,
        out: &mut TickOutput,
    ) -> Option<hecs::Entity> {
        let cat = &self.content.catalog;
        let mut data = PlayerData::import(sheet, cat);
        let mut gear = Gear::import(&sheet.items, cat);
        place_bag(&mut data, &mut gear, cat);
        let mut growth = Growth::import(&sheet.progress, cat);
        if let Some(keys) = self.early_taken.remove(&player) {
            growth.set_taken(&keys, cat);
        }
        // A title added to the content since the last visit is granted on
        // entering, from the saved counters. Before the fighter,
        // so its bonuses count in the maximums.
        let titles = growth.check_titles(cat);
        let fighter = fight::player_fighter(self, &growth, &gear, sheet.hp);
        let h = self.insert_entity(
            id,
            pos,
            (
                Body {
                    id,
                    pos,
                    facing: base::Direction::S,
                    moved_tick: 0,
                    status_tick: 0,
                },
                Walk::default(),
                PlayerComp {
                    player,
                    sheet: sheet.clone(),
                    data,
                    known: Vec::new(),
                    dirty_bag: true,
                    dirty_quests: true,
                    growth,
                    dirty_stats: true,
                    locked_until: sheet.locked_until,
                    item_ready: Vec::new(),
                    dirty_shops: true,
                    emote_ready: 0,
                    guest: false,
                },
                fighter,
                gear,
            ),
        );
        out.entered.push((player, id, pos));
        self.push_journal(player, out);
        self.push_standing(player, out);
        self.push_citizen(player, out);
        self.push_run(player, out);
        fight::announce(self, player, &titles, out);
        self.companion_enters(player);
        Some(h)
    }

    /// Takes a player out of the zone with its sheet written back: on
    /// `Leave` and on a handoff. The groups and trades of the zone drop it.
    pub(crate) fn take_player(&mut self, player: PlayerId) -> Option<(CharacterSheet, TilePos, EntityId)> {
        self.companion_leaves(player);
        let handle = *self.by_player.get(&player)?;
        let hp = self.world.get::<&Fighter>(handle).map_or(0, |f| f.hp);
        // The backpack leaves by value: an item has no `Clone`.
        let gear = self.world.remove_one::<Gear>(handle).unwrap_or_default();
        let leaving = (|| {
            let p = self.world.get::<&PlayerComp>(handle).ok()?;
            let b = self.world.get::<&Body>(handle).ok()?;
            let mut sheet = self.export(&p, &gear);
            sheet.hp = hp;
            Some((sheet, b.pos, b.id))
        })();
        self.drop_social(player);
        match leaving {
            Some((sheet, pos, id)) => {
                self.remove_entity(id);
                Some((sheet, pos, id))
            }
            // No body or no sheet to save: it still leaves both indexes,
            // so neither keeps a dead handle.
            None => {
                match self.id_of(handle) {
                    Some(id) => {
                        self.remove_entity(id);
                    }
                    None => {
                        self.by_player.remove(&player);
                        let _ = self.world.despawn(handle);
                    }
                }
                None
            }
        }
    }

    /// A move or stop: the weapon stops following the target (it would
    /// walk the player back to it), and retaliation waits 2 s
    /// (`combate-automatico.md`).
    fn cancel_attack(&mut self, h: hecs::Entity) {
        let now = self.tick.0;
        if let Ok(f) = self.world.query_one_mut::<&mut Fighter>(h) {
            f.target = None;
            f.retaliating = false;
            f.last_order = now;
            if f.resting {
                f.resting = false;
                // The rest button turns back into "Rest".
                if let Ok(p) = self.world.query_one_mut::<&mut PlayerComp>(h) {
                    p.dirty_stats = true;
                }
            }
        }
    }

    /// Sits down to rest or stands up. Fallen or moving, nothing happens.
    pub(crate) fn rest(&mut self, player: PlayerId, on: bool) {
        let Some(&h) = self.by_player.get(&player) else {
            return;
        };
        if on && !self.standing(h) {
            return;
        }
        if on && let Ok(mut w) = self.world.get::<&mut Walk>(h) {
            w.steps.clear();
        }
        if let Ok((f, p)) = self.world.query_one_mut::<(&mut Fighter, &mut PlayerComp)>(h)
            && f.resting != on
        {
            f.resting = on;
            if on {
                f.target = None;
            }
            p.dirty_stats = true;
        }
    }
}
