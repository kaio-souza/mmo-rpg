//! Zone execution: ticks run as tasks in a rayon pool, started by
//! one clock thread. A late tick never causes a burst: the next one is due
//! at `max(planned, now)` (time dilation). Each tick runs in `catch_unwind`;
//! a zone that panics saves its replay, drops its players and restarts.

use crate::content::{ContentSlot, slot_get};
use crate::translation;
use crate::zone_link::{FromZone, ToZone, ZoneEnd};
use base::{PlayerId, TICKS_PER_SECOND, TilePos, ZoneId};
use protocol::ErrorCode;
use sim::{Command, Content, LoadLevel, TickInput, TickOutput, Zone};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tracing::{error, info, warn};

pub const TICK: Duration = Duration::from_millis(1000 / TICKS_PER_SECOND);

/// Overload thresholds on the mean tick time of the last second.
const N1_ABOVE: Duration = Duration::from_millis(35);
const N2_ABOVE: Duration = Duration::from_millis(50);
const N3_AFTER: Duration = Duration::from_secs(5);
/// Batch save interval: 30 s.
const CHECKPOINT_TICKS: u64 = 30 * TICKS_PER_SECOND;
/// A simulation tick slower than this is logged with its slowest systems.
const SLOW_TICK: Duration = Duration::from_millis(50);
/// Phase 10: a neighbor gets ghosts at least this often, even with nothing
/// new, so it knows this zone is up (`sim::GHOST_TIMEOUT_TICKS` is 20).
const GHOST_HEARTBEAT_TICKS: u64 = 5;

pub struct ZoneTask {
    name: String,
    zone_id: ZoneId,
    seed: u64,
    /// Where a reload finds the new content.
    slot: ContentSlot,
    zone: Zone,
    link: ZoneEnd,
    out: TickOutput,
    commands: Vec<Command>,
    /// A block of item ids was asked for and has not arrived.
    ids_requested: bool,
    players: BTreeSet<PlayerId>,
    last_pos: BTreeMap<PlayerId, TilePos>,
    durations: VecDeque<Duration>,
    load: LoadLevel,
    n2_since: Option<Instant>,
    replay_dir: PathBuf,
    /// Development aid: panic on this tick to exercise recovery.
    panic_at_tick: Option<u64>,
    /// Time per system of the last tick, for the slow-tick log.
    stages: Vec<(&'static str, Duration)>,
    stats: Stats,
    /// Coins by source since the last checkpoint (phase 7): one row per
    /// source every 30 s instead of a row per tick.
    coins: BTreeMap<sim::CoinFlow, u64>,
    /// Town taxes by town and kind since the last checkpoint.
    taxes: BTreeMap<(String, sim::TaxKind), u64>,
    /// Phase 10: the band picture last sent to each neighbor (ghosts go as
    /// differences from it).
    ghosts_sent: BTreeMap<ZoneId, Vec<sim::EntityState>>,
    /// The gateway dropped the link (an instance closed): the clock lets
    /// this zone go.
    closed: bool,
}

#[derive(Default)]
struct Stats {
    ticks: u32,
    total: Duration,
    /// Part of `total` spent inside `Zone::tick` (the rest: commands, encoding, sending).
    sim: Duration,
    worst: Duration,
    /// Slowest `Zone::tick` alone, and slowest checkpoint (snapshot of every player).
    worst_sim: Duration,
    worst_checkpoint: Duration,
}

pub struct ZoneSlot {
    task: Mutex<ZoneTask>,
    due: Mutex<Instant>,
    running: AtomicBool,
    /// The task's link closed: removed from the clock.
    finished: AtomicBool,
}

/// The zones the clock ticks; instances join and leave while it runs.
#[derive(Clone)]
pub struct ZoneClock {
    slots: Arc<Mutex<Vec<Arc<ZoneSlot>>>>,
}

impl ZoneClock {
    /// Ticks `task` from now on.
    pub fn add(&self, task: ZoneTask) {
        let slot = Arc::new(ZoneSlot {
            task: Mutex::new(task),
            due: Mutex::new(Instant::now()),
            running: AtomicBool::new(false),
            finished: AtomicBool::new(false),
        });
        self.slots
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(slot);
    }
}

impl ZoneTask {
    pub fn new(
        slot: ContentSlot,
        zone_id: ZoneId,
        seed: u64,
        link: ZoneEnd,
        replay_dir: PathBuf,
        panic_at_tick: Option<u64>,
    ) -> Result<ZoneTask, sim::ZoneError> {
        let content = slot_get(&slot);
        let zone = Zone::new(content.clone(), zone_id, seed)?;
        let name = content
            .catalog
            .zone(zone_id)
            .map(|z| z.name.clone())
            .unwrap_or_default();
        Ok(ZoneTask {
            name,
            zone_id,
            seed,
            slot,
            zone,
            link,
            out: TickOutput::default(),
            commands: Vec::new(),
            ids_requested: false,
            players: BTreeSet::new(),
            last_pos: BTreeMap::new(),
            durations: VecDeque::new(),
            load: LoadLevel::N0,
            n2_since: None,
            replay_dir,
            panic_at_tick,
            stages: Vec::new(),
            stats: Stats::default(),
            coins: BTreeMap::new(),
            taxes: BTreeMap::new(),
            ghosts_sent: BTreeMap::new(),
            closed: false,
        })
    }

    /// Name in logs (an instance: its map's name and its number).
    pub fn named(mut self, name: String) -> ZoneTask {
        self.name = name;
        self
    }

    fn run_tick(&mut self) {
        let started = Instant::now();
        self.commands.clear();
        loop {
            let msg = match self.link.rx.try_recv() {
                Ok(m) => m,
                Err(tokio::sync::mpsc::error::TryRecvError::Empty) => break,
                Err(tokio::sync::mpsc::error::TryRecvError::Disconnected) => {
                    if !self.closed {
                        info!(zone = %self.name, "link closed: zone stopped");
                    }
                    self.closed = true;
                    return;
                }
            };
            let cmd = match msg {
                ToZone::Command(cmd) => cmd,
                ToZone::SaveReplay => {
                    self.save_replay();
                    continue;
                }
                ToZone::Checkpoint => {
                    // Answered even when empty: the gateway waits for it.
                    let _ = self.link.tx.send(FromZone::Checkpoint(self.zone.players()));
                    continue;
                }
                ToZone::Reload { content_hash } => {
                    self.reload(content_hash);
                    continue;
                }
            };
            if let Command::ItemIds { .. } = &cmd {
                self.ids_requested = false;
            }
            if let Command::Enter { player, .. } = &cmd
                && self.load == LoadLevel::N3
            {
                let _ = self.link.tx.send(FromZone::Refused {
                    player: *player,
                    code: ErrorCode::ZoneBusy,
                });
                continue;
            }
            self.commands.push(cmd);
        }
        let now_unix = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let input = TickInput {
            commands: &self.commands,
            now_unix,
            load: self.load,
        };
        let panic_at = self.panic_at_tick;
        let zone = &mut self.zone;
        let out = &mut self.out;
        let stages = &mut self.stages;
        stages.clear();
        let mut last = Instant::now();
        let result = catch_unwind(AssertUnwindSafe(|| {
            if panic_at == Some(zone.tick_count().0 + 1) {
                panic!("panic requested by --debug-panic-tick");
            }
            zone.tick_with(&input, out, &mut |name| {
                let now = Instant::now();
                stages.push((name, now - last));
                last = now;
            });
        }));
        let sim_took = started.elapsed();
        if sim_took > SLOW_TICK {
            self.stages.sort_by_key(|s| std::cmp::Reverse(s.1));
            let top: Vec<String> = self
                .stages
                .iter()
                .take(4)
                .map(|(n, d)| format!("{n} {}us", d.as_micros()))
                .collect();
            warn!(
                zone = %self.name,
                tick = self.zone.tick_count().0,
                sim_us = sim_took.as_micros() as u64,
                commands = self.commands.len(),
                stages = %top.join(", "),
                "slow tick"
            );
        }
        match result {
            Ok(()) => {
                self.publish();
                if self.zone.tick_count().0.is_multiple_of(CHECKPOINT_TICKS) {
                    let t = Instant::now();
                    self.checkpoint();
                    self.stats.worst_checkpoint = self.stats.worst_checkpoint.max(t.elapsed());
                }
            }
            Err(_) => self.recover(),
        }
        self.stats.sim += sim_took;
        self.stats.worst_sim = self.stats.worst_sim.max(sim_took);
        self.measure(started.elapsed());
    }

    fn publish(&mut self) {
        let tx = &self.link.tx;
        let tick = self.out.tick.0 as u32;
        let mut fresh = BTreeSet::new();
        for &(player, entity, pos) in &self.out.entered {
            self.players.insert(player);
            self.last_pos.insert(player, pos);
            fresh.insert(player);
            let _ = tx.send(FromZone::Entered {
                player,
                entity,
                pos,
                tick,
            });
        }
        // Custody (rule 4) before the leaves of the same tick:
        // the saver writes in arrival order.
        for e in std::mem::take(&mut self.out.escrows) {
            let _ = tx.send(FromZone::Escrow(Box::new(e)));
        }
        for (ticket, from, parcel) in std::mem::take(&mut self.out.escrow_lost) {
            let _ = tx.send(FromZone::EscrowLost { ticket, from, parcel });
        }
        for d in std::mem::take(&mut self.out.delivered) {
            let _ = tx.send(FromZone::Delivered(Box::new(d)));
        }
        if !self.out.feats.is_empty() {
            let cat = &self.zone.content().catalog;
            let feats = self
                .out
                .feats
                .iter()
                .filter_map(|(p, t)| cat.title(*t).map(|d| (*p, d.id.clone(), d.announce)))
                .collect();
            let _ = tx.send(FromZone::Feats(feats));
        }
        if !self.out.released.is_empty() {
            let _ = tx.send(FromZone::Released(std::mem::take(&mut self.out.released)));
        }
        if !self.out.signals.is_empty() {
            let _ = tx.send(FromZone::Signals(std::mem::take(&mut self.out.signals)));
        }
        if !self.out.council.is_empty() {
            let _ = tx.send(FromZone::Council(std::mem::take(&mut self.out.council)));
        }
        if !self.out.citizens.is_empty() {
            let _ = tx.send(FromZone::Citizens(std::mem::take(&mut self.out.citizens)));
        }
        if !self.out.world_quests.is_empty() {
            let _ = tx.send(FromZone::WorldQuests(std::mem::take(&mut self.out.world_quests)));
        }
        if !self.out.goals.is_empty() {
            let _ = tx.send(FromZone::Goals(std::mem::take(&mut self.out.goals)));
        }
        if !self.out.finder_joins.is_empty() {
            let _ = tx.send(FromZone::FinderJoins(std::mem::take(&mut self.out.finder_joins)));
        }
        if !self.out.clears.is_empty() {
            let _ = tx.send(FromZone::Clears(std::mem::take(&mut self.out.clears)));
        }
        if !self.out.parties.is_empty() {
            let groups = self
                .out
                .parties
                .iter()
                .map(|(p, g)| (*p, g.as_ref().map(|g| g.players.clone())))
                .collect();
            let _ = tx.send(FromZone::Parties(groups));
        }
        if !self.out.player_kills.is_empty() {
            let _ = tx.send(FromZone::PlayerKills(std::mem::take(&mut self.out.player_kills)));
        }
        if !self.out.claims.is_empty() {
            let _ = tx.send(FromZone::Claims(std::mem::take(&mut self.out.claims)));
        }
        // Who stays goes with the first leaver: one transaction.
        let mut staying = if self.out.left.is_empty() {
            Vec::new()
        } else {
            self.zone.players()
        };
        for (player, sheet, pos) in &self.out.left {
            self.players.remove(player);
            self.last_pos.remove(player);
            let _ = tx.send(FromZone::Left {
                player: *player,
                sheet: Box::new(sheet.clone()),
                pos: *pos,
                staying: std::mem::take(&mut staying),
            });
        }
        // Phase 10: players across the seam go to the gateway, which hands
        // them to the next zone; ghosts go to each neighbor as differences.
        for (player, to, arrival) in std::mem::take(&mut self.out.handoffs) {
            self.players.remove(&player);
            self.last_pos.remove(&player);
            let _ = tx.send(FromZone::HandOff { player, to, arrival });
        }
        let beat = self.out.tick.0.is_multiple_of(GHOST_HEARTBEAT_TICKS);
        for (to, list) in std::mem::take(&mut self.out.border) {
            let old = self.ghosts_sent.entry(to).or_default();
            let diff = sim::GhostDiff::between(old, &list);
            if !diff.is_empty() || beat {
                let _ = tx.send(FromZone::Ghosts { to, diff });
            }
            *old = list;
        }
        for (flow, amount) in &self.out.coins {
            let total = self.coins.entry(*flow).or_insert(0);
            *total = total.saturating_add(*amount);
        }
        for (town, kind, amount) in &self.out.taxes {
            let total = self.taxes.entry((town.clone(), *kind)).or_insert(0);
            *total = total.saturating_add(*amount);
        }
        let mut frames = translation::frames(&self.out, &fresh);
        // After the views: a dialogue may name an NPC the player just saw.
        frames.extend(translation::dialogue_frames(&self.out));
        frames.extend(translation::player_frames(&self.out));
        frames.extend(translation::lore_frames(&self.out, &self.zone.content().catalog));
        let players: Vec<PlayerId> = self.players.iter().copied().collect();
        let zone = &self.zone;
        frames.extend(translation::combat_frames(&self.out, &players, &|p, e| {
            zone.knows(p, e)
        }));
        if !self.ids_requested && (self.out.need_item_ids || self.zone.item_ids_left() < sim::LOW_ITEM_IDS) {
            self.ids_requested = true;
            let _ = tx.send(FromZone::NeedItemIds);
        }
        for player in &self.out.dead {
            let secs = self.zone.content().catalog.formulas().progression.death_lock_secs;
            let hours = u32::try_from(secs.div_ceil(3600)).unwrap_or(u32::MAX);
            let _ = tx.send(FromZone::Dead {
                player: *player,
                hours,
            });
        }
        if !frames.is_empty() {
            let _ = tx.send(FromZone::Frames(frames));
        }
        if !self.out.tiles.is_empty() {
            let _ = tx.send(FromZone::Tiles(self.out.tiles.clone()));
        }
        let mut moved = Vec::new();
        for (player, last) in &mut self.last_pos {
            if let Some(pos) = self.zone.position_of(*player)
                && pos != *last
            {
                *last = pos;
                moved.push((*player, pos));
            }
        }
        if !moved.is_empty() {
            let _ = tx.send(FromZone::Moved(moved));
        }
    }

    fn checkpoint(&mut self) {
        let players = self.zone.players();
        if !players.is_empty() {
            let _ = self.link.tx.send(FromZone::Checkpoint(players));
        }
        if !self.coins.is_empty() {
            let rows: Vec<(sim::CoinFlow, u64)> = std::mem::take(&mut self.coins).into_iter().collect();
            let _ = self.link.tx.send(FromZone::Coins(rows));
        }
        if !self.taxes.is_empty() {
            let rows = std::mem::take(&mut self.taxes)
                .into_iter()
                .map(|((town, kind), amount)| (town, kind, amount))
                .collect();
            let _ = self.link.tx.send(FromZone::Taxes(rows));
        }
    }

    fn recover(&mut self) {
        error!(zone = %self.name, tick = self.zone.tick_count().0, "zone panicked: dropping players and restarting");
        self.save_replay();
        let players: Vec<PlayerId> = std::mem::take(&mut self.players).into_iter().collect();
        self.last_pos.clear();
        // The neighbors get the whole band again from the new zone.
        self.ghosts_sent.clear();
        let _ = self.link.tx.send(FromZone::Failure { players });
        match Zone::new(self.zone.content().clone(), self.zone_id, self.seed) {
            Ok(z) => self.zone = z,
            Err(e) => error!(error = %e, "zone cannot restart"),
        }
    }

    /// Switches to the content in the slot. The `Reloaded`
    /// notice goes before any frame that uses the new ids.
    fn reload(&mut self, content_hash: u64) {
        let content: Arc<Content> = slot_get(&self.slot);
        if content.catalog.content_hash() != content_hash {
            return; // a newer reload is on its way
        }
        let (old, new) = (&self.zone.content().catalog, &content.catalog);
        // Painted tiles apply now; a map that grew or moved needs a restart.
        let same_size = match (old.zone(self.zone_id), new.zone(self.zone_id)) {
            (Some(a), Some(b)) => (a.origin, a.width, a.height) == (b.origin, b.width, b.height),
            _ => false,
        };
        if !same_size {
            warn!(zone = %self.name, "the zone map changed size or place: it applies after a restart");
        }
        let mut out = TickOutput::default();
        match self.zone.reload(content, &mut out) {
            Ok(()) => {
                info!(zone = %self.name, hash = %format!("{content_hash:016x}"), "content reloaded");
                let _ = self.link.tx.send(FromZone::Reloaded { content_hash });
                let frames = translation::dialogue_frames(&out);
                if !frames.is_empty() {
                    let _ = self.link.tx.send(FromZone::Frames(frames));
                }
            }
            Err(e) => warn!(zone = %self.name, "content not reloaded: {e}"),
        }
    }

    fn save_replay(&self) {
        let log = self.zone.replay_log();
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let path = self.replay_dir.join(format!("zone-{}-{stamp}.replay", self.name));
        let written = log.to_bytes().map_err(|e| e.to_string()).and_then(|b| {
            std::fs::create_dir_all(&self.replay_dir).map_err(|e| e.to_string())?;
            std::fs::write(&path, b).map_err(|e| e.to_string())
        });
        match written {
            Ok(()) => info!(path = %path.display(), ticks = log.len(), "replay saved"),
            Err(e) => error!(error = %e, "cannot save replay"),
        }
    }

    fn measure(&mut self, took: Duration) {
        self.durations.push_back(took);
        if self.durations.len() > TICKS_PER_SECOND as usize {
            self.durations.pop_front();
        }
        let mean = self.durations.iter().sum::<Duration>() / self.durations.len().max(1) as u32;
        let level = if mean > N2_ABOVE {
            let since = *self.n2_since.get_or_insert_with(Instant::now);
            if since.elapsed() > N3_AFTER {
                LoadLevel::N3
            } else {
                LoadLevel::N2
            }
        } else {
            self.n2_since = None;
            if mean > N1_ABOVE {
                LoadLevel::N1
            } else {
                LoadLevel::N0
            }
        };
        if level != self.load {
            warn!(zone = %self.name, ?level, mean_us = mean.as_micros() as u64, "zone load level changed");
            self.load = level;
            let _ = self.link.tx.send(FromZone::Load(level));
        }
        self.stats.ticks += 1;
        self.stats.total += took;
        self.stats.worst = self.stats.worst.max(took);
        if self.stats.ticks == 5 * TICKS_PER_SECOND as u32 {
            info!(
                zone = %self.name,
                players = self.zone.player_count(),
                mean_us = (self.stats.total / self.stats.ticks).as_micros() as u64,
                sim_us = (self.stats.sim / self.stats.ticks).as_micros() as u64,
                worst_us = self.stats.worst.as_micros() as u64,
                worst_sim_us = self.stats.worst_sim.as_micros() as u64,
                worst_checkpoint_us = self.stats.worst_checkpoint.as_micros() as u64,
                "tick stats (5 s)"
            );
            self.stats = Stats::default();
        }
    }
}

/// Starts the clock thread. Zone `i` of `n` is offset by `i * TICK / n`.
pub fn start(zones: Vec<ZoneTask>, pool: Arc<rayon::ThreadPool>) -> ZoneClock {
    let now = Instant::now();
    let n = zones.len().max(1) as u32;
    let slots: Vec<Arc<ZoneSlot>> = zones
        .into_iter()
        .enumerate()
        .map(|(i, task)| {
            Arc::new(ZoneSlot {
                task: Mutex::new(task),
                due: Mutex::new(now + TICK * i as u32 / n),
                running: AtomicBool::new(false),
                finished: AtomicBool::new(false),
            })
        })
        .collect();
    let clock_handle = ZoneClock {
        slots: Arc::new(Mutex::new(slots)),
    };
    let shared = clock_handle.slots.clone();
    std::thread::Builder::new()
        .name("zone-clock".into())
        .spawn(move || clock(&shared, pool))
        .unwrap_or_else(|e| panic!("cannot start the zone clock thread: {e}"));
    clock_handle
}

fn clock(shared: &Mutex<Vec<Arc<ZoneSlot>>>, pool: Arc<rayon::ThreadPool>) {
    loop {
        let now = Instant::now();
        let mut next_wake = now + TICK;
        let slots: Vec<Arc<ZoneSlot>> = {
            let mut list = shared.lock().unwrap_or_else(PoisonError::into_inner);
            list.retain(|s| !s.finished.load(Ordering::Acquire));
            list.clone()
        };
        for slot in &slots {
            let due = *slot.due.lock().unwrap_or_else(PoisonError::into_inner);
            if due <= now {
                if slot
                    .running
                    .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
                    .is_ok()
                {
                    let slot = slot.clone();
                    pool.spawn(move || {
                        let mut task = slot.task.lock().unwrap_or_else(PoisonError::into_inner);
                        task.run_tick();
                        if task.closed {
                            slot.finished.store(true, Ordering::Release);
                        }
                        drop(task);
                        let mut due = slot.due.lock().unwrap_or_else(PoisonError::into_inner);
                        *due = (*due + TICK).max(Instant::now());
                        slot.running.store(false, Ordering::Release);
                    });
                }
            } else {
                next_wake = next_wake.min(due);
            }
        }
        let sleep = next_wake.saturating_duration_since(Instant::now());
        std::thread::sleep(sleep.max(Duration::from_micros(500)));
    }
}
