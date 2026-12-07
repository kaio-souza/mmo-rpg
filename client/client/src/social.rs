//! What the HUD shows of a piece with identity (rarity, artisan, power;
//!) and of the group, invites and trade (phase 9).

use crate::graphics::Graphics;
use crate::text::Texts;
use base::{Arg, Fixed, TextRef};
use client_state::WorldState;
use client_ui::{PartyMember, PartyModel, TradeLine, TradeModel, UiText};
use protocol::InstanceInfo;

/// The tooltip lines of one piece: wear, what its rarity adds, who made
/// it (and their mastery) and the power it carries.
pub fn piece_lines(
    state: &WorldState,
    texts: &Texts,
    ui: &UiText,
    p: &InstanceInfo,
    item: base::ItemId,
) -> Vec<String> {
    let mut lines = Vec::new();
    let def = state.item(item);
    let (cur, max) = p.durability;
    if max > 0 {
        lines.push(ui.t_args(
            "ui.item.durability",
            &[Arg::Int(i64::from(cur)), Arg::Int(i64::from(max))],
        ));
    }
    if p.power_permille > 0 {
        let key = if def.is_some_and(|d| d.weapon.is_some()) {
            "ui.item.rarity_damage"
        } else {
            "ui.item.rarity_defense"
        };
        lines.push(ui.t_args(key, &[percent(i64::from(p.power_permille) * 100)]));
    }
    if let Some(c) = &p.crafter {
        if p.mastery > 0 {
            lines.push(ui.t_args(
                "ui.item.crafter_master",
                &[Arg::Str(c.to_string()), percent(i64::from(p.mastery) * 10)],
            ));
        } else {
            lines.push(ui.t_args("ui.item.crafter", &[Arg::Str(c.to_string())]));
        }
    }
    match p.power {
        Some(base::ItemPower::Technique(t)) => {
            let name = state
                .technique_info(t)
                .map_or_else(|| format!("#{}", t.get()), |i| texts.show(&TextRef::new(i.name)));
            lines.push(ui.t_args("ui.item.power_technique", &[Arg::Str(name)]));
        }
        Some(base::ItemPower::Attribute(a, v)) => {
            let label = ui.t(&format!("ui.attr.{}", format!("{a:?}").to_lowercase()));
            lines.push(ui.t_args(
                "ui.item.power_attribute",
                &[Arg::Int(i64::from(v)), Arg::Str(label)],
            ));
        }
        None => {}
    }
    lines
}

/// A percentage from thousandths of a percent (`10`, `0.01`).
fn percent(millis: i64) -> Arg {
    Arg::Fixed(Fixed::from_millis(millis.clamp(0, i64::from(i32::MAX)) as i32))
}

/// The group panel, when the character is in one.
pub fn party(state: &WorldState, texts: &Texts) -> Option<PartyModel> {
    let g = state.party()?;
    let me = state.me().map(|m| m.id);
    Some(PartyModel {
        members: g
            .members
            .iter()
            .map(|m| PartyMember {
                id: *m,
                name: crate::interface::entity_name(state, texts, *m),
                leader: *m == g.leader,
                me: Some(*m) == me,
                health: state.entity(*m).map(|e| e.health),
            })
            .collect(),
        i_lead: me == Some(g.leader),
        loot: match g.loot {
            protocol::LootRule::FreeForAll => 0,
            protocol::LootRule::RoundRobin => 1,
            protocol::LootRule::Leader => 2,
        },
    })
}

/// The gestures the player can make, named in their language, with their
/// picture when they have one.
pub fn emotes(
    state: &WorldState,
    texts: &Texts,
    gfx: &crate::graphics::Graphics,
) -> Vec<client_ui::EmoteEntry> {
    state
        .emotes()
        .map(|(id, n)| client_ui::EmoteEntry {
            id,
            name: texts.show(&TextRef::new(n)),
            icon: state.emote_icon(id).and_then(|i| gfx.icon_uv(Some(i), "")),
        })
        .collect()
}

/// The newest invite or trade request, written out for its panel.
pub fn invite(state: &WorldState, texts: &Texts, ui: &UiText) -> Option<String> {
    let (from, kind) = state.invite()?;
    // The trade window already asks about its own request.
    if kind == protocol::InviteKind::Trade && state.trade().is_some_and(|t| t.with == from) {
        return None;
    }
    let key = match kind {
        protocol::InviteKind::Party => "ui.social.invite_party",
        protocol::InviteKind::Trade => "ui.social.invite_trade",
    };
    Some(ui.t_args(
        key,
        &[Arg::Str(crate::interface::entity_name(state, texts, from))],
    ))
}

/// The trade window: both offers with every piece's details.
pub fn trade(state: &WorldState, texts: &Texts, ui: &UiText, gfx: &Graphics) -> Option<TradeModel> {
    let t = state.trade()?;
    let line = |item: base::ItemId, slot: u16, (qty, max): (u32, u32), piece: Option<&InstanceInfo>| {
        let def = state.item(item);
        let mut details: Vec<String> = def
            .map(|d| texts.show(&TextRef::new(d.description)))
            .filter(|d| !d.is_empty())
            .into_iter()
            .collect();
        if let Some(p) = piece {
            details.extend(piece_lines(state, texts, ui, p, item));
        }
        TradeLine {
            slot,
            qty,
            max,
            name: def.map_or_else(
                || format!("#{}", item.get()),
                |d| texts.show(&TextRef::new(d.name)),
            ),
            icon: gfx.icon_uv(def.and_then(|d| state.icon_name(d.icon)), "generic_item"),
            rarity: piece.map_or_else(|| def.map_or(base::Rarity::Common, |d| d.rarity), |p| p.rarity),
            details,
        }
    };
    let mine = t
        .mine
        .iter()
        .filter_map(|(slot, qty)| {
            let held = state.inventory()?.slots.get(usize::from(*slot))?.as_ref()?;
            let piece = state.instances().iter().find(|i| i.slot == *slot);
            Some(line(held.item, *slot, (*qty, held.qty.max(1)), piece))
        })
        .collect();
    let theirs = t
        .theirs
        .iter()
        .enumerate()
        .map(|(i, (item, qty))| {
            line(
                *item,
                i as u16,
                (*qty, 0),
                t.theirs_pieces.get(i).and_then(Option::as_ref),
            )
        })
        .collect();
    Some(TradeModel {
        with: crate::interface::entity_name(state, texts, t.with),
        open: t.open,
        asked: !t.open && state.has_invite(t.with, protocol::InviteKind::Trade),
        mine,
        mine_coins: t.mine_coins,
        theirs,
        theirs_coins: t.theirs_coins,
        mine_confirmed: t.mine_confirmed,
        theirs_confirmed: t.theirs_confirmed,
    })
}

/// Seconds as a short age or time left ("5 min", "3 h", "2 d").
fn span(ui: &UiText, secs: u64) -> String {
    let (key, n) = if secs < 3600 {
        ("ui.social.minutes", (secs / 60).max(1))
    } else if secs < 86_400 {
        ("ui.social.hours", secs / 3600)
    } else {
        ("ui.social.days", secs / 86_400)
    };
    ui.t_args(key, &[Arg::Int(i64::try_from(n).unwrap_or(i64::MAX))])
}

fn person(p: &protocol::Person) -> client_ui::PersonModel {
    client_ui::PersonModel {
        name: p.name.to_string(),
        level: p.level,
        online: p.online,
    }
}

/// The social window, once the server sent it.
pub fn social_model(state: &WorldState, texts: &Texts) -> Option<client_ui::SocialModel> {
    let v = state.social()?;
    let r = &v.rules;
    Some(client_ui::SocialModel {
        friends: v.friends.iter().map(person).collect(),
        max_friends: v.max_friends,
        guild: v.guild.as_ref().map(|g| client_ui::GuildModel {
            name: g.name.to_string(),
            tag: g.tag.to_string(),
            rank: g.rank,
            members: g.members.iter().map(|(p, r)| (person(p), *r)).collect(),
            max_members: g.max_members,
        }),
        mentor: v.mentor.as_ref().map(person),
        apprentices: v.apprentices.iter().map(person).collect(),
        spouse: v.spouse.as_ref().map(person),
        unread_mail: v.unread_mail,
        bounties: v.bounties.iter().map(|(n, c)| (n.to_string(), *c)).collect(),
        rules: client_ui::SocialRulesModel {
            mail: r.mail,
            postage: r.postage,
            per_attachment: r.per_attachment,
            max_attachments: r.max_attachments,
            mail_level: r.mail_level,
            market: r.market,
            market_level: r.market_level,
            listing_cost: r.listing_cost,
            fee_permille: r.market_fee_permille,
            guilds: r.guilds,
            found_cost: r.found_cost,
            found_level: r.found_level,
            bounties: r.bounties,
            bounty_min: r.bounty_min,
            mentoring: r.mentoring,
            marriage: r.marriage,
            marriage_cost: r.marriage_cost,
        },
        home_visits: v.home_visits.map(protocol::HomeVisits::code),
        rankings: v
            .rankings
            .iter()
            .map(|(id, name)| (id.to_string(), texts.show(&base::TextRef::new(*name))))
            .collect(),
        goals: v.goals,
        me: match state.me().map(|e| &e.name) {
            Some(protocol::EntityName::Player(n)) => n.to_string(),
            _ => String::new(),
        },
    })
}

fn goods(
    state: &WorldState,
    texts: &Texts,
    gfx: &Graphics,
    item: base::ItemId,
    qty: u32,
    rarity: Option<base::Rarity>,
) -> client_ui::GoodsModel {
    let def = state.item(item);
    client_ui::GoodsModel {
        name: def.map_or_else(
            || format!("#{}", item.get()),
            |d| texts.show(&TextRef::new(d.name)),
        ),
        icon: gfx.icon_uv(def.and_then(|d| state.icon_name(d.icon)), "generic_item"),
        qty,
        rarity: rarity.unwrap_or_else(|| def.map_or(base::Rarity::Common, |d| d.rarity)),
    }
}

/// The name of the item a market letter is about.
fn item_named(state: &WorldState, texts: &Texts, id: Option<base::ItemId>) -> String {
    id.and_then(|i| state.item(i))
        .map_or_else(String::new, |d| texts.show(&TextRef::new(d.name)))
}

/// The letters, written out in the player's language.
pub fn mail_models(
    state: &WorldState,
    texts: &Texts,
    ui: &UiText,
    gfx: &Graphics,
) -> Vec<client_ui::MailModel> {
    use protocol::MailKind as K;
    state
        .mail()
        .iter()
        .map(|l| {
            let qty = l.body.parse::<i64>().unwrap_or(0);
            let (title, body) = match l.kind {
                K::Letter => (
                    if l.subject.is_empty() {
                        ui.t("ui.mail.no_subject")
                    } else {
                        l.subject.clone()
                    },
                    l.body.clone(),
                ),
                kind => {
                    let key = match kind {
                        K::Sold => "ui.mail.sold",
                        K::Bought => "ui.mail.bought",
                        K::Returned => "ui.mail.returned",
                        K::Expired => "ui.mail.expired",
                        K::Bounty => "ui.mail.bounty",
                        _ => "ui.mail.mentor",
                    };
                    // The market names an item; bounties and mentors a character.
                    let subject = match kind {
                        K::Bounty | K::Mentor => l.subject.clone(),
                        _ => item_named(state, texts, l.item),
                    };
                    (
                        ui.t_args(
                            &format!("{key}_title"),
                            &[Arg::Str(subject.clone()), Arg::Int(qty)],
                        ),
                        ui.t_args(key, &[Arg::Str(subject), Arg::Int(qty)]),
                    )
                }
            };
            let mut goods_list: Vec<client_ui::GoodsModel> = l
                .stacks
                .iter()
                .map(|(i, q)| goods(state, texts, gfx, *i, *q, None))
                .collect();
            goods_list.extend(
                l.pieces
                    .iter()
                    .map(|(i, r)| goods(state, texts, gfx, *i, 1, Some(*r))),
            );
            client_ui::MailModel {
                id: l.id,
                from: l
                    .from
                    .as_ref()
                    .map_or_else(|| ui.t("ui.mail.server"), |n| n.to_string()),
                title,
                body,
                coins: l.coins,
                goods: goods_list,
                read: l.read,
                age: span(ui, l.age_secs),
            }
        })
        .collect()
}

pub fn market_model(
    state: &WorldState,
    texts: &Texts,
    ui: &UiText,
    gfx: &Graphics,
) -> Option<client_ui::MarketModel> {
    let v = state.market()?;
    Some(client_ui::MarketModel {
        rows: v
            .listings
            .iter()
            .map(|l| client_ui::ListingModel {
                id: l.id,
                seller: l.seller.to_string(),
                goods: goods(state, texts, gfx, l.item, l.qty, Some(l.rarity)),
                price: l.price,
                mine: l.mine,
                expires: span(ui, l.expires_in_secs),
            })
            .collect(),
        page: v.page,
        pages: v.total.div_ceil(v.per_page.max(1)),
        total: v.total,
    })
}

/// The oldest guild, mentor or marriage question, written out.
pub fn ask(state: &WorldState, ui: &UiText) -> Option<String> {
    let (kind, from, what) = state.ask()?;
    let key = match kind {
        protocol::AskKind::Guild => "ui.social.ask_guild",
        protocol::AskKind::Mentor => "ui.social.ask_mentor",
        protocol::AskKind::Marriage => "ui.social.ask_marriage",
    };
    let mut args = vec![Arg::Str(from.to_string())];
    if *kind == protocol::AskKind::Guild {
        args.push(Arg::Str(what.clone()));
    }
    Some(ui.t_args(key, &args))
}

/// The chat channels the player may speak in now.
pub fn chat_channels(state: &WorldState, ui: &UiText) -> Vec<(u8, String)> {
    let mut out = vec![(0, ui.t("ui.chat.channel_local"))];
    if state.party().is_some() {
        out.push((1, ui.t("ui.chat.channel_party")));
    }
    let rules = state.social().map(|v| &v.rules);
    if rules.is_some_and(|r| r.global_chat) {
        out.push((2, ui.t("ui.chat.channel_global")));
    }
    if rules.is_some_and(|r| r.trade_chat) {
        out.push((3, ui.t("ui.chat.channel_trade")));
    }
    if state.social().is_some_and(|v| v.guild.is_some()) {
        out.push((4, ui.t("ui.chat.channel_guild")));
    }
    out
}

/// What the player menu offers beyond the zone.
pub fn social_support(state: &WorldState) -> (bool, bool, bool) {
    let Some(v) = state.social() else {
        return (false, false, false);
    };
    let level = state.stats().map_or(0, |s| s.level);
    (
        v.guild.as_ref().is_some_and(|g| g.rank <= 1),
        v.rules.mentoring && level >= v.rules.mentor_level,
        v.rules.marriage && v.spouse.is_none(),
    )
}
