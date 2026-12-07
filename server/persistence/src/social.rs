//! What players do together, kept in the database: friends, letters, the
//! market, guilds, bounties, mentors and spouses.
//!
//! Anything that moves coins or items goes through custody (`escrow`,
//! rule 4): a deposit is one transaction with the sender's sheet
//! ([`Repository::commit_post`]); letters carry `held` custody rows that
//! wait until their recipient takes them ([`Repository::take_mail`]).

use crate::sheet::decode;
use crate::sqlite::{db, id_u32, insert_escrow, name_key, save_one, sheet_parcel};
use crate::{CharacterSave, EscrowParcel, RepoError, Repository, SqliteRepo};
use base::{CharacterId, CharacterName};
use rusqlite::{OptionalExtension, Transaction, params};

/// A refusal by the rules of the database: the player's mistake, not the
/// server's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SocialRefusal {
    /// Already there (a friend, a member, married).
    Already,
    /// A list is full (friends, listings, members).
    Full,
    /// The thing changed or is gone (a listing sold, a price changed).
    Changed,
    /// Not allowed by rank or relation.
    NotAllowed,
    /// The name is used (a guild).
    Taken,
    /// Something is still attached (a letter with items).
    NotEmpty,
}

/// A character found by name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Someone {
    pub id: CharacterId,
    pub name: CharacterName,
    pub level: u8,
}

/// What a custody deposit is for, written with the sender's sheet in one
/// transaction.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Post {
    /// A letter; the parcel (maybe empty) waits in it.
    Letter {
        to: CharacterName,
        subject: String,
        body: String,
    },
    /// The parcel (one stack or piece) goes on the market.
    List {
        price: u64,
        expires_at: u64,
        item: String,
        qty: u32,
        rarity: u8,
        max: u16,
    },
    /// The parcel's coins buy a listing; the seller gets the price less
    /// `fee_permille` by letter, the buyer the goods.
    Buy { listing: u64, fee_permille: u32 },
    /// Founds a guild (the cost was taken by the zone).
    Found { name: String, tag: String },
    /// The parcel's coins go on `target`'s head.
    Bounty { target: CharacterName },
    /// Marries `spouse` (the cost was taken by the zone).
    Marry { spouse: CharacterId },
}

/// Who to tell after a post: characters with a new letter.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Posted {
    pub new_mail: Vec<CharacterId>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MailRow {
    pub id: u64,
    /// The sender's name; empty for the server.
    pub sender: String,
    /// `letter`, `sold`, `bought`, `returned`, `expired`, `bounty`, `mentor`.
    pub kind: String,
    pub subject: String,
    pub body: String,
    pub parcel: Option<EscrowParcel>,
    pub read: bool,
    pub created_at: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListingRow {
    pub id: u64,
    pub seller: CharacterId,
    pub seller_name: String,
    pub item: String,
    pub qty: u32,
    pub rarity: u8,
    pub price: u64,
    pub expires_at: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MemberRow {
    pub id: CharacterId,
    pub name: CharacterName,
    pub rank: u8,
    pub level: u8,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GuildRow {
    pub id: u64,
    pub name: String,
    pub tag: String,
    /// Leader first, then by rank and name.
    pub members: Vec<MemberRow>,
}

/// Guild ranks.
pub const RANK_LEADER: u8 = 0;
pub const RANK_OFFICER: u8 = 1;
pub const RANK_MEMBER: u8 = 2;

fn refused(r: SocialRefusal) -> RepoError {
    RepoError::Refused(r)
}

fn char_id(v: i64) -> Result<CharacterId, RepoError> {
    Ok(CharacterId::new(id_u32(v)?))
}

fn name_of(v: String) -> Result<CharacterName, RepoError> {
    CharacterName::try_from(v).map_err(|e| RepoError::Corrupt(e.to_string()))
}

/// A live character by name: id, name and level.
fn find(tx: &rusqlite::Connection, name: &CharacterName) -> Result<Option<Someone>, RepoError> {
    let row: Option<(i64, String, u16, Vec<u8>)> = tx
        .query_row(
            "SELECT id, name, version, sheet FROM characters WHERE name_key = ?1 AND deleted_at IS NULL",
            params![name_key(name)],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()
        .map_err(db)?;
    row.map(|(id, name, v, sheet)| {
        Ok(Someone {
            id: char_id(id)?,
            name: name_of(name)?,
            level: decode(v, &sheet)?.progress.level,
        })
    })
    .transpose()
}

/// A live character by id.
fn by_id(tx: &rusqlite::Connection, id: CharacterId) -> Result<Option<Someone>, RepoError> {
    let row: Option<(String, u16, Vec<u8>)> = tx
        .query_row(
            "SELECT name, version, sheet FROM characters WHERE id = ?1 AND deleted_at IS NULL",
            params![id.get()],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()
        .map_err(db)?;
    row.map(|(name, v, sheet)| {
        Ok(Someone {
            id,
            name: name_of(name)?,
            level: decode(v, &sheet)?.progress.level,
        })
    })
    .transpose()
}

/// A letter, with a `held` custody row for its parcel when it has one.
#[allow(clippy::too_many_arguments)]
fn insert_mail(
    tx: &Transaction<'_>,
    recipient: CharacterId,
    sender: &str,
    kind: &str,
    subject: &str,
    body: &str,
    escrow: Option<u64>,
    now: u64,
) -> Result<u64, RepoError> {
    tx.execute(
        "INSERT INTO mail (recipient, sender, kind, subject, body, escrow_id, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            recipient.get(),
            sender,
            kind,
            subject,
            body,
            escrow.map(|e| e as i64),
            now as i64
        ],
    )
    .map_err(db)?;
    Ok(tx.last_insert_rowid() as u64)
}

/// A parcel held for a letter.
fn hold(
    tx: &Transaction<'_>,
    sender: Option<CharacterId>,
    recipient: CharacterId,
    parcel: &EscrowParcel,
    allowed: &[CharacterId],
    now: u64,
) -> Result<Option<u64>, RepoError> {
    if parcel.coins == 0 && parcel.stacks.is_empty() && parcel.items.is_empty() {
        return Ok(None);
    }
    let id = insert_escrow(tx, sender, recipient, parcel, allowed, now)?;
    tx.execute("UPDATE escrow SET held = 1 WHERE id = ?1", params![id as i64])
        .map_err(db)?;
    Ok(Some(id))
}

/// Moves a held parcel to another recipient (a sold listing to its buyer).
fn hand_over(tx: &Transaction<'_>, escrow: u64, to: CharacterId) -> Result<(), RepoError> {
    tx.execute(
        "UPDATE escrow SET recipient = ?1, held = 1 WHERE id = ?2",
        params![to.get(), escrow as i64],
    )
    .map_err(db)?;
    Ok(())
}

fn coin_sink(tx: &Transaction<'_>, flow: &str, amount: u64, now: u64) -> Result<(), RepoError> {
    if amount == 0 {
        return Ok(());
    }
    tx.execute(
        "INSERT INTO coin_flow (at, flow, created, amount) VALUES (?1, ?2, ?3, ?4)",
        params![now as i64, flow, 0, amount as i64],
    )
    .map_err(db)?;
    Ok(())
}

fn coin_source(tx: &Transaction<'_>, flow: &str, amount: u64, now: u64) -> Result<(), RepoError> {
    if amount == 0 {
        return Ok(());
    }
    tx.execute(
        "INSERT INTO coin_flow (at, flow, created, amount) VALUES (?1, ?2, ?3, ?4)",
        params![now as i64, flow, 1, amount as i64],
    )
    .map_err(db)?;
    Ok(())
}

fn coins(amount: u64) -> EscrowParcel {
    EscrowParcel {
        coins: amount,
        ..EscrowParcel::default()
    }
}

fn guild_id_of(tx: &rusqlite::Connection, who: CharacterId) -> Result<Option<(u64, u8)>, RepoError> {
    tx.query_row(
        "SELECT guild_id, rank FROM guild_members WHERE character_id = ?1",
        params![who.get()],
        |r| Ok((r.get::<_, i64>(0)? as u64, r.get::<_, u8>(1)?)),
    )
    .optional()
    .map_err(db)
}

fn spouse(tx: &rusqlite::Connection, who: CharacterId) -> Result<Option<CharacterId>, RepoError> {
    let s: Option<i64> = tx
        .query_row(
            "SELECT spouse_id FROM spouses WHERE character_id = ?1",
            params![who.get()],
            |r| r.get(0),
        )
        .optional()
        .map_err(db)?;
    s.map(char_id).transpose()
}

impl SqliteRepo {
    pub async fn character_named(&self, name: CharacterName) -> Result<Option<Someone>, RepoError> {
        self.run(move |c| find(c, &name)).await
    }

    pub async fn character_by_id(&self, id: CharacterId) -> Result<Option<Someone>, RepoError> {
        self.run(move |c| by_id(c, id)).await
    }

    pub async fn friends(&self, me: CharacterId) -> Result<Vec<Someone>, RepoError> {
        self.run(move |c| {
            let ids: Vec<i64> = c
                .prepare_cached("SELECT friend_id FROM friends WHERE character_id = ?1")
                .map_err(db)?
                .query_map(params![me.get()], |r| r.get(0))
                .map_err(db)?
                .collect::<Result<_, _>>()
                .map_err(db)?;
            let mut out = Vec::new();
            for id in ids {
                if let Some(s) = by_id(c, char_id(id)?)? {
                    out.push(s);
                }
            }
            out.sort_by(|a, b| a.name.as_str().cmp(b.name.as_str()));
            Ok(out)
        })
        .await
    }

    /// Characters that list `me` as a friend.
    pub async fn fans(&self, me: CharacterId) -> Result<Vec<CharacterId>, RepoError> {
        self.run(move |c| {
            c.prepare_cached("SELECT character_id FROM friends WHERE friend_id = ?1")
                .map_err(db)?
                .query_map(params![me.get()], |r| r.get::<_, i64>(0))
                .map_err(db)?
                .map(|r| r.map_err(db).and_then(char_id))
                .collect()
        })
        .await
    }

    pub async fn add_friend(
        &self,
        me: CharacterId,
        name: CharacterName,
        max: u16,
        now: u64,
    ) -> Result<Someone, RepoError> {
        self.run(move |c| {
            let tx = c.transaction().map_err(db)?;
            let other = find(&tx, &name)?
                .filter(|o| o.id != me)
                .ok_or(RepoError::NotFound)?;
            let have: i64 = tx
                .query_row(
                    "SELECT COUNT(*) FROM friends WHERE character_id = ?1",
                    params![me.get()],
                    |r| r.get(0),
                )
                .map_err(db)?;
            if have >= i64::from(max) {
                return Err(refused(SocialRefusal::Full));
            }
            let n = tx
                .execute(
                    "INSERT OR IGNORE INTO friends (character_id, friend_id, since) VALUES (?1, ?2, ?3)",
                    params![me.get(), other.id.get(), now as i64],
                )
                .map_err(db)?;
            if n == 0 {
                return Err(refused(SocialRefusal::Already));
            }
            tx.commit().map_err(db)?;
            Ok(other)
        })
        .await
    }

    pub async fn remove_friend(&self, me: CharacterId, friend: CharacterId) -> Result<(), RepoError> {
        self.run(move |c| {
            c.execute(
                "DELETE FROM friends WHERE character_id = ?1 AND friend_id = ?2",
                params![me.get(), friend.get()],
            )
            .map_err(db)?;
            Ok(())
        })
        .await
    }

    /// The sender's sheet (without what it gave) and what the deposit is
    /// for, in one transaction. On any error nothing was written and the
    /// zone gives the parcel back.
    pub async fn commit_post(
        &self,
        save: CharacterSave,
        post: Post,
        parcel: EscrowParcel,
        now: u64,
    ) -> Result<Posted, RepoError> {
        self.run(move |c| {
            let tx = c.transaction().map_err(db)?;
            let me = save.id;
            let sender = by_id(&tx, me)?.ok_or(RepoError::NotFound)?;
            let mut posted = Posted::default();
            match post {
                Post::Letter { to, subject, body } => {
                    let other = find(&tx, &to)?.filter(|o| o.id != me).ok_or(RepoError::NotFound)?;
                    let escrow = hold(&tx, Some(me), other.id, &parcel, &[me], now)?;
                    insert_mail(
                        &tx,
                        other.id,
                        sender.name.as_str(),
                        "letter",
                        &subject,
                        &body,
                        escrow,
                        now,
                    )?;
                    posted.new_mail.push(other.id);
                }
                Post::List {
                    price,
                    expires_at,
                    item,
                    qty,
                    rarity,
                    max,
                } => {
                    let have: i64 = tx
                        .query_row(
                            "SELECT COUNT(*) FROM market WHERE seller = ?1",
                            params![me.get()],
                            |r| r.get(0),
                        )
                        .map_err(db)?;
                    if have >= i64::from(max) {
                        return Err(refused(SocialRefusal::Full));
                    }
                    let escrow = hold(&tx, Some(me), me, &parcel, &[me], now)?.ok_or(RepoError::NotFound)?;
                    tx.execute(
                        "INSERT INTO market (seller, seller_name, item, qty, rarity, price, escrow_id, created_at, expires_at)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                        params![
                            me.get(),
                            sender.name.as_str(),
                            item,
                            qty,
                            rarity,
                            price as i64,
                            escrow as i64,
                            now as i64,
                            expires_at as i64
                        ],
                    )
                    .map_err(db)?;
                }
                Post::Buy { listing, fee_permille } => {
                    let row: Option<(i64, i64, i64, String, u32)> = tx
                        .query_row(
                            "SELECT seller, price, escrow_id, item, qty FROM market WHERE id = ?1",
                            params![listing as i64],
                            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
                        )
                        .optional()
                        .map_err(db)?;
                    let (seller, price, escrow, item, qty) = row.ok_or(refused(SocialRefusal::Changed))?;
                    let seller = char_id(seller)?;
                    let price = price as u64;
                    if seller == me || parcel.coins != price || !parcel.stacks.is_empty() || !parcel.items.is_empty()
                    {
                        return Err(refused(SocialRefusal::Changed));
                    }
                    tx.execute("DELETE FROM market WHERE id = ?1", params![listing as i64])
                        .map_err(db)?;
                    let escrow = escrow as u64;
                    hand_over(&tx, escrow, me)?;
                    let seller_name = by_id(&tx, seller)?.map(|s| s.name.to_string()).unwrap_or_default();
                    insert_mail(
                        &tx,
                        me,
                        &seller_name,
                        "bought",
                        &item,
                        &qty.to_string(),
                        Some(escrow),
                        now,
                    )?;
                    let fee = price.saturating_mul(u64::from(fee_permille)) / 1000;
                    let earned = price.saturating_sub(fee);
                    coin_sink(&tx, "market_fee", fee, now)?;
                    let paid = hold(&tx, Some(me), seller, &coins(earned), &[me], now)?;
                    insert_mail(
                        &tx,
                        seller,
                        sender.name.as_str(),
                        "sold",
                        &item,
                        &qty.to_string(),
                        paid,
                        now,
                    )?;
                    posted.new_mail.extend([me, seller]);
                }
                Post::Found { name, tag } => {
                    if guild_id_of(&tx, me)?.is_some() {
                        return Err(refused(SocialRefusal::Already));
                    }
                    let key = name.to_lowercase();
                    let taken: Option<i64> = tx
                        .query_row("SELECT id FROM guilds WHERE name_key = ?1", params![key], |r| r.get(0))
                        .optional()
                        .map_err(db)?;
                    if taken.is_some() {
                        return Err(refused(SocialRefusal::Taken));
                    }
                    tx.execute(
                        "INSERT INTO guilds (name, name_key, tag, created_at) VALUES (?1, ?2, ?3, ?4)",
                        params![name, key, tag, now as i64],
                    )
                    .map_err(db)?;
                    let guild = tx.last_insert_rowid();
                    tx.execute(
                        "INSERT INTO guild_members (character_id, guild_id, rank, joined_at) VALUES (?1, ?2, 0, ?3)",
                        params![me.get(), guild, now as i64],
                    )
                    .map_err(db)?;
                }
                Post::Bounty { target } => {
                    let target = find(&tx, &target)?.filter(|t| t.id != me).ok_or(RepoError::NotFound)?.id;
                    if parcel.coins == 0 {
                        return Err(RepoError::NotFound);
                    }
                    tx.execute(
                        "INSERT INTO bounties (target, coins, placed_at) VALUES (?1, ?2, ?3)
                         ON CONFLICT(target) DO UPDATE SET coins = coins + ?2, placed_at = ?3",
                        params![target.get(), parcel.coins as i64, now as i64],
                    )
                    .map_err(db)?;
                }
                Post::Marry { spouse: other } => {
                    if other == me || by_id(&tx, other)?.is_none() {
                        return Err(RepoError::NotFound);
                    }
                    if spouse(&tx, me)?.is_some() || spouse(&tx, other)?.is_some() {
                        return Err(refused(SocialRefusal::Already));
                    }
                    for (a, b) in [(me, other), (other, me)] {
                        tx.execute(
                            "INSERT INTO spouses (character_id, spouse_id, since) VALUES (?1, ?2, ?3)",
                            params![a.get(), b.get(), now as i64],
                        )
                        .map_err(db)?;
                    }
                }
            }
            if let Some(item) = save_one(&tx, &save, now)? {
                return Err(RepoError::ItemOwned(item));
            }
            tx.commit().map_err(db)?;
            Ok(posted)
        })
        .await
    }

    /// The newest letters first (at most 100).
    pub async fn mail_for(&self, me: CharacterId) -> Result<Vec<MailRow>, RepoError> {
        self.run(move |c| {
            type Row = (i64, String, String, String, String, Option<i64>, i64, i64);
            let rows: Vec<Row> = c
                .prepare_cached(
                    "SELECT id, sender, kind, subject, body, escrow_id, read, created_at FROM mail
                     WHERE recipient = ?1 ORDER BY id DESC LIMIT 100",
                )
                .map_err(db)?
                .query_map(params![me.get()], |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get(5)?,
                        r.get(6)?,
                        r.get(7)?,
                    ))
                })
                .map_err(db)?
                .collect::<Result<_, _>>()
                .map_err(db)?;
            let mut out = Vec::new();
            for (id, sender, kind, subject, body, escrow, read, at) in rows {
                let parcel = match escrow {
                    Some(e) => c
                        .query_row(
                            "SELECT version, parcel FROM escrow WHERE id = ?1",
                            params![e],
                            |r| Ok((r.get::<_, u16>(0)?, r.get::<_, Vec<u8>>(1)?)),
                        )
                        .optional()
                        .map_err(db)?
                        .map(|(v, b)| decode(v, &b).map(sheet_parcel))
                        .transpose()?,
                    None => None,
                };
                out.push(MailRow {
                    id: id as u64,
                    sender,
                    kind,
                    subject,
                    body,
                    parcel,
                    read: read != 0,
                    created_at: at as u64,
                });
            }
            Ok(out)
        })
        .await
    }

    pub async fn unread_mail(&self, me: CharacterId) -> Result<u32, RepoError> {
        self.run(move |c| {
            c.query_row(
                "SELECT COUNT(*) FROM mail WHERE recipient = ?1 AND read = 0",
                params![me.get()],
                |r| r.get::<_, u32>(0),
            )
            .map_err(db)
        })
        .await
    }

    pub async fn mark_read(&self, me: CharacterId, id: u64) -> Result<(), RepoError> {
        self.run(move |c| {
            c.execute(
                "UPDATE mail SET read = 1 WHERE id = ?1 AND recipient = ?2",
                params![id as i64, me.get()],
            )
            .map_err(db)?;
            Ok(())
        })
        .await
    }

    /// Deletes a letter with nothing left in it.
    pub async fn delete_mail(&self, me: CharacterId, id: u64) -> Result<(), RepoError> {
        self.run(move |c| {
            let escrow: Option<Option<i64>> = c
                .query_row(
                    "SELECT escrow_id FROM mail WHERE id = ?1 AND recipient = ?2",
                    params![id as i64, me.get()],
                    |r| r.get(0),
                )
                .optional()
                .map_err(db)?;
            match escrow {
                None => Err(RepoError::NotFound),
                Some(Some(_)) => Err(refused(SocialRefusal::NotEmpty)),
                Some(None) => {
                    c.execute("DELETE FROM mail WHERE id = ?1", params![id as i64])
                        .map_err(db)?;
                    Ok(())
                }
            }
        })
        .await
    }

    /// Takes what a letter carries out of custody (the letter stays, now
    /// empty). `None`: nothing in it, or not this character's.
    pub async fn take_mail(&self, me: CharacterId, id: u64) -> Result<Option<EscrowParcel>, RepoError> {
        self.run(move |c| {
            let tx = c.transaction().map_err(db)?;
            let escrow: Option<i64> = tx
                .query_row(
                    "SELECT escrow_id FROM mail WHERE id = ?1 AND recipient = ?2",
                    params![id as i64, me.get()],
                    |r| r.get(0),
                )
                .optional()
                .map_err(db)?
                .flatten();
            let Some(escrow) = escrow else {
                return Ok(None);
            };
            let row: Option<(u16, Vec<u8>)> = tx
                .query_row(
                    "SELECT version, parcel FROM escrow WHERE id = ?1 AND recipient = ?2",
                    params![escrow, me.get()],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()
                .map_err(db)?;
            let Some((version, bytes)) = row else {
                return Ok(None);
            };
            let parcel = sheet_parcel(decode(version, &bytes)?);
            tx.execute("DELETE FROM escrow WHERE id = ?1", params![escrow])
                .map_err(db)?;
            tx.execute("DELETE FROM item_owners WHERE escrow_id = ?1", params![escrow])
                .map_err(db)?;
            tx.execute(
                "UPDATE mail SET escrow_id = NULL, read = 1 WHERE id = ?1",
                params![id as i64],
            )
            .map_err(db)?;
            tx.commit().map_err(db)?;
            Ok(Some(parcel))
        })
        .await
    }

    /// A parcel the backpack had no room for goes back into a letter.
    pub async fn mail_back(&self, me: CharacterId, parcel: EscrowParcel, now: u64) -> Result<u64, RepoError> {
        self.run(move |c| {
            let tx = c.transaction().map_err(db)?;
            let escrow = hold(&tx, None, me, &parcel, &[me], now)?;
            let id = insert_mail(&tx, me, "", "returned", "", "", escrow, now)?;
            tx.commit().map_err(db)?;
            Ok(id)
        })
        .await
    }

    /// A letter from the server with new coins (a mentor's pay).
    pub async fn server_mail(
        &self,
        to: CharacterId,
        kind: String,
        subject: String,
        body: String,
        coins: u64,
        now: u64,
    ) -> Result<u64, RepoError> {
        self.run(move |c| {
            let tx = c.transaction().map_err(db)?;
            coin_source(&tx, &kind, coins, now)?;
            let escrow = hold(&tx, None, to, &self::coins(coins), &[], now)?;
            let id = insert_mail(&tx, to, "", &kind, &subject, &body, escrow, now)?;
            tx.commit().map_err(db)?;
            Ok(id)
        })
        .await
    }

    /// Listings, cheapest first; `item`: only that item id. Returns the
    /// page and how many there are in all.
    pub async fn listings(
        &self,
        item: Option<String>,
        seller: Option<CharacterId>,
        offset: u32,
        limit: u32,
        now: u64,
    ) -> Result<(Vec<ListingRow>, u32), RepoError> {
        self.run(move |c| {
            let filter = "expires_at > ?1 AND (?2 = '' OR item = ?2) AND (?3 = 0 OR seller = ?3)";
            let item = item.unwrap_or_default();
            let seller = seller.map_or(0, |s| s.get());
            let total: u32 = c
                .query_row(
                    &format!("SELECT COUNT(*) FROM market WHERE {filter}"),
                    params![now as i64, item, seller],
                    |r| r.get(0),
                )
                .map_err(db)?;
            let sql = format!(
                "SELECT id, seller, seller_name, item, qty, rarity, price, expires_at FROM market
                 WHERE {filter} ORDER BY price, id LIMIT {limit} OFFSET {offset}"
            );
            let mut st = c.prepare(&sql).map_err(db)?;
            let rows = st
                .query_map(params![now as i64, item, seller], |r| {
                    Ok((
                        r.get::<_, i64>(0)?,
                        r.get::<_, i64>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, u32>(4)?,
                        r.get::<_, u8>(5)?,
                        r.get::<_, i64>(6)?,
                        r.get::<_, i64>(7)?,
                    ))
                })
                .map_err(db)?
                .collect::<Result<Vec<_>, _>>()
                .map_err(db)?;
            let rows = rows
                .into_iter()
                .map(|(id, seller, seller_name, item, qty, rarity, price, exp)| {
                    Ok(ListingRow {
                        id: id as u64,
                        seller: char_id(seller)?,
                        seller_name,
                        item,
                        qty,
                        rarity,
                        price: price as u64,
                        expires_at: exp as u64,
                    })
                })
                .collect::<Result<Vec<_>, RepoError>>()?;
            Ok((rows, total))
        })
        .await
    }

    /// The seller takes a listing back: its goods come by letter.
    pub async fn cancel_listing(&self, me: CharacterId, id: u64, now: u64) -> Result<(), RepoError> {
        self.run(move |c| {
            let tx = c.transaction().map_err(db)?;
            let row: Option<(i64, String, u32)> = tx
                .query_row(
                    "SELECT escrow_id, item, qty FROM market WHERE id = ?1 AND seller = ?2",
                    params![id as i64, me.get()],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .optional()
                .map_err(db)?;
            let (escrow, item, qty) = row.ok_or(refused(SocialRefusal::Changed))?;
            tx.execute("DELETE FROM market WHERE id = ?1", params![id as i64])
                .map_err(db)?;
            insert_mail(
                &tx,
                me,
                "",
                "returned",
                &item,
                &qty.to_string(),
                Some(escrow as u64),
                now,
            )?;
            tx.commit().map_err(db)?;
            Ok(())
        })
        .await
    }

    /// Listings past their time go back to their sellers by letter.
    pub async fn expire_listings(&self, now: u64) -> Result<Vec<CharacterId>, RepoError> {
        self.run(move |c| {
            let tx = c.transaction().map_err(db)?;
            let rows: Vec<(i64, i64, i64, String, u32)> = tx
                .prepare("SELECT id, seller, escrow_id, item, qty FROM market WHERE expires_at <= ?1")
                .map_err(db)?
                .query_map(params![now as i64], |r| {
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
                })
                .map_err(db)?
                .collect::<Result<_, _>>()
                .map_err(db)?;
            let mut told = Vec::new();
            for (id, seller, escrow, item, qty) in rows {
                let seller = char_id(seller)?;
                tx.execute("DELETE FROM market WHERE id = ?1", params![id])
                    .map_err(db)?;
                insert_mail(
                    &tx,
                    seller,
                    "",
                    "expired",
                    &item,
                    &qty.to_string(),
                    Some(escrow as u64),
                    now,
                )?;
                told.push(seller);
            }
            tx.commit().map_err(db)?;
            Ok(told)
        })
        .await
    }

    pub async fn guild_of(&self, me: CharacterId) -> Result<Option<GuildRow>, RepoError> {
        self.run(move |c| {
            let Some((guild, _)) = guild_id_of(c, me)? else {
                return Ok(None);
            };
            guild_row(c, guild)
        })
        .await
    }

    pub async fn guild(&self, id: u64) -> Result<Option<GuildRow>, RepoError> {
        self.run(move |c| guild_row(c, id)).await
    }

    /// `who` joins `guild` as a member.
    pub async fn join_guild(
        &self,
        guild: u64,
        who: CharacterId,
        max: u16,
        now: u64,
    ) -> Result<(), RepoError> {
        self.run(move |c| {
            let tx = c.transaction().map_err(db)?;
            if guild_id_of(&tx, who)?.is_some() {
                return Err(refused(SocialRefusal::Already));
            }
            let n: i64 = tx
                .query_row(
                    "SELECT COUNT(*) FROM guild_members WHERE guild_id = ?1",
                    params![guild as i64],
                    |r| r.get(0),
                )
                .map_err(db)?;
            if n == 0 {
                return Err(RepoError::NotFound);
            }
            if n >= i64::from(max) {
                return Err(refused(SocialRefusal::Full));
            }
            tx.execute(
                "INSERT INTO guild_members (character_id, guild_id, rank, joined_at) VALUES (?1, ?2, 2, ?3)",
                params![who.get(), guild as i64, now as i64],
            )
            .map_err(db)?;
            tx.commit().map_err(db)?;
            Ok(())
        })
        .await
    }

    /// `actor` changes `target`'s rank or (`rank: None`) removes them. A
    /// leader may do anything to others; an officer only removes members.
    /// Making someone leader hands the lead over.
    pub async fn guild_act(
        &self,
        actor: CharacterId,
        target: CharacterId,
        rank: Option<u8>,
    ) -> Result<u64, RepoError> {
        self.run(move |c| {
            let tx = c.transaction().map_err(db)?;
            let (guild, mine) = guild_id_of(&tx, actor)?.ok_or(RepoError::NotFound)?;
            let (theirs_guild, theirs) = guild_id_of(&tx, target)?.ok_or(RepoError::NotFound)?;
            if theirs_guild != guild || actor == target {
                return Err(RepoError::NotFound);
            }
            let allowed = match rank {
                None => mine < theirs && mine <= RANK_OFFICER,
                Some(_) => mine == RANK_LEADER,
            };
            if !allowed {
                return Err(refused(SocialRefusal::NotAllowed));
            }
            match rank {
                None => {
                    tx.execute(
                        "DELETE FROM guild_members WHERE character_id = ?1",
                        params![target.get()],
                    )
                    .map_err(db)?;
                }
                Some(RANK_LEADER) => {
                    tx.execute(
                        "UPDATE guild_members SET rank = 0 WHERE character_id = ?1",
                        params![target.get()],
                    )
                    .map_err(db)?;
                    tx.execute(
                        "UPDATE guild_members SET rank = 1 WHERE character_id = ?1",
                        params![actor.get()],
                    )
                    .map_err(db)?;
                }
                Some(r) => {
                    tx.execute(
                        "UPDATE guild_members SET rank = ?1 WHERE character_id = ?2",
                        params![r.clamp(RANK_OFFICER, RANK_MEMBER), target.get()],
                    )
                    .map_err(db)?;
                }
            }
            tx.commit().map_err(db)?;
            Ok(guild)
        })
        .await
    }

    /// `me` leaves their guild. A leaving leader hands the lead to the
    /// oldest officer (else the oldest member); the last one out ends the
    /// guild. Returns the guild and whether it still exists.
    pub async fn leave_guild(&self, me: CharacterId) -> Result<(u64, bool), RepoError> {
        self.run(move |c| {
            let tx = c.transaction().map_err(db)?;
            let (guild, rank) = guild_id_of(&tx, me)?.ok_or(RepoError::NotFound)?;
            tx.execute("DELETE FROM guild_members WHERE character_id = ?1", params![me.get()])
                .map_err(db)?;
            let next: Option<i64> = tx
                .query_row(
                    "SELECT character_id FROM guild_members WHERE guild_id = ?1 ORDER BY rank, joined_at LIMIT 1",
                    params![guild as i64],
                    |r| r.get(0),
                )
                .optional()
                .map_err(db)?;
            let alive = match next {
                None => {
                    tx.execute("DELETE FROM guilds WHERE id = ?1", params![guild as i64])
                        .map_err(db)?;
                    false
                }
                Some(n) => {
                    if rank == RANK_LEADER {
                        tx.execute("UPDATE guild_members SET rank = 0 WHERE character_id = ?1", params![n])
                            .map_err(db)?;
                    }
                    true
                }
            };
            tx.commit().map_err(db)?;
            Ok((guild, alive))
        })
        .await
    }

    /// The biggest bounties: name and copper.
    pub async fn bounties(&self, limit: u32) -> Result<Vec<(CharacterName, u64)>, RepoError> {
        self.run(move |c| {
            let rows: Vec<(String, i64)> = c
                .prepare(
                    "SELECT c.name, b.coins FROM bounties b JOIN characters c ON c.id = b.target
                     WHERE c.deleted_at IS NULL ORDER BY b.coins DESC, b.placed_at LIMIT ?1",
                )
                .map_err(db)?
                .query_map(params![limit], |r| Ok((r.get(0)?, r.get(1)?)))
                .map_err(db)?
                .collect::<Result<_, _>>()
                .map_err(db)?;
            rows.into_iter()
                .map(|(n, c)| Ok((name_of(n)?, c as u64)))
                .collect()
        })
        .await
    }

    /// `killer` defeated `target`: the bounty on them goes to the killer by
    /// letter. Returns the copper paid.
    pub async fn claim_bounty(
        &self,
        target: CharacterId,
        killer: CharacterId,
        now: u64,
    ) -> Result<Option<u64>, RepoError> {
        self.run(move |c| {
            let tx = c.transaction().map_err(db)?;
            if target == killer {
                return Ok(None);
            }
            let amount: Option<i64> = tx
                .query_row(
                    "SELECT coins FROM bounties WHERE target = ?1",
                    params![target.get()],
                    |r| r.get(0),
                )
                .optional()
                .map_err(db)?;
            let Some(amount) = amount.map(|a| a as u64).filter(|a| *a > 0) else {
                return Ok(None);
            };
            tx.execute("DELETE FROM bounties WHERE target = ?1", params![target.get()])
                .map_err(db)?;
            let name = by_id(&tx, target)?
                .map(|s| s.name.to_string())
                .unwrap_or_default();
            let escrow = hold(&tx, None, killer, &coins(amount), &[], now)?;
            insert_mail(&tx, killer, "", "bounty", &name, &amount.to_string(), escrow, now)?;
            tx.commit().map_err(db)?;
            Ok(Some(amount))
        })
        .await
    }

    /// `me`'s mentor and apprentices.
    pub async fn mentoring(&self, me: CharacterId) -> Result<(Option<Someone>, Vec<Someone>), RepoError> {
        self.run(move |c| {
            let mentor: Option<i64> = c
                .query_row(
                    "SELECT mentor FROM mentors WHERE apprentice = ?1",
                    params![me.get()],
                    |r| r.get(0),
                )
                .optional()
                .map_err(db)?;
            let mentor = match mentor {
                Some(m) => by_id(c, char_id(m)?)?,
                None => None,
            };
            let ids: Vec<i64> = c
                .prepare_cached("SELECT apprentice FROM mentors WHERE mentor = ?1")
                .map_err(db)?
                .query_map(params![me.get()], |r| r.get(0))
                .map_err(db)?
                .collect::<Result<_, _>>()
                .map_err(db)?;
            let mut apprentices = Vec::new();
            for id in ids {
                if let Some(s) = by_id(c, char_id(id)?)? {
                    apprentices.push(s);
                }
            }
            Ok((mentor, apprentices))
        })
        .await
    }

    pub async fn add_apprentice(
        &self,
        mentor: CharacterId,
        apprentice: CharacterId,
        level: u8,
        now: u64,
    ) -> Result<(), RepoError> {
        self.run(move |c| {
            let n = c
                .execute(
                    "INSERT OR IGNORE INTO mentors (apprentice, mentor, since, level) VALUES (?1, ?2, ?3, ?4)",
                    params![apprentice.get(), mentor.get(), now as i64, level],
                )
                .map_err(db)?;
            if n == 0 {
                return Err(refused(SocialRefusal::Already));
            }
            Ok(())
        })
        .await
    }

    /// Ends the apprenticeship `who` is in, as mentor of `other` or as
    /// apprentice.
    pub async fn end_mentoring(&self, who: CharacterId, other: CharacterId) -> Result<(), RepoError> {
        self.run(move |c| {
            c.execute(
                "DELETE FROM mentors WHERE (apprentice = ?1 AND mentor = ?2) OR (apprentice = ?2 AND mentor = ?1)",
                params![who.get(), other.get()],
            )
            .map_err(db)?;
            Ok(())
        })
        .await
    }

    /// The apprentice is at `level` now: the mentor is paid for each new
    /// level by letter; at `graduate` the apprenticeship ends. Returns the
    /// mentor, the copper paid and whether it ended.
    pub async fn apprentice_level(
        &self,
        apprentice: CharacterId,
        level: u8,
        graduate: u8,
        per_level: u64,
        now: u64,
    ) -> Result<Option<(CharacterId, u64, bool)>, RepoError> {
        self.run(move |c| {
            let tx = c.transaction().map_err(db)?;
            let row: Option<(i64, u8)> = tx
                .query_row(
                    "SELECT mentor, level FROM mentors WHERE apprentice = ?1",
                    params![apprentice.get()],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()
                .map_err(db)?;
            let Some((mentor, was)) = row else {
                return Ok(None);
            };
            if level <= was {
                return Ok(None);
            }
            let mentor = char_id(mentor)?;
            let top = level.min(graduate.max(was));
            let gained = u64::from(top.saturating_sub(was));
            let pay = gained.saturating_mul(per_level);
            let done = level >= graduate;
            if done {
                tx.execute(
                    "DELETE FROM mentors WHERE apprentice = ?1",
                    params![apprentice.get()],
                )
                .map_err(db)?;
            } else {
                tx.execute(
                    "UPDATE mentors SET level = ?1 WHERE apprentice = ?2",
                    params![level, apprentice.get()],
                )
                .map_err(db)?;
            }
            if pay > 0 {
                let name = by_id(&tx, apprentice)?
                    .map(|s| s.name.to_string())
                    .unwrap_or_default();
                coin_source(&tx, "mentor", pay, now)?;
                let escrow = hold(&tx, None, mentor, &coins(pay), &[], now)?;
                insert_mail(&tx, mentor, "", "mentor", &name, &level.to_string(), escrow, now)?;
            }
            tx.commit().map_err(db)?;
            Ok(Some((mentor, pay, done)))
        })
        .await
    }

    /// Who may visit the character's home, as stored (0: nobody).
    pub async fn home_visits(&self, me: CharacterId) -> Result<u8, RepoError> {
        self.run(move |c| {
            let n: i64 = c
                .prepare_cached("SELECT home_visits FROM characters WHERE id = ?1")
                .map_err(db)?
                .query_row(params![me.get()], |r| r.get(0))
                .optional()
                .map_err(db)?
                .unwrap_or(0);
            Ok(u8::try_from(n).unwrap_or(0))
        })
        .await
    }

    pub async fn set_home_visits(&self, me: CharacterId, rule: u8) -> Result<(), RepoError> {
        self.run(move |c| {
            c.execute(
                "UPDATE characters SET home_visits = ?2 WHERE id = ?1",
                params![me.get(), i64::from(rule)],
            )
            .map_err(db)?;
            Ok(())
        })
        .await
    }

    pub async fn spouse_of(&self, me: CharacterId) -> Result<Option<Someone>, RepoError> {
        self.run(move |c| match spouse(c, me)? {
            Some(s) => by_id(c, s),
            None => Ok(None),
        })
        .await
    }

    pub async fn divorce(&self, me: CharacterId) -> Result<Option<CharacterId>, RepoError> {
        self.run(move |c| {
            let tx = c.transaction().map_err(db)?;
            let other = spouse(&tx, me)?;
            if let Some(o) = other {
                tx.execute(
                    "DELETE FROM spouses WHERE character_id IN (?1, ?2)",
                    params![me.get(), o.get()],
                )
                .map_err(db)?;
            }
            tx.commit().map_err(db)?;
            Ok(other)
        })
        .await
    }
}

fn guild_row(c: &rusqlite::Connection, guild: u64) -> Result<Option<GuildRow>, RepoError> {
    let head: Option<(String, String)> = c
        .query_row(
            "SELECT name, tag FROM guilds WHERE id = ?1",
            params![guild as i64],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(db)?;
    let Some((name, tag)) = head else {
        return Ok(None);
    };
    let rows: Vec<(i64, u8)> = c
        .prepare_cached("SELECT character_id, rank FROM guild_members WHERE guild_id = ?1")
        .map_err(db)?
        .query_map(params![guild as i64], |r| Ok((r.get(0)?, r.get(1)?)))
        .map_err(db)?
        .collect::<Result<_, _>>()
        .map_err(db)?;
    let mut members = Vec::new();
    for (id, rank) in rows {
        if let Some(s) = by_id(c, char_id(id)?)? {
            members.push(MemberRow {
                id: s.id,
                name: s.name,
                rank,
                level: s.level,
            });
        }
    }
    members.sort_by(|a, b| {
        a.rank
            .cmp(&b.rank)
            .then_with(|| a.name.as_str().cmp(b.name.as_str()))
    });
    Ok(Some(GuildRow {
        id: guild,
        name,
        tag,
        members,
    }))
}

/// One method per query, delegated to the backend.
macro_rules! delegate {
    ($( $(#[$m:meta])* fn $name:ident($($arg:ident: $ty:ty),*) -> $ret:ty; )*) => {
        impl Repository {
            $(
                $(#[$m])*
                pub async fn $name(&self, $($arg: $ty),*) -> Result<$ret, RepoError> {
                    match self {
                        Repository::Sqlite(r) => r.$name($($arg),*).await,
                    }
                }
            )*
        }
    };
}

delegate! {
    /// A live character by name (any case).
    fn character_named(name: CharacterName) -> Option<Someone>;
    fn character_by_id(id: CharacterId) -> Option<Someone>;
    /// `me`'s friends, by name.
    fn friends(me: CharacterId) -> Vec<Someone>;
    /// Characters that list `me` as a friend (told when `me` comes online).
    fn fans(me: CharacterId) -> Vec<CharacterId>;
    /// `NotFound`: no such character (or `me`); `Refused(Full | Already)`.
    fn add_friend(me: CharacterId, name: CharacterName, max: u16, now: u64) -> Someone;
    fn remove_friend(me: CharacterId, friend: CharacterId) -> ();
    /// A deposit and what it is for, with the sender's sheet, in one
    /// transaction; any error writes nothing.
    fn commit_post(save: CharacterSave, post: Post, parcel: EscrowParcel, now: u64) -> Posted;
    fn mail_for(me: CharacterId) -> Vec<MailRow>;
    fn unread_mail(me: CharacterId) -> u32;
    fn mark_read(me: CharacterId, id: u64) -> ();
    fn delete_mail(me: CharacterId, id: u64) -> ();
    fn take_mail(me: CharacterId, id: u64) -> Option<EscrowParcel>;
    fn mail_back(me: CharacterId, parcel: EscrowParcel, now: u64) -> u64;
    fn server_mail(to: CharacterId, kind: String, subject: String, body: String, coins: u64, now: u64) -> u64;
    fn listings(item: Option<String>, seller: Option<CharacterId>, offset: u32, limit: u32, now: u64) -> (Vec<ListingRow>, u32);
    fn cancel_listing(me: CharacterId, id: u64, now: u64) -> ();
    fn expire_listings(now: u64) -> Vec<CharacterId>;
    fn guild_of(me: CharacterId) -> Option<GuildRow>;
    fn guild(id: u64) -> Option<GuildRow>;
    fn join_guild(guild: u64, who: CharacterId, max: u16, now: u64) -> ();
    fn guild_act(actor: CharacterId, target: CharacterId, rank: Option<u8>) -> u64;
    fn leave_guild(me: CharacterId) -> (u64, bool);
    fn bounties(limit: u32) -> Vec<(CharacterName, u64)>;
    fn claim_bounty(target: CharacterId, killer: CharacterId, now: u64) -> Option<u64>;
    fn mentoring(me: CharacterId) -> (Option<Someone>, Vec<Someone>);
    fn add_apprentice(mentor: CharacterId, apprentice: CharacterId, level: u8, now: u64) -> ();
    fn end_mentoring(who: CharacterId, other: CharacterId) -> ();
    fn apprentice_level(apprentice: CharacterId, level: u8, graduate: u8, per_level: u64, now: u64) -> Option<(CharacterId, u64, bool)>;
    fn spouse_of(me: CharacterId) -> Option<Someone>;
    fn divorce(me: CharacterId) -> Option<CharacterId>;
    /// Who may visit `me`'s home, as stored (0: nobody).
    fn home_visits(me: CharacterId) -> u8;
    fn set_home_visits(me: CharacterId, rule: u8) -> ();
}
