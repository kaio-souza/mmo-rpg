//! What players do together beyond the zone: friends, chat channels,
//! letters, the market, guilds, bounties, mentors and spouses
//! (`social/rules.ron`). The players' state lives in the database; the
//! gateway keeps only what it needs to route chat and tell people.
//!
//! Anything that moves coins or items is a custody deposit with a tag
//! (`Command::EscrowDeposit`): the zone takes them out of the sheet, the
//! saver writes the sheet and the post in one transaction
//! (`Repository::commit_post`), and a refusal gives everything back.
//! Letters' parcels go to the backpack with `Command::Deliver` when the
//! player takes them; no room puts them back in a letter.

use super::{Done, Gateway, Phase};
use crate::login;
use base::{Arg, CharacterId, CharacterName, PlayerId};
use persistence::{
    GuildRow, ListingRow, MailRow, Post, Posted, RANK_MEMBER, RANK_OFFICER, RepoError, SocialRefusal, Someone,
};
use protocol::{
    AskKind, ChatChannel, ErrorCode, GuildInfo, HomeVisits, ListingInfo, MailInfo, MailKind, MarketView,
    Person, ServerMsg, SocialMsg, SocialRulesInfo, SocialView,
};
use server_net::ConnectionId;
use sim::Command;
use std::collections::BTreeMap;
use std::time::{Duration, Instant};
use tracing::warn;

/// An unanswered guild, mentor or marriage question lasts this long.
const ASK_SECS: u64 = 60;
/// Market listings per page.
const PER_PAGE: u32 = 12;
/// Bounties shown in the social window.
const BOUNTIES_SHOWN: u32 = 10;
/// Ids of mail deliveries (`Command::Deliver`), far from custody row ids.
const MAIL_DELIVERY_BASE: u64 = 1 << 62;

/// What the gateway keeps for the social parts.
#[derive(Default)]
pub(crate) struct Social {
    /// Each player's group, as players (group chat).
    parties: BTreeMap<PlayerId, Vec<PlayerId>>,
    /// Level of each player in the game, from entering and the saves.
    pub(super) levels: BTreeMap<PlayerId, u8>,
    /// Guild and rank of each character in the game.
    guilds: BTreeMap<CharacterId, (u64, u8)>,
    /// Guild names by id, for the questions.
    guild_names: BTreeMap<u64, String>,
    /// Who lists each character in the game as a friend.
    fans: BTreeMap<CharacterId, Vec<CharacterId>>,
    /// Who may visit each character in the game's home.
    home_visits: BTreeMap<CharacterId, HomeVisits>,
    /// The open question of each player.
    asks: BTreeMap<PlayerId, Ask>,
    /// Deposits on their way, by tag.
    posts: BTreeMap<u64, Waiting>,
    next_tag: u64,
    /// When each player last spoke in each server-wide channel.
    spoke: BTreeMap<(PlayerId, u8), Instant>,
    /// Letters' parcels handed to a zone, by delivery id.
    delivering: BTreeMap<u64, CharacterId>,
    next_delivery: u64,
    /// Unix second of the next market expiry pass.
    next_expiry: u64,
}

struct Ask {
    kind: AskKind,
    from: PlayerId,
    from_character: CharacterId,
    guild: u64,
    until: Instant,
}

/// A deposit waiting for the database, and what it is for.
pub(crate) struct Waiting {
    pub player: PlayerId,
    pub what: Posting,
}

/// What a tagged deposit does, before the parcel is known.
#[derive(Clone, Debug)]
pub(crate) enum Posting {
    Letter {
        to: CharacterName,
        subject: String,
        body: String,
    },
    List {
        price: u64,
    },
    Buy {
        listing: u64,
    },
    Found {
        name: String,
        tag: String,
    },
    Bounty {
        target: CharacterName,
        coins: u64,
    },
    Marry {
        spouse: CharacterId,
        name: CharacterName,
    },
}

/// Results of the social tasks, back on the gateway task.
pub enum SocialDone {
    /// A System line (or an error) for the player; then the views of
    /// `refresh` are sent again.
    Reply {
        player: PlayerId,
        result: Result<Option<(&'static str, Vec<Arg>)>, ErrorCode>,
        refresh: Vec<CharacterId>,
    },
    View {
        player: PlayerId,
        rows: Box<ViewRows>,
    },
    Mail {
        player: PlayerId,
        rows: Vec<MailRow>,
    },
    Market {
        player: PlayerId,
        me: CharacterId,
        rows: Vec<ListingRow>,
        total: u32,
        page: u32,
    },
    /// Read on entering: fans, guild, home visits.
    Entered {
        character: CharacterId,
        name: CharacterName,
        fans: Vec<CharacterId>,
        home_visits: u8,
        guild: Option<GuildRow>,
    },
    /// A guild changed: these characters' cache entries are refreshed.
    Guild {
        guild: u64,
        row: Option<GuildRow>,
        gone: Vec<CharacterId>,
    },
    MailTaken {
        player: PlayerId,
        character: CharacterId,
        parcel: Option<persistence::EscrowParcel>,
    },
    /// The saver wrote (or refused) a tagged deposit.
    Posted {
        player: PlayerId,
        what: Posting,
        result: Result<Posted, ErrorCode>,
    },
    NewMail(Vec<CharacterId>),
    /// `fan` added `of` as a friend.
    Fan {
        of: CharacterId,
        fan: CharacterId,
    },
    Bounty {
        winner: CharacterName,
        fallen: CharacterName,
        winner_id: CharacterId,
        coins: u64,
    },
    Mentor {
        mentor: CharacterId,
        apprentice: CharacterName,
        coins: u64,
        done: bool,
    },
}

/// What the social window shows, as read from the database.
pub struct ViewRows {
    friends: Vec<Someone>,
    guild: Option<GuildRow>,
    mentor: Option<Someone>,
    apprentices: Vec<Someone>,
    spouse: Option<Someone>,
    unread: u32,
    bounties: Vec<(CharacterName, u64)>,
}

/// A database refusal as the error the player reads.
pub(crate) fn code_of(e: &RepoError) -> ErrorCode {
    match e {
        RepoError::NotFound => ErrorCode::NoSuchCharacter,
        RepoError::Refused(SocialRefusal::Full) => ErrorCode::ListFull,
        RepoError::Refused(SocialRefusal::Already) => ErrorCode::AlreadyDone,
        RepoError::Refused(SocialRefusal::Changed) => ErrorCode::Gone,
        RepoError::Refused(SocialRefusal::NotAllowed) => ErrorCode::NotAllowed,
        RepoError::Refused(SocialRefusal::Taken) => ErrorCode::NameTaken,
        RepoError::Refused(SocialRefusal::NotEmpty) => ErrorCode::NotEmpty,
        _ => ErrorCode::Internal,
    }
}

fn rarity_of(n: u8) -> base::Rarity {
    use base::Rarity as R;
    match n {
        0 => R::Common,
        1 => R::Rare,
        2 => R::Epic,
        3 => R::Unique,
        4 => R::Legendary,
        _ => R::Mythic,
    }
}

fn channel_slot(ch: &ChatChannel) -> u8 {
    match ch {
        ChatChannel::Global => 0,
        _ => 1,
    }
}

impl Gateway {
    pub(super) fn rules(&self) -> defs::SocialRules {
        crate::content::slot_get(&self.cfg.slot)
            .catalog
            .formulas()
            .social
            .clone()
    }

    pub(super) fn player_of_conn(&self, c: ConnectionId) -> Option<PlayerId> {
        match self.conns.get(&c)?.phase {
            Phase::InZone(p) => Some(p),
            _ => None,
        }
    }

    fn conn_of_character(&self, character: CharacterId) -> Option<(PlayerId, ConnectionId)> {
        let (p, _) = self.in_game.iter().find(|(_, w)| w.character == character)?;
        let c = *self.players.get(p)?;
        Some((*p, c))
    }

    fn character_of(&self, player: PlayerId) -> Option<(CharacterId, CharacterName)> {
        self.in_game.get(&player).map(|w| (w.character, w.name.clone()))
    }

    fn tell_character(&self, character: CharacterId, key: &str, args: Vec<Arg>) {
        if let Some((_, c)) = self.conn_of_character(character) {
            self.system(c, key, args);
        }
    }

    pub(super) fn tell_player(&self, player: PlayerId, key: &str, args: Vec<Arg>) {
        if let Some(&c) = self.players.get(&player) {
            self.system(c, key, args);
        }
    }

    fn error_to(&self, player: PlayerId, code: ErrorCode) {
        if let Some(&c) = self.players.get(&player) {
            self.reply_error(c, code, Vec::new());
        }
    }

    /// Runs `f` on the database and answers the player with its result.
    fn social_task<F>(&self, player: PlayerId, f: F)
    where
        F: std::future::Future<Output = SocialDone> + Send + 'static,
    {
        let done = self.done_tx.clone();
        tokio::spawn(async move {
            let _ = done.send(Done::Social(Box::new(f.await)));
            let _ = player;
        });
    }

    // Entering and leaving.

    /// The character entered the game: read what the gateway keeps for it
    /// and send the social window.
    pub(super) fn social_enter(&mut self, player: PlayerId, character: CharacterId, name: CharacterName) {
        let repo = self.repo.clone();
        self.social_task(player, async move {
            let fans = repo.fans(character).await.unwrap_or_default();
            let guild = repo.guild_of(character).await.ok().flatten();
            let home_visits = repo.home_visits(character).await.unwrap_or(0);
            SocialDone::Entered {
                character,
                name,
                fans,
                home_visits,
                guild,
            }
        });
        self.send_social(player);
    }

    /// The level the character entered with.
    pub(super) fn social_level_known(&mut self, player: PlayerId, level: u8) {
        self.social.levels.insert(player, level);
    }

    /// The character left: friends hear of it.
    pub(super) fn social_left(&mut self, player: PlayerId, character: CharacterId, name: &CharacterName) {
        self.social.levels.remove(&player);
        self.social.parties.remove(&player);
        self.social.asks.remove(&player);
        self.social.spoke.retain(|(p, _), _| *p != player);
        self.social.guilds.remove(&character);
        self.social.home_visits.remove(&character);
        if let Some(fans) = self.social.fans.remove(&character)
            && self.rules().friends.online_notice
        {
            for f in fans {
                self.tell_character(f, "social.friend_offline", vec![Arg::Str(name.to_string())]);
            }
        }
        // Friends see the change in their list.
        let watchers: Vec<CharacterId> = self
            .social
            .fans
            .iter()
            .filter(|(_, fans)| fans.contains(&character))
            .map(|(c, _)| *c)
            .collect();
        for w in watchers {
            if let Some((p, _)) = self.conn_of_character(w) {
                self.send_social(p);
            }
        }
    }

    /// A save of the player's sheet: a level gained pays the mentor.
    pub(super) fn social_level(&mut self, player: PlayerId, level: u8) {
        let Some(old) = self.social.levels.insert(player, level) else {
            return;
        };
        if level <= old {
            return;
        }
        let rules = self.rules().mentoring;
        if !rules.on {
            return;
        }
        let Some((character, name)) = self.character_of(player) else {
            return;
        };
        let repo = self.repo.clone();
        let done = self.done_tx.clone();
        tokio::spawn(async move {
            let now = login::now_unix();
            match repo
                .apprentice_level(
                    character,
                    level,
                    rules.graduate_level,
                    rules.reward_per_level,
                    now,
                )
                .await
            {
                Ok(Some((mentor, coins, finished))) => {
                    let _ = done.send(Done::Social(Box::new(SocialDone::Mentor {
                        mentor,
                        apprentice: name,
                        coins,
                        done: finished,
                    })));
                }
                Ok(None) => {}
                Err(e) => warn!(error = %e, "mentor pay not written"),
            }
        });
    }

    /// `owner`'s rule lets `visitor` into their home.
    pub(super) fn may_visit(&self, owner: (PlayerId, CharacterId), visitor: (PlayerId, CharacterId)) -> bool {
        let rule = self.social.home_visits.get(&owner.1).copied().unwrap_or_default();
        match rule {
            HomeVisits::Private => false,
            HomeVisits::Friends => self
                .social
                .fans
                .get(&visitor.1)
                .is_some_and(|f| f.contains(&owner.1)),
            HomeVisits::Group => self
                .social
                .parties
                .get(&owner.0)
                .is_some_and(|m| m.contains(&visitor.0)),
            HomeVisits::Guild => {
                let guild = |c: CharacterId| self.social.guilds.get(&c).map(|(g, _)| *g);
                guild(owner.1).is_some_and(|g| guild(visitor.1) == Some(g))
            }
            HomeVisits::Everyone => true,
        }
    }

    pub(super) fn on_parties(&mut self, groups: Vec<(PlayerId, Option<Vec<PlayerId>>)>) {
        for (p, g) in groups {
            match g {
                Some(members) => self.social.parties.insert(p, members),
                None => self.social.parties.remove(&p),
            };
        }
    }

    pub(super) fn on_player_kills(&mut self, kills: Vec<(PlayerId, PlayerId)>) {
        if !self.rules().bounties.on {
            return;
        }
        for (winner, fallen) in kills {
            let (Some((w, wn)), Some((f, fname))) = (self.character_of(winner), self.character_of(fallen))
            else {
                continue;
            };
            let (repo, done) = (self.repo.clone(), self.done_tx.clone());
            tokio::spawn(async move {
                match repo.claim_bounty(f, w, login::now_unix()).await {
                    Ok(Some(coins)) => {
                        let _ = done.send(Done::Social(Box::new(SocialDone::Bounty {
                            winner: wn,
                            fallen: fname,
                            winner_id: w,
                            coins,
                        })));
                    }
                    Ok(None) => {}
                    Err(e) => warn!(error = %e, "bounty not paid"),
                }
            });
        }
    }

    /// Once a second: questions run out, listings expire.
    pub(super) fn social_second(&mut self, now: u64) {
        let t = Instant::now();
        let gone: Vec<PlayerId> = self
            .social
            .asks
            .iter()
            .filter(|(_, a)| a.until <= t)
            .map(|(p, _)| *p)
            .collect();
        for p in gone {
            self.social.asks.remove(&p);
        }
        if now < self.social.next_expiry {
            return;
        }
        self.social.next_expiry = now + 60;
        let (repo, done) = (self.repo.clone(), self.done_tx.clone());
        tokio::spawn(async move {
            match repo.expire_listings(now).await {
                Ok(told) if !told.is_empty() => {
                    let _ = done.send(Done::Social(Box::new(SocialDone::NewMail(told))));
                }
                Ok(_) => {}
                Err(e) => warn!(error = %e, "listings not expired"),
            }
        });
    }

    // Chat channels.

    /// Group, server-wide and guild lines. `Err`: refused, with the code.
    pub(super) fn social_chat_targets(
        &mut self,
        c: ConnectionId,
        channel: &ChatChannel,
    ) -> Result<Vec<ConnectionId>, (ErrorCode, Vec<Arg>)> {
        let player = self
            .player_of_conn(c)
            .ok_or((ErrorCode::InvalidMessage, Vec::new()))?;
        let rules = self.rules().chat;
        match channel {
            ChatChannel::Party => {
                let members = self
                    .social
                    .parties
                    .get(&player)
                    .ok_or((ErrorCode::NoParty, Vec::new()))?;
                Ok(members
                    .iter()
                    .filter_map(|m| self.players.get(m).copied())
                    .collect())
            }
            ChatChannel::Global | ChatChannel::Trade => {
                let (on, level, cooldown) = match channel {
                    ChatChannel::Global => (rules.global, rules.global_level, rules.global_cooldown_secs),
                    _ => (rules.trade, rules.trade_level, rules.trade_cooldown_secs),
                };
                if !on {
                    return Err((ErrorCode::SocialOff, Vec::new()));
                }
                let mine = self.social.levels.get(&player).copied().unwrap_or(0);
                if mine < level {
                    return Err((ErrorCode::LevelTooLow, vec![Arg::Int(i64::from(level))]));
                }
                let key = (player, channel_slot(channel));
                let now = Instant::now();
                if let Some(last) = self.social.spoke.get(&key) {
                    let wait = Duration::from_secs(u64::from(cooldown));
                    if now.duration_since(*last) < wait {
                        return Err((ErrorCode::TooFast, Vec::new()));
                    }
                }
                self.social.spoke.insert(key, now);
                Ok(self
                    .conns
                    .iter()
                    .filter(|(_, conn)| matches!(conn.phase, Phase::InZone(_)))
                    .map(|(c, _)| *c)
                    .collect())
            }
            ChatChannel::Guild => {
                let (me, _) = self
                    .character_of(player)
                    .ok_or((ErrorCode::InvalidMessage, Vec::new()))?;
                let (guild, _) = *self
                    .social
                    .guilds
                    .get(&me)
                    .ok_or((ErrorCode::NotAllowed, Vec::new()))?;
                let members: Vec<CharacterId> = self
                    .social
                    .guilds
                    .iter()
                    .filter(|(_, (g, _))| *g == guild)
                    .map(|(c, _)| *c)
                    .collect();
                Ok(members
                    .into_iter()
                    .filter_map(|m| self.conn_of_character(m).map(|(_, c)| c))
                    .collect())
            }
            _ => Err((ErrorCode::InvalidMessage, Vec::new())),
        }
    }

    // Views.

    /// Reads the social window and sends it.
    pub(super) fn send_social(&self, player: PlayerId) {
        let Some((me, _)) = self.character_of(player) else {
            return;
        };
        let repo = self.repo.clone();
        self.social_task(player, async move {
            let friends = repo.friends(me).await.unwrap_or_default();
            let guild = repo.guild_of(me).await.ok().flatten();
            let (mentor, apprentices) = repo.mentoring(me).await.unwrap_or_default();
            let spouse = repo.spouse_of(me).await.ok().flatten();
            let unread = repo.unread_mail(me).await.unwrap_or(0);
            let bounties = repo.bounties(BOUNTIES_SHOWN).await.unwrap_or_default();
            SocialDone::View {
                player,
                rows: Box::new(ViewRows {
                    friends,
                    guild,
                    mentor,
                    apprentices,
                    spouse,
                    unread,
                    bounties,
                }),
            }
        });
    }

    fn person(&self, s: Someone) -> Person {
        Person {
            online: self.online_characters.contains(&s.id),
            name: s.name,
            level: s.level,
        }
    }

    fn send_mail_list(&self, player: PlayerId) {
        let Some((me, _)) = self.character_of(player) else {
            return;
        };
        let repo = self.repo.clone();
        self.social_task(player, async move {
            SocialDone::Mail {
                player,
                rows: repo.mail_for(me).await.unwrap_or_default(),
            }
        });
    }

    fn refresh(&self, characters: &[CharacterId]) {
        for ch in characters {
            if let Some((p, _)) = self.conn_of_character(*ch) {
                self.send_social(p);
            }
        }
    }

    pub(super) fn on_social_done(&mut self, d: SocialDone) {
        match d {
            SocialDone::Reply {
                player,
                result,
                refresh,
            } => {
                match result {
                    Ok(Some((key, args))) => self.tell_player(player, key, args),
                    Ok(None) => {}
                    Err(code) => self.error_to(player, code),
                }
                self.refresh(&refresh);
            }
            SocialDone::View { player, rows } => self.on_view(player, *rows),
            SocialDone::Mail { player, rows } => {
                let content = crate::content::slot_get(&self.cfg.slot);
                let cat = &content.catalog;
                let now = login::now_unix();
                let item = |id: &str| cat.item_by_name(id).map(|(i, _)| i);
                let list = rows
                    .into_iter()
                    .map(|m| {
                        let p = m.parcel.unwrap_or_default();
                        MailInfo {
                            id: m.id,
                            from: CharacterName::try_from(m.sender.as_str()).ok(),
                            kind: MailKind::parse(&m.kind),
                            item: matches!(m.kind.as_str(), "sold" | "bought" | "returned" | "expired")
                                .then(|| item(&m.subject))
                                .flatten(),
                            // The market and the server name an item by id:
                            // the client shows its name.
                            subject: m.subject,
                            body: m.body,
                            coins: p.coins,
                            stacks: p
                                .stacks
                                .iter()
                                .filter_map(|s| Some((item(&s.item)?, s.qty)))
                                .collect(),
                            pieces: p
                                .items
                                .iter()
                                .filter_map(|i| {
                                    let (id, def) = cat.item_by_name(&i.item)?;
                                    Some((id, i.rarity.map_or(def.rarity, rarity_of)))
                                })
                                .collect(),
                            read: m.read,
                            age_secs: now.saturating_sub(m.created_at),
                        }
                    })
                    .collect();
                if let Some(&c) = self.players.get(&player) {
                    self.net.send_msg(c, &ServerMsg::Mail(list));
                }
            }
            SocialDone::Market {
                player,
                me,
                rows,
                total,
                page,
            } => {
                let content = crate::content::slot_get(&self.cfg.slot);
                let now = login::now_unix();
                let listings = rows
                    .into_iter()
                    .filter_map(|l| {
                        Some(ListingInfo {
                            id: l.id,
                            seller: CharacterName::try_from(l.seller_name.as_str()).ok()?,
                            item: content.catalog.item_by_name(&l.item)?.0,
                            qty: l.qty,
                            rarity: rarity_of(l.rarity),
                            price: l.price,
                            mine: l.seller == me,
                            expires_in_secs: l.expires_at.saturating_sub(now),
                        })
                    })
                    .collect();
                if let Some(&c) = self.players.get(&player) {
                    let view = MarketView {
                        listings,
                        page,
                        total,
                        per_page: PER_PAGE,
                    };
                    self.net.send_msg(c, &ServerMsg::Market(Box::new(view)));
                }
            }
            SocialDone::Entered {
                character,
                name,
                fans,
                home_visits,
                guild,
            } => {
                if !self.online_characters.contains(&character) {
                    return;
                }
                self.social
                    .home_visits
                    .insert(character, HomeVisits::from_code(home_visits));
                if self.rules().friends.online_notice {
                    for f in &fans {
                        self.tell_character(*f, "social.friend_online", vec![Arg::Str(name.to_string())]);
                    }
                }
                self.refresh(&fans);
                self.social.fans.insert(character, fans);
                if let Some(g) = guild {
                    self.cache_guild(&g);
                }
            }
            SocialDone::Guild { guild, row, gone } => {
                for g in gone {
                    self.social.guilds.remove(&g);
                }
                match row {
                    Some(r) => {
                        self.cache_guild(&r);
                        let members: Vec<CharacterId> = r.members.iter().map(|m| m.id).collect();
                        self.refresh(&members);
                    }
                    None => {
                        self.social.guilds.retain(|_, (g, _)| *g != guild);
                        self.social.guild_names.remove(&guild);
                    }
                }
            }
            SocialDone::MailTaken {
                player,
                character,
                parcel,
            } => {
                let Some(parcel) = parcel else {
                    return self.error_to(player, ErrorCode::Gone);
                };
                self.social.next_delivery = self.social.next_delivery.wrapping_add(1);
                let id = MAIL_DELIVERY_BASE | self.social.next_delivery;
                self.social.delivering.insert(id, character);
                let parcel = crate::translation::parcel_to_sim(&parcel);
                self.to_player(
                    player,
                    Command::Deliver {
                        player,
                        escrow: id,
                        parcel: Box::new(parcel),
                    },
                );
                self.send_mail_list(player);
            }
            SocialDone::Posted { player, what, result } => self.on_posted(player, what, result),
            SocialDone::NewMail(to) => self.new_mail(&to),
            SocialDone::Fan { of, fan } => {
                if let Some(fans) = self.social.fans.get_mut(&of)
                    && !fans.contains(&fan)
                {
                    fans.push(fan);
                }
            }
            SocialDone::Bounty {
                winner,
                fallen,
                winner_id,
                coins,
            } => {
                self.tell_everyone(
                    "social.bounty_claimed",
                    vec![
                        Arg::Str(winner.to_string()),
                        Arg::Str(fallen.to_string()),
                        Arg::Int(i64::try_from(coins).unwrap_or(i64::MAX)),
                    ],
                );
                self.new_mail(&[winner_id]);
            }
            SocialDone::Mentor {
                mentor,
                apprentice,
                coins,
                done,
            } => {
                if coins > 0 {
                    self.tell_character(
                        mentor,
                        "social.mentor_paid",
                        vec![
                            Arg::Str(apprentice.to_string()),
                            Arg::Int(i64::try_from(coins).unwrap_or(i64::MAX)),
                        ],
                    );
                    self.new_mail(&[mentor]);
                }
                if done {
                    self.tell_character(mentor, "social.graduated", vec![Arg::Str(apprentice.to_string())]);
                    if let Some((p, _)) = self.online(&apprentice) {
                        self.tell_player(p, "social.graduated", vec![Arg::Str(apprentice.to_string())]);
                        self.send_social(p);
                    }
                    self.refresh(&[mentor]);
                }
            }
        }
    }

    fn cache_guild(&mut self, g: &GuildRow) {
        self.social.guild_names.insert(g.id, g.name.clone());
        for m in &g.members {
            if self.online_characters.contains(&m.id) {
                self.social.guilds.insert(m.id, (g.id, m.rank));
            }
        }
    }

    fn new_mail(&self, to: &[CharacterId]) {
        for ch in to {
            if let Some((p, _)) = self.conn_of_character(*ch) {
                self.tell_player(p, "social.new_mail", Vec::new());
                self.send_social(p);
            }
        }
    }

    fn on_view(&self, player: PlayerId, rows: ViewRows) {
        let Some(&c) = self.players.get(&player) else {
            return;
        };
        let r = self.rules();
        let guild = rows.guild.and_then(|g| {
            let me = self.character_of(player)?.0;
            let rank = g
                .members
                .iter()
                .find(|m| m.id == me)
                .map_or(RANK_MEMBER, |m| m.rank);
            Some(GuildInfo {
                name: protocol::GuildName::try_from(g.name.as_str()).ok()?,
                tag: protocol::GuildTag::try_from(g.tag.as_str()).ok()?,
                rank,
                members: g
                    .members
                    .into_iter()
                    .map(|m| {
                        (
                            Person {
                                online: self.online_characters.contains(&m.id),
                                name: m.name,
                                level: m.level,
                            },
                            m.rank,
                        )
                    })
                    .collect(),
                max_members: r.guilds.max_members,
            })
        });
        let view = SocialView {
            friends: rows.friends.into_iter().map(|s| self.person(s)).collect(),
            max_friends: r.friends.max,
            guild,
            mentor: rows.mentor.map(|s| self.person(s)),
            apprentices: rows.apprentices.into_iter().map(|s| self.person(s)).collect(),
            spouse: rows.spouse.map(|s| self.person(s)),
            unread_mail: rows.unread,
            bounties: rows.bounties,
            rules: SocialRulesInfo {
                mail: r.mail.on,
                postage: r.mail.postage,
                per_attachment: r.mail.per_attachment,
                max_attachments: r.mail.max_attachments,
                mail_level: r.mail.min_level,
                market: r.market.on,
                market_level: r.market.min_level,
                listing_cost: r.market.listing_cost,
                market_fee_permille: r.market.fee_permille,
                guilds: r.guilds.on,
                found_cost: r.guilds.found_cost,
                found_level: r.guilds.found_level,
                bounties: r.bounties.on,
                bounty_min: r.bounties.min,
                mentoring: r.mentoring.on,
                mentor_level: r.mentoring.mentor_level,
                mentor_gap: r.mentoring.level_gap,
                marriage: r.marriage.on,
                marriage_cost: r.marriage.cost,
                global_chat: r.chat.global,
                trade_chat: r.chat.trade,
            },
            home_visits: self.has_homes().then(|| {
                self.character_of(player)
                    .and_then(|(me, _)| self.social.home_visits.get(&me).copied())
                    .unwrap_or_default()
            }),
            rankings: self
                .cfg
                .content
                .rankings
                .iter()
                .filter_map(|r| Some((protocol::RankingId::try_from(r.id.as_str()).ok()?, r.name)))
                .collect(),
            goals: !self.cfg.content.goals.is_empty(),
        };
        self.net.send_msg(c, &ServerMsg::Social(Box::new(view)));
    }

    // Actions.

    pub(super) fn on_social_msg(&mut self, c: ConnectionId, msg: SocialMsg) {
        let Some(player) = self.player_of_conn(c) else {
            return self.fail(c, ErrorCode::InvalidMessage);
        };
        let Some((me, my_name)) = self.character_of(player) else {
            return;
        };
        let rules = self.rules();
        let repo = self.repo.clone();
        let now = login::now_unix();
        let my_level = self.social.levels.get(&player).copied().unwrap_or(0);
        match msg {
            SocialMsg::Refresh => self.send_social(player),
            SocialMsg::HomeVisits { rule } => {
                self.social.home_visits.insert(me, rule);
                let repo = repo.clone();
                tokio::spawn(async move {
                    if let Err(e) = repo.set_home_visits(me, rule.code()).await {
                        warn!(error = %e, "home visits not written");
                    }
                });
                self.send_social(player);
            }
            SocialMsg::VisitHome { name } => self.visit_home(player, me, &name),
            SocialMsg::AddFriend { name } => {
                let max = rules.friends.max;
                let done = self.done_tx.clone();
                tokio::spawn(async move {
                    let result = repo.add_friend(me, name, max, now).await;
                    if let Ok(s) = &result {
                        // The new friend's fans now include this character.
                        let _ = done.send(Done::Social(Box::new(SocialDone::Fan { of: s.id, fan: me })));
                    }
                    let _ = done.send(Done::Social(Box::new(SocialDone::Reply {
                        player,
                        refresh: vec![me],
                        result: result
                            .map(|s| Some(("social.friend_added", vec![Arg::Str(s.name.to_string())])))
                            .map_err(|e| code_of(&e)),
                    })));
                });
            }
            SocialMsg::RemoveFriend { name } => {
                self.social_task(player, async move {
                    let result = match repo.character_named(name).await {
                        Ok(Some(s)) => repo.remove_friend(me, s.id).await.map(|()| s),
                        Ok(None) => Err(RepoError::NotFound),
                        Err(e) => Err(e),
                    };
                    SocialDone::Reply {
                        player,
                        refresh: vec![me],
                        result: result
                            .map(|s| Some(("social.friend_removed", vec![Arg::Str(s.name.to_string())])))
                            .map_err(|e| code_of(&e)),
                    }
                });
            }
            SocialMsg::MailList => self.send_mail_list(player),
            SocialMsg::MailRead { id } => {
                tokio::spawn(async move {
                    let _ = repo.mark_read(me, id).await;
                });
            }
            SocialMsg::MailTake { id } => {
                self.social_task(player, async move {
                    SocialDone::MailTaken {
                        player,
                        character: me,
                        parcel: repo.take_mail(me, id).await.ok().flatten(),
                    }
                });
            }
            SocialMsg::MailDelete { id } => {
                let done = self.done_tx.clone();
                tokio::spawn(async move {
                    let result = repo.delete_mail(me, id).await;
                    let d = match result {
                        Ok(()) => SocialDone::Mail {
                            player,
                            rows: repo.mail_for(me).await.unwrap_or_default(),
                        },
                        Err(e) => SocialDone::Reply {
                            player,
                            result: Err(code_of(&e)),
                            refresh: Vec::new(),
                        },
                    };
                    let _ = done.send(Done::Social(Box::new(d)));
                });
            }
            SocialMsg::SendMail {
                to,
                subject,
                body,
                items,
                coins,
            } => {
                if !rules.mail.on {
                    return self.reply_error(c, ErrorCode::SocialOff, Vec::new());
                }
                if my_level < rules.mail.min_level {
                    return self.reply_error(
                        c,
                        ErrorCode::LevelTooLow,
                        vec![Arg::Int(i64::from(rules.mail.min_level))],
                    );
                }
                if items.len() > usize::from(rules.mail.max_attachments) {
                    return self.reply_error(c, ErrorCode::ListFull, Vec::new());
                }
                let n = u64::try_from(items.len()).unwrap_or(u64::MAX);
                let fee = rules
                    .mail
                    .postage
                    .saturating_add(rules.mail.per_attachment.saturating_mul(n));
                let what = Posting::Letter {
                    to: to.clone(),
                    subject: subject.into_string(),
                    body: body.into_string(),
                };
                self.post(player, me, items, coins, Some(to), fee, what);
            }
            SocialMsg::MarketSearch { item, mine, page } => {
                let content = crate::content::slot_get(&self.cfg.slot);
                let item = item.and_then(|i| content.catalog.item(i)).map(|d| d.id.clone());
                let seller = mine.then_some(me);
                self.social_task(player, async move {
                    let (rows, total) = repo
                        .listings(item, seller, page.saturating_mul(PER_PAGE), PER_PAGE, now)
                        .await
                        .unwrap_or_default();
                    SocialDone::Market {
                        player,
                        me,
                        rows,
                        total,
                        page,
                    }
                });
            }
            SocialMsg::MarketList { slot, qty, price } => {
                if !rules.market.on {
                    return self.reply_error(c, ErrorCode::SocialOff, Vec::new());
                }
                if my_level < rules.market.min_level {
                    return self.reply_error(
                        c,
                        ErrorCode::LevelTooLow,
                        vec![Arg::Int(i64::from(rules.market.min_level))],
                    );
                }
                if price == 0 || qty == 0 {
                    return self.reply_error(c, ErrorCode::InvalidSlot, Vec::new());
                }
                self.post(
                    player,
                    me,
                    vec![(slot, qty)],
                    0,
                    None,
                    rules.market.listing_cost,
                    Posting::List { price },
                );
            }
            SocialMsg::MarketBuy { listing, price } => {
                if !rules.market.on {
                    return self.reply_error(c, ErrorCode::SocialOff, Vec::new());
                }
                if my_level < rules.market.min_level {
                    return self.reply_error(
                        c,
                        ErrorCode::LevelTooLow,
                        vec![Arg::Int(i64::from(rules.market.min_level))],
                    );
                }
                self.post(player, me, Vec::new(), price, None, 0, Posting::Buy { listing });
            }
            SocialMsg::MarketCancel { listing } => {
                self.social_task(player, async move {
                    let result = repo.cancel_listing(me, listing, now).await;
                    SocialDone::Reply {
                        player,
                        refresh: vec![me],
                        result: result
                            .map(|()| Some(("social.listing_cancelled", Vec::new())))
                            .map_err(|e| code_of(&e)),
                    }
                });
            }
            SocialMsg::FoundGuild { name, tag } => {
                if !rules.guilds.on {
                    return self.reply_error(c, ErrorCode::SocialOff, Vec::new());
                }
                if my_level < rules.guilds.found_level {
                    return self.reply_error(
                        c,
                        ErrorCode::LevelTooLow,
                        vec![Arg::Int(i64::from(rules.guilds.found_level))],
                    );
                }
                let (name, tag) = (name.as_str().trim().to_owned(), tag.as_str().trim().to_owned());
                let fine = |s: &str, min: usize| {
                    s.chars().count() >= min
                        && s.chars().all(|ch| ch.is_alphanumeric() || ch == ' ' || ch == '_')
                };
                if !fine(&name, 3) || !fine(&tag, 2) || tag.contains(' ') {
                    return self.reply_error(c, ErrorCode::InvalidName, Vec::new());
                }
                if self.social.guilds.contains_key(&me) {
                    return self.reply_error(c, ErrorCode::AlreadyDone, Vec::new());
                }
                self.post(
                    player,
                    me,
                    Vec::new(),
                    0,
                    None,
                    rules.guilds.found_cost,
                    Posting::Found { name, tag },
                );
            }
            SocialMsg::GuildInvite { name } => {
                let Some(&(guild, rank)) = self.social.guilds.get(&me) else {
                    return self.reply_error(c, ErrorCode::NotAllowed, Vec::new());
                };
                if rank > RANK_OFFICER {
                    return self.reply_error(c, ErrorCode::NotAllowed, Vec::new());
                }
                let Some((target, tc)) = self.online(&name) else {
                    return self.reply_error(c, ErrorCode::PlayerOffline, Vec::new());
                };
                let Some((tch, _)) = self.character_of(target) else {
                    return;
                };
                if self.social.guilds.contains_key(&tch) {
                    return self.reply_error(c, ErrorCode::AlreadyDone, Vec::new());
                }
                let what = self.social.guild_names.get(&guild).cloned().unwrap_or_default();
                self.ask(target, tc, AskKind::Guild, player, me, &my_name, guild, what);
                self.system(c, "social.asked", vec![Arg::Str(name.to_string())]);
            }
            SocialMsg::GuildLeave => {
                self.social.guilds.remove(&me);
                let done = self.done_tx.clone();
                tokio::spawn(async move {
                    let d = match repo.leave_guild(me).await {
                        Ok((guild, _)) => SocialDone::Guild {
                            guild,
                            row: repo.guild(guild).await.ok().flatten(),
                            gone: vec![me],
                        },
                        Err(e) => SocialDone::Reply {
                            player,
                            result: Err(code_of(&e)),
                            refresh: Vec::new(),
                        },
                    };
                    let _ = done.send(Done::Social(Box::new(d)));
                    let _ = done.send(Done::Social(Box::new(SocialDone::Reply {
                        player,
                        result: Ok(Some(("social.guild_left", Vec::new()))),
                        refresh: vec![me],
                    })));
                });
            }
            SocialMsg::GuildRank { name, rank } => {
                let done = self.done_tx.clone();
                tokio::spawn(async move {
                    let target = match repo.character_named(name).await {
                        Ok(Some(t)) => t,
                        _ => {
                            let _ = done.send(Done::Social(Box::new(SocialDone::Reply {
                                player,
                                result: Err(ErrorCode::NoSuchCharacter),
                                refresh: Vec::new(),
                            })));
                            return;
                        }
                    };
                    let d = match repo.guild_act(me, target.id, rank).await {
                        Ok(guild) => SocialDone::Guild {
                            guild,
                            row: repo.guild(guild).await.ok().flatten(),
                            gone: if rank.is_none() {
                                vec![target.id]
                            } else {
                                Vec::new()
                            },
                        },
                        Err(e) => SocialDone::Reply {
                            player,
                            result: Err(code_of(&e)),
                            refresh: Vec::new(),
                        },
                    };
                    let _ = done.send(Done::Social(Box::new(d)));
                    if rank.is_none() {
                        let _ = done.send(Done::Social(Box::new(SocialDone::Reply {
                            player,
                            result: Ok(None),
                            refresh: vec![target.id],
                        })));
                    }
                });
            }
            SocialMsg::PlaceBounty { name, coins } => {
                if !rules.bounties.on {
                    return self.reply_error(c, ErrorCode::SocialOff, Vec::new());
                }
                if coins < rules.bounties.min.max(1) {
                    return self.reply_error(c, ErrorCode::NotEnoughCoins, Vec::new());
                }
                let fee = coins.saturating_mul(u64::from(rules.bounties.fee_permille)) / 1000;
                let what = Posting::Bounty {
                    target: name,
                    coins: coins.saturating_sub(fee),
                };
                self.post(player, me, Vec::new(), coins.saturating_sub(fee), None, fee, what);
            }
            SocialMsg::OfferMentor { name } => {
                let r = &rules.mentoring;
                if !r.on {
                    return self.reply_error(c, ErrorCode::SocialOff, Vec::new());
                }
                if my_level < r.mentor_level {
                    return self.reply_error(
                        c,
                        ErrorCode::LevelTooLow,
                        vec![Arg::Int(i64::from(r.mentor_level))],
                    );
                }
                let Some((target, tc)) = self.online(&name) else {
                    return self.reply_error(c, ErrorCode::PlayerOffline, Vec::new());
                };
                let theirs = self.social.levels.get(&target).copied().unwrap_or(0);
                if theirs >= r.graduate_level
                    || my_level.saturating_sub(theirs) < r.level_gap
                    || target == player
                {
                    return self.reply_error(c, ErrorCode::RequirementsNotMet, Vec::new());
                }
                self.ask(
                    target,
                    tc,
                    AskKind::Mentor,
                    player,
                    me,
                    &my_name,
                    0,
                    String::new(),
                );
                self.system(c, "social.asked", vec![Arg::Str(name.to_string())]);
            }
            SocialMsg::EndMentoring { name } => {
                self.social_task(player, async move {
                    let result = match repo.character_named(name).await {
                        Ok(Some(s)) => repo.end_mentoring(me, s.id).await.map(|()| s),
                        Ok(None) => Err(RepoError::NotFound),
                        Err(e) => Err(e),
                    };
                    match result {
                        Ok(s) => SocialDone::Reply {
                            player,
                            result: Ok(Some(("social.mentor_ended", vec![Arg::Str(s.name.to_string())]))),
                            refresh: vec![me, s.id],
                        },
                        Err(e) => SocialDone::Reply {
                            player,
                            result: Err(code_of(&e)),
                            refresh: Vec::new(),
                        },
                    }
                });
            }
            SocialMsg::Propose { name } => {
                let r = &rules.marriage;
                if !r.on {
                    return self.reply_error(c, ErrorCode::SocialOff, Vec::new());
                }
                let Some((target, tc)) = self.online(&name) else {
                    return self.reply_error(c, ErrorCode::PlayerOffline, Vec::new());
                };
                let theirs = self.social.levels.get(&target).copied().unwrap_or(0);
                if my_level < r.min_level || theirs < r.min_level {
                    return self.reply_error(
                        c,
                        ErrorCode::LevelTooLow,
                        vec![Arg::Int(i64::from(r.min_level))],
                    );
                }
                if target == player {
                    return self.reply_error(c, ErrorCode::InvalidTarget, Vec::new());
                }
                self.ask(
                    target,
                    tc,
                    AskKind::Marriage,
                    player,
                    me,
                    &my_name,
                    0,
                    String::new(),
                );
                self.system(c, "social.asked", vec![Arg::Str(name.to_string())]);
            }
            SocialMsg::Divorce => {
                self.social_task(player, async move {
                    match repo.divorce(me).await {
                        Ok(Some(other)) => SocialDone::Reply {
                            player,
                            result: Ok(Some(("social.divorced", Vec::new()))),
                            refresh: vec![me, other],
                        },
                        Ok(None) => SocialDone::Reply {
                            player,
                            result: Err(ErrorCode::RequirementsNotMet),
                            refresh: Vec::new(),
                        },
                        Err(e) => SocialDone::Reply {
                            player,
                            result: Err(code_of(&e)),
                            refresh: Vec::new(),
                        },
                    }
                });
            }
            SocialMsg::Answer { accept } => self.answer(player, me, my_name, accept),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn ask(
        &mut self,
        target: PlayerId,
        tc: ConnectionId,
        kind: AskKind,
        from: PlayerId,
        from_character: CharacterId,
        from_name: &CharacterName,
        guild: u64,
        what: String,
    ) {
        self.social.asks.insert(
            target,
            Ask {
                kind,
                from,
                from_character,
                guild,
                until: Instant::now() + Duration::from_secs(ASK_SECS),
            },
        );
        self.net.send_msg(
            tc,
            &ServerMsg::SocialAsk {
                kind,
                from: from_name.clone(),
                what,
            },
        );
    }

    fn answer(&mut self, player: PlayerId, me: CharacterId, my_name: CharacterName, accept: bool) {
        let Some(ask) = self.social.asks.remove(&player) else {
            return self.error_to(player, ErrorCode::Gone);
        };
        if !accept {
            self.tell_player(ask.from, "social.declined", vec![Arg::Str(my_name.to_string())]);
            return;
        }
        let rules = self.rules();
        let repo = self.repo.clone();
        let now = login::now_unix();
        match ask.kind {
            AskKind::Guild => {
                let max = rules.guilds.max_members;
                let guild = ask.guild;
                let done = self.done_tx.clone();
                tokio::spawn(async move {
                    let d = match repo.join_guild(guild, me, max, now).await {
                        Ok(()) => SocialDone::Guild {
                            guild,
                            row: repo.guild(guild).await.ok().flatten(),
                            gone: Vec::new(),
                        },
                        Err(e) => SocialDone::Reply {
                            player,
                            result: Err(code_of(&e)),
                            refresh: Vec::new(),
                        },
                    };
                    let _ = done.send(Done::Social(Box::new(d)));
                });
                self.tell_guild(
                    ask.guild,
                    "social.guild_joined",
                    vec![Arg::Str(my_name.to_string())],
                );
                self.tell_player(player, "social.guild_joined", vec![Arg::Str(my_name.to_string())]);
            }
            AskKind::Mentor => {
                let level = self.social.levels.get(&player).copied().unwrap_or(0);
                let mentor = ask.from_character;
                self.social_task(player, async move {
                    let result = repo.add_apprentice(mentor, me, level, now).await;
                    SocialDone::Reply {
                        player,
                        refresh: vec![me, mentor],
                        result: result
                            .map(|()| Some(("social.mentor_started", Vec::new())))
                            .map_err(|e| code_of(&e)),
                    }
                });
                self.tell_player(ask.from, "social.mentor_started", Vec::new());
            }
            AskKind::Marriage => {
                // The one who proposed pays, if still here.
                if !self.players.contains_key(&ask.from) {
                    return self.error_to(player, ErrorCode::PlayerOffline);
                }
                let what = Posting::Marry {
                    spouse: me,
                    name: my_name,
                };
                self.post(
                    ask.from,
                    ask.from_character,
                    Vec::new(),
                    0,
                    None,
                    rules.marriage.cost,
                    what,
                );
            }
        }
    }

    fn tell_guild(&self, guild: u64, key: &str, args: Vec<Arg>) {
        for (ch, (g, _)) in &self.social.guilds {
            if *g == guild {
                self.tell_character(*ch, key, args.clone());
            }
        }
    }

    /// A tagged deposit: the zone takes `items`, `coins` and `fee` out of
    /// the sheet and the saver writes the post.
    #[allow(clippy::too_many_arguments)]
    fn post(
        &mut self,
        player: PlayerId,
        from: CharacterId,
        items: Vec<(u16, u32)>,
        coins: u64,
        to: Option<CharacterName>,
        fee: u64,
        what: Posting,
    ) {
        self.social.next_tag = self.social.next_tag.wrapping_add(1).max(1);
        let tag = self.social.next_tag;
        self.social.posts.insert(tag, Waiting { player, what });
        self.to_player(
            player,
            Command::EscrowDeposit {
                player,
                from,
                items,
                coins,
                to,
                fee,
                tag,
            },
        );
    }

    /// The zone took a tagged deposit: what the database writes.
    pub(super) fn post_of(
        &mut self,
        tag: u64,
        parcel: &sim::EscrowParcel,
    ) -> Option<(Waiting, Option<Post>)> {
        let w = self.social.posts.remove(&tag)?;
        let rules = self.rules();
        let post = match &w.what {
            Posting::Letter { to, subject, body } => Some(Post::Letter {
                to: to.clone(),
                subject: subject.clone(),
                body: body.clone(),
            }),
            Posting::List { price } => {
                // Exactly one stack or one piece goes on the market.
                let content = crate::content::slot_get(&self.cfg.slot);
                let one = match (parcel.stacks.as_slice(), parcel.items.as_slice()) {
                    ([s], []) => Some((s.item.clone(), s.qty, 0u8)),
                    ([], [i]) => {
                        let own = content.catalog.item_by_name(&i.item).map(|(_, d)| d.rarity);
                        let r = i.rarity.or(own).unwrap_or_default();
                        Some((i.item.clone(), 1, r as u8))
                    }
                    _ => None,
                };
                one.map(|(item, qty, rarity)| Post::List {
                    price: *price,
                    expires_at: login::now_unix()
                        .saturating_add(u64::from(rules.market.listing_hours).saturating_mul(3600)),
                    item,
                    qty,
                    rarity,
                    max: rules.market.max_listings,
                })
            }
            Posting::Buy { listing } => Some(Post::Buy {
                listing: *listing,
                fee_permille: rules.market.fee_permille,
            }),
            Posting::Found { name, tag } => Some(Post::Found {
                name: name.clone(),
                tag: tag.clone(),
            }),
            Posting::Bounty { target, .. } => Some(Post::Bounty {
                target: target.clone(),
            }),
            Posting::Marry { spouse, .. } => Some(Post::Marry { spouse: *spouse }),
        };
        Some((w, post))
    }

    fn on_posted(&mut self, player: PlayerId, what: Posting, result: Result<Posted, ErrorCode>) {
        let posted = match result {
            Ok(p) => p,
            Err(code) => return self.error_to(player, code),
        };
        let me = self.character_of(player).map(|(c, _)| c);
        self.new_mail(&posted.new_mail);
        match what {
            Posting::Letter { to, .. } => {
                self.tell_player(player, "social.mail_sent", vec![Arg::Str(to.to_string())])
            }
            Posting::List { .. } => self.tell_player(player, "social.listed", Vec::new()),
            Posting::Buy { .. } => self.tell_player(player, "social.bought", Vec::new()),
            Posting::Found { name, .. } => {
                self.tell_everyone("social.guild_founded", vec![Arg::Str(name)]);
                if let Some(me) = me {
                    let (repo, done) = (self.repo.clone(), self.done_tx.clone());
                    tokio::spawn(async move {
                        if let Ok(Some(row)) = repo.guild_of(me).await {
                            let _ = done.send(Done::Social(Box::new(SocialDone::Guild {
                                guild: row.id,
                                row: Some(row),
                                gone: Vec::new(),
                            })));
                        }
                    });
                }
            }
            Posting::Bounty { target, coins } => self.tell_player(
                player,
                "social.bounty_placed",
                vec![
                    Arg::Str(target.to_string()),
                    Arg::Int(i64::try_from(coins).unwrap_or(i64::MAX)),
                ],
            ),
            Posting::Marry { spouse, name } => {
                let proposer = self
                    .character_of(player)
                    .map(|(_, n)| n.to_string())
                    .unwrap_or_default();
                if self.rules().marriage.tell_server {
                    self.tell_everyone(
                        "social.wedding",
                        vec![Arg::Str(proposer), Arg::Str(name.to_string())],
                    );
                } else {
                    self.tell_player(player, "social.married", vec![Arg::Str(name.to_string())]);
                    self.tell_character(spouse, "social.married", vec![Arg::Str(proposer)]);
                }
                if let Some(me) = me {
                    self.refresh(&[me, spouse]);
                }
            }
        }
        if let Some(me) = me {
            self.refresh(&[me]);
        }
    }

    /// The character a letter's delivery is for, once.
    pub(super) fn take_mail_delivery(&mut self, id: u64) -> Option<CharacterId> {
        self.social.delivering.remove(&id)
    }

    /// No room for a letter's parcel: it goes back into a letter.
    pub(super) fn mail_back_parcel(&self, character: CharacterId, parcel: &sim::EscrowParcel) {
        let parcel = crate::translation::parcel_to_saved(parcel);
        let (repo, done) = (self.repo.clone(), self.done_tx.clone());
        tokio::spawn(async move {
            match repo.mail_back(character, parcel, login::now_unix()).await {
                Ok(_) => {
                    let _ = done.send(Done::Social(Box::new(SocialDone::NewMail(vec![character]))));
                }
                Err(e) => warn!(error = %e, "letter parcel not put back"),
            }
        });
    }
}
