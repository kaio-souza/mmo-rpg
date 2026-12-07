//! What players do together beyond the screen, all with the mouse: the
//! social window (friends, guild, relations, bounties), the mailbox and
//! the market. Every action goes to the server, which checks it.

use super::*;
use crate::ui::SocialAct;

const FRIEND_FIELD: u32 = 400;
const GUILD_NAME_FIELD: u32 = 401;
const GUILD_TAG_FIELD: u32 = 402;
const INVITE_FIELD: u32 = 403;
const RELATION_FIELD: u32 = 404;
const BOUNTY_NAME_FIELD: u32 = 405;
const BOUNTY_COINS_FIELD: u32 = 406;
const MAIL_TO_FIELD: u32 = 410;
const MAIL_SUBJECT_FIELD: u32 = 411;
const MAIL_BODY_FIELD: u32 = 412;
const MAIL_COINS_FIELD: u32 = 413;
const MARKET_SEARCH_FIELD: u32 = 420;
const MARKET_QTY_FIELD: u32 = 421;
const MARKET_PRICE_FIELD: u32 = 422;

/// A friend, member or relation.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PersonModel {
    pub name: String,
    pub level: u8,
    pub online: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GuildModel {
    pub name: String,
    pub tag: String,
    /// The player's rank: 0 leader, 1 officer, 2 member.
    pub rank: u8,
    pub members: Vec<(PersonModel, u8)>,
    pub max_members: u16,
}

/// Costs and switches of `social/rules.ron`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SocialRulesModel {
    pub mail: bool,
    pub postage: u64,
    pub per_attachment: u64,
    pub max_attachments: u8,
    /// Level to send letters; the Mail button waits for it (or a letter).
    pub mail_level: u8,
    pub market: bool,
    /// Level to use the market; its button waits for it.
    pub market_level: u8,
    pub listing_cost: u64,
    pub fee_permille: u32,
    pub guilds: bool,
    pub found_cost: u64,
    pub found_level: u8,
    pub bounties: bool,
    pub bounty_min: u64,
    pub mentoring: bool,
    pub marriage: bool,
    pub marriage_cost: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SocialModel {
    pub friends: Vec<PersonModel>,
    pub max_friends: u16,
    pub guild: Option<GuildModel>,
    pub mentor: Option<PersonModel>,
    pub apprentices: Vec<PersonModel>,
    pub spouse: Option<PersonModel>,
    pub unread_mail: u32,
    pub bounties: Vec<(String, u64)>,
    pub rules: SocialRulesModel,
    /// Who may visit the player's home (0 nobody, 1 friends, 2 group,
    /// 3 guild, 4 everyone); `None`: the game has no homes.
    pub home_visits: Option<u8>,
    /// The game's rankings: id and translated name.
    pub rankings: Vec<(String, String)>,
    /// The game has server goals.
    pub goals: bool,
    /// The player's own name (no "Visit" beside it).
    pub me: String,
}

/// The text key of a home visit rule.
fn visits_key(rule: u8) -> &'static str {
    match rule {
        1 => "ui.home.visits_friends",
        2 => "ui.home.visits_group",
        3 => "ui.home.visits_guild",
        4 => "ui.home.visits_everyone",
        _ => "ui.home.visits_private",
    }
}

/// A stack or piece in a letter or on the market.
#[derive(Clone, Debug, PartialEq)]
pub struct GoodsModel {
    pub name: String,
    pub icon: Option<[f32; 4]>,
    pub qty: u32,
    pub rarity: base::Rarity,
}

/// One letter, already written out.
#[derive(Clone, Debug, PartialEq)]
pub struct MailModel {
    pub id: u64,
    pub from: String,
    pub title: String,
    pub body: String,
    pub coins: u64,
    pub goods: Vec<GoodsModel>,
    pub read: bool,
    pub age: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ListingModel {
    pub id: u64,
    pub seller: String,
    pub goods: GoodsModel,
    pub price: u64,
    pub mine: bool,
    pub expires: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MarketModel {
    pub rows: Vec<ListingModel>,
    pub page: u32,
    pub pages: u32,
    pub total: u32,
}

/// What the three windows keep between frames.
#[derive(Clone, Debug, Default)]
pub struct CommunityState {
    pub social: bool,
    pub mail: bool,
    pub market: bool,
    /// Social window tab: 0 friends, 1 guild, 2 relations, 3 bounties.
    pub tab: u8,
    pub friend: String,
    pub guild_name: String,
    pub guild_tag: String,
    pub invite: String,
    pub relation: String,
    pub bounty_name: String,
    pub bounty_coins: String,
    /// An action clicked once that a second click confirms.
    pub confirm: Option<String>,
    /// The open letter, or `None` with `compose` for a new one.
    pub letter: Option<u64>,
    pub compose: bool,
    pub to: String,
    pub subject: String,
    pub body: String,
    pub mail_coins: String,
    /// Backpack slots attached to the letter being written.
    pub attached: Vec<u16>,
    /// Market tab: 0 browse, 1 sell, 2 mine.
    pub market_tab: u8,
    pub search: String,
    pub page: u32,
    pub sell_slot: Option<u16>,
    pub sell_qty: String,
    pub sell_price: String,
    pub scroll: usize,
}

fn copper(f: &Frame<'_>, n: u64) -> String {
    f.tr_args(
        "ui.social.copper",
        &[Arg::Int(i64::try_from(n).unwrap_or(i64::MAX))],
    )
}

fn digits(s: &str) -> u64 {
    s.trim().parse().unwrap_or(0)
}

/// A row of tabs; returns the one clicked, if any.
fn tabs(f: &mut Frame<'_>, x: f32, y: f32, keys: &[&str], on: u8) -> (Option<u8>, f32) {
    let s = f.theme.sizes.clone();
    let pad = f.px(s.padding);
    let h = f.line_height(Role::Text, s.small) + pad / 2.0;
    let mut at = x;
    let mut hit = None;
    for (i, key) in keys.iter().enumerate() {
        let label = f.tr(key);
        let w = f.fonts.measure(Role::Text, f.px(s.small), &label) + pad * 1.5;
        let r = Rect::new(at, y, w, h);
        let hover = r.contains(f.input.mouse);
        let mine = u8::try_from(i).unwrap_or(0);
        f.panel(r, hover || mine == on);
        let c = f.theme.colors.clone();
        f.label_center(
            Role::Text,
            s.small,
            r,
            if mine == on { c.highlight } else { c.dim_text },
            &label,
        );
        if hover && f.input.clicked {
            hit = Some(mine);
        }
        at += w + pad / 4.0;
    }
    (hit, h)
}

/// A button that asks for a second click: `armed` names the action.
fn confirm_button(
    f: &mut Frame<'_>,
    r: Rect,
    label_key: &str,
    id: String,
    armed: &mut Option<String>,
) -> bool {
    let sure = armed.as_deref() == Some(id.as_str());
    let label = if sure {
        f.tr("ui.social.sure")
    } else {
        f.tr(label_key)
    };
    if f.button(r, &label) {
        if sure {
            *armed = None;
            return true;
        }
        *armed = Some(id);
    }
    false
}

/// A small dot, the online state, and the name with level.
fn person_line(f: &mut Frame<'_>, at: (f32, f32), w: f32, p: &PersonModel, extra: &str) {
    let s = f.theme.sizes.clone();
    let c = f.theme.colors.clone();
    let lh = f.line_height(Role::Text, s.small);
    let dot = f.px(7.0);
    let color = if p.online { c.highlight } else { c.dim_text };
    f.painter
        .rect(Rect::new(at.0, at.1 + (lh - dot) / 2.0, dot, dot), color);
    let mut text = f.tr_args(
        "ui.social.person",
        &[Arg::Str(p.name.clone()), Arg::Int(i64::from(p.level))],
    );
    if !extra.is_empty() {
        text = format!("{text} · {extra}");
    }
    f.label_fit(
        Role::Text,
        s.small,
        (at.0 + dot * 2.0, at.1),
        w - dot * 2.0,
        if p.online { c.text } else { c.dim_text },
        &text,
    );
}

/// A field with a label above it; returns whether Enter was pressed.
fn labeled_field(
    f: &mut Frame<'_>,
    id: u32,
    r: Rect,
    label_key: &str,
    value: &mut String,
    max: usize,
) -> bool {
    let s = f.theme.sizes.clone();
    let lh = f.line_height(Role::Text, s.small);
    let c = f.theme.colors.clone();
    let label = f.tr(label_key);
    f.label_fit(Role::Text, s.small, (r.x, r.y), r.w, c.dim_text, &label);
    f.field(id, Rect::new(r.x, r.y + lh, r.w, r.h - lh), value, false, max)
}

fn note(f: &mut Frame<'_>, at: (f32, f32), w: f32, text: &str) {
    let s = f.theme.sizes.clone();
    let c = f.theme.colors.clone();
    f.label_fit(Role::Text, s.small, at, w, c.dim_text, text);
}

/// Dim text over as many lines as it needs; returns the height used.
fn note_wrap(f: &mut Frame<'_>, at: (f32, f32), w: f32, text: &str) -> f32 {
    let s = f.theme.sizes.clone();
    let c = f.theme.colors.clone();
    let lh = f.line_height(Role::Text, s.small);
    let lines = f.fonts.wrap(Role::Text, f.px(s.small), text, w);
    for (i, line) in lines.iter().enumerate() {
        f.label(
            Role::Text,
            s.small,
            (at.0, at.1 + i as f32 * lh),
            c.dim_text,
            line,
        );
    }
    lh * lines.len().max(1) as f32
}

fn push(f: &mut Frame<'_>, act: SocialAct) {
    f.actions.push(UiAction::Social(act));
}

/// The social window: friends, guild, relations and bounties, with the
/// mailbox and the market one click away.
pub(super) fn social(f: &mut Frame<'_>, m: &HudModel, st: &mut CommunityState) -> bool {
    let s = f.theme.sizes.clone();
    let pad = f.px(s.padding);
    let w = f.px(520.0).min(f.input.screen.0 - 2.0 * pad);
    let h = f.px(460.0).min(f.input.screen.1 - 2.0 * pad);
    let r = Rect::new((f.input.screen.0 - w) / 2.0, (f.input.screen.1 - h) / 3.0, w, h);
    let (mut y, closed) = window(f, r, "ui.social.window", Some(&key_of(m, MenuWindow::Social)));
    let Some(sm) = m.social.as_ref() else {
        note(f, (r.x + pad, y), r.w - 2.0 * pad, &f.tr("ui.social.loading"));
        return closed;
    };
    let lh = f.line_height(Role::Text, s.small);
    let bh = f.line_height(Role::Text, s.text) + pad / 2.0;
    let fh = lh + bh;
    // Mail and market from here too.
    let bw = f.px(110.0);
    let mail_label = if sm.unread_mail > 0 {
        f.tr_args("ui.social.mail_unread", &[Arg::Int(i64::from(sm.unread_mail))])
    } else {
        f.tr("ui.mail.title")
    };
    if sm.rules.mail
        && f.button(
            Rect::new(r.x + r.w - 2.0 * bw - 2.0 * pad, y, bw, bh),
            &mail_label,
        )
    {
        st.mail = !st.mail;
        if st.mail {
            push(f, SocialAct::MailList);
        }
    }
    if sm.rules.market
        && f.button(
            Rect::new(r.x + r.w - bw - pad, y, bw, bh),
            &f.tr("ui.market.title"),
        )
    {
        st.market = !st.market;
        if st.market {
            push(
                f,
                SocialAct::MarketSearch {
                    query: String::new(),
                    mine: false,
                    page: 0,
                },
            );
        }
    }
    let keys = [
        "ui.social.friends",
        "ui.social.guild",
        "ui.social.relations",
        "ui.social.bounties",
        "ui.social.server",
    ];
    y += bh + pad / 2.0;
    let (hit, th) = tabs(f, r.x + pad, y, &keys, st.tab);
    if let Some(t) = hit {
        st.tab = t;
        st.confirm = None;
        st.scroll = 0;
    }
    y += th + pad;
    let inner = Rect::new(r.x + pad, y, r.w - 2.0 * pad, r.y + r.h - y - pad);
    match st.tab {
        0 => friends(f, sm, st, inner, lh, bh, fh),
        1 => guild(f, sm, st, inner, lh, bh, fh),
        2 => relations(f, sm, st, inner, lh, bh, fh),
        3 => bounties(f, sm, st, inner, lh, bh, fh),
        _ => server(f, sm, inner, lh, bh),
    }
    closed
}

#[allow(clippy::too_many_arguments)]
fn friends(f: &mut Frame<'_>, sm: &SocialModel, st: &mut CommunityState, r: Rect, lh: f32, bh: f32, fh: f32) {
    let pad = f.px(f.theme.sizes.padding);
    let bw = f.px(96.0);
    let fr = Rect::new(r.x, r.y, r.w - bw - pad, fh);
    let entered = labeled_field(f, FRIEND_FIELD, fr, "ui.social.friend_name", &mut st.friend, 16);
    let add = f.button(
        Rect::new(r.x + r.w - bw, r.y + lh, bw, bh),
        &f.tr("ui.social.add"),
    );
    if (entered || add) && !st.friend.trim().is_empty() {
        push(f, SocialAct::AddFriend(st.friend.trim().to_owned()));
        st.friend.clear();
    }
    let count = f.tr_args(
        "ui.social.friend_count",
        &[
            Arg::Int(i64::try_from(sm.friends.len()).unwrap_or(0)),
            Arg::Int(i64::from(sm.max_friends)),
        ],
    );
    let mut y = r.y + fh + pad;
    if let Some(rule) = sm.home_visits {
        // Who may visit: each click moves to the next rule.
        let rw = f.px(220.0);
        let label = f.tr_args("ui.social.home_visits", &[Arg::Str(f.tr(visits_key(rule)))]);
        note(f, (r.x, y + (bh - lh) / 2.0), r.w - rw - pad, &count);
        if f.button(Rect::new(r.x + r.w - rw, y, rw, bh), &label) {
            push(f, SocialAct::HomeVisits((rule + 1) % 5));
        }
        y += bh + pad / 2.0;
    } else {
        note(f, (r.x, y), r.w, &count);
        y += lh + pad / 2.0;
    }
    if sm.friends.is_empty() {
        note_wrap(f, (r.x, y), r.w, &f.tr("ui.social.no_friends"));
        return;
    }
    let row = bh + pad / 4.0;
    let area = Rect::new(r.x, y, r.w, r.y + r.h - y);
    let heights = vec![row; sm.friends.len()];
    let shown = scroll_rows(f, area, &heights, &mut st.scroll);
    let sw = f.px(84.0);
    for (n, i) in shown.enumerate() {
        let Some(p) = sm.friends.get(i) else { continue };
        let ry = y + n as f32 * row;
        person_line(f, (r.x, ry + (bh - lh) / 2.0), r.w - 3.0 * sw - 3.0 * pad, p, "");
        if p.online
            && sm.home_visits.is_some()
            && f.button(
                Rect::new(r.x + r.w - 3.0 * sw - 2.0 * pad - f.px(8.0), ry, sw, bh),
                &f.tr("ui.social.visit"),
            )
        {
            push(f, SocialAct::VisitHome(p.name.clone()));
        }
        if p.online
            && f.button(
                Rect::new(r.x + r.w - 2.0 * sw - pad - f.px(8.0), ry, sw, bh),
                &f.tr("ui.player.whisper"),
            )
        {
            push(f, SocialAct::Whisper(p.name.clone()));
        }
        let id = format!("unfriend:{}", p.name);
        if confirm_button(
            f,
            Rect::new(r.x + r.w - sw - f.px(8.0), ry, sw, bh),
            "ui.social.remove",
            id,
            &mut st.confirm,
        ) {
            push(f, SocialAct::RemoveFriend(p.name.clone()));
        }
    }
}

fn rank_key(rank: u8) -> &'static str {
    match rank {
        0 => "ui.guild.leader",
        1 => "ui.guild.officer",
        _ => "ui.guild.member",
    }
}

#[allow(clippy::too_many_arguments)]
fn guild(f: &mut Frame<'_>, sm: &SocialModel, st: &mut CommunityState, r: Rect, lh: f32, bh: f32, fh: f32) {
    let pad = f.px(f.theme.sizes.padding);
    if !sm.rules.guilds {
        note(f, (r.x, r.y), r.w, &f.tr("ui.social.off"));
        return;
    }
    let Some(g) = sm.guild.as_ref() else {
        // No guild: found one.
        let used = note_wrap(f, (r.x, r.y), r.w, &f.tr("ui.guild.none"));
        let y = r.y + used + pad;
        let nw = r.w * 0.6;
        labeled_field(
            f,
            GUILD_NAME_FIELD,
            Rect::new(r.x, y, nw, fh),
            "ui.guild.name",
            &mut st.guild_name,
            24,
        );
        labeled_field(
            f,
            GUILD_TAG_FIELD,
            Rect::new(r.x + nw + pad, y, r.w - nw - pad, fh),
            "ui.guild.tag",
            &mut st.guild_tag,
            5,
        );
        let y = y + fh + pad;
        let cost = f.tr_args(
            "ui.guild.found_cost",
            &[
                Arg::Str(copper(f, sm.rules.found_cost)),
                Arg::Int(i64::from(sm.rules.found_level)),
            ],
        );
        note(f, (r.x, y), r.w, &cost);
        let br = Rect::new(r.x, y + lh + pad / 2.0, f.px(160.0), bh);
        if f.button_primary(br, &f.tr("ui.guild.found")) && !st.guild_name.trim().is_empty() {
            push(
                f,
                SocialAct::FoundGuild {
                    name: st.guild_name.trim().to_owned(),
                    tag: st.guild_tag.trim().to_owned(),
                },
            );
        }
        return;
    };
    let c = f.theme.colors.clone();
    let s = f.theme.sizes.clone();
    let head = f.tr_args(
        "ui.guild.head",
        &[
            Arg::Str(g.name.clone()),
            Arg::Str(g.tag.clone()),
            Arg::Int(i64::try_from(g.members.len()).unwrap_or(0)),
            Arg::Int(i64::from(g.max_members)),
        ],
    );
    f.label_fit(Role::Text, s.small, (r.x, r.y), r.w, c.highlight, &head);
    let mut y = r.y + lh + pad / 2.0;
    let mine = f.tr(rank_key(g.rank));
    note(
        f,
        (r.x, y),
        r.w,
        &f.tr_args("ui.guild.my_rank", &[Arg::Str(mine)]),
    );
    y += lh + pad / 2.0;
    let bw = f.px(96.0);
    if g.rank <= 1 {
        let entered = labeled_field(
            f,
            INVITE_FIELD,
            Rect::new(r.x, y, r.w - bw - pad, fh),
            "ui.guild.invite_name",
            &mut st.invite,
            16,
        );
        let go = f.button(
            Rect::new(r.x + r.w - bw, y + lh, bw, bh),
            &f.tr("ui.guild.invite"),
        );
        if (entered || go) && !st.invite.trim().is_empty() {
            push(f, SocialAct::GuildInvite(st.invite.trim().to_owned()));
            st.invite.clear();
        }
        y += fh + pad;
    }
    // Leave at the bottom; members above it.
    let leave_r = Rect::new(r.x, r.y + r.h - bh, f.px(140.0), bh);
    if confirm_button(
        f,
        leave_r,
        "ui.guild.leave",
        "guild_leave".into(),
        &mut st.confirm,
    ) {
        push(f, SocialAct::GuildLeave);
    }
    let row = bh + pad / 4.0;
    let area = Rect::new(r.x, y, r.w, leave_r.y - pad - y);
    let heights = vec![row; g.members.len()];
    let shown = scroll_rows(f, area, &heights, &mut st.scroll);
    let sw = f.px(96.0);
    for (n, i) in shown.enumerate() {
        let Some((p, rank)) = g.members.get(i) else {
            continue;
        };
        let ry = y + n as f32 * row;
        let label = f.tr(rank_key(*rank));
        person_line(
            f,
            (r.x, ry + (bh - lh) / 2.0),
            r.w - 4.0 * sw - 4.0 * pad,
            p,
            &label,
        );
        // A leader sets ranks; a leader or an officer removes those below.
        let mut bx = r.x + r.w - sw - f.px(8.0);
        if p.online && sm.home_visits.is_some() && p.name != sm.me {
            if f.button(Rect::new(bx, ry, sw, bh), &f.tr("ui.social.visit")) {
                push(f, SocialAct::VisitHome(p.name.clone()));
            }
            bx -= sw + pad / 2.0;
        }
        if g.rank < *rank && g.rank <= 1 {
            let id = format!("kick:{}", p.name);
            if confirm_button(
                f,
                Rect::new(bx, ry, sw, bh),
                "ui.guild.remove",
                id,
                &mut st.confirm,
            ) {
                push(f, SocialAct::GuildRank(p.name.clone(), None));
            }
            bx -= sw + pad / 2.0;
        }
        if g.rank == 0 && *rank != 0 {
            let (key, to) = if *rank == 2 {
                ("ui.guild.promote", 1)
            } else {
                ("ui.guild.demote", 2)
            };
            if f.button(Rect::new(bx, ry, sw, bh), &f.tr(key)) {
                push(f, SocialAct::GuildRank(p.name.clone(), Some(to)));
            }
            bx -= sw + pad / 2.0;
            let id = format!("lead:{}", p.name);
            if confirm_button(
                f,
                Rect::new(bx, ry, sw, bh),
                "ui.guild.make_leader",
                id,
                &mut st.confirm,
            ) {
                push(f, SocialAct::GuildRank(p.name.clone(), Some(0)));
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn relations(
    f: &mut Frame<'_>,
    sm: &SocialModel,
    st: &mut CommunityState,
    r: Rect,
    lh: f32,
    bh: f32,
    fh: f32,
) {
    let pad = f.px(f.theme.sizes.padding);
    let bw = f.px(110.0);
    let c = f.theme.colors.clone();
    let s = f.theme.sizes.clone();
    // One name field for the questions below.
    labeled_field(
        f,
        RELATION_FIELD,
        Rect::new(r.x, r.y, r.w, fh),
        "ui.social.someone",
        &mut st.relation,
        16,
    );
    let name = st.relation.trim().to_owned();
    let mut y = r.y + fh + pad;
    // Spouse.
    f.label_fit(
        Role::Text,
        s.small,
        (r.x, y),
        r.w,
        c.highlight,
        &f.tr("ui.social.spouse"),
    );
    y += lh + pad / 4.0;
    if sm.rules.marriage {
        match &sm.spouse {
            Some(p) => {
                person_line(f, (r.x, y + (bh - lh) / 2.0), r.w - bw - pad, p, "");
                if confirm_button(
                    f,
                    Rect::new(r.x + r.w - bw, y, bw, bh),
                    "ui.social.divorce",
                    "divorce".into(),
                    &mut st.confirm,
                ) {
                    push(f, SocialAct::Divorce);
                }
            }
            None => {
                let cost = f.tr_args(
                    "ui.social.propose_cost",
                    &[Arg::Str(copper(f, sm.rules.marriage_cost))],
                );
                note(f, (r.x, y + (bh - lh) / 2.0), r.w - bw - pad, &cost);
                if f.button(Rect::new(r.x + r.w - bw, y, bw, bh), &f.tr("ui.social.propose"))
                    && !name.is_empty()
                {
                    push(f, SocialAct::Propose(name.clone()));
                }
            }
        }
    } else {
        note(f, (r.x, y), r.w, &f.tr("ui.social.off"));
    }
    y += bh + pad;
    // Mentoring.
    f.label_fit(
        Role::Text,
        s.small,
        (r.x, y),
        r.w,
        c.highlight,
        &f.tr("ui.social.mentoring"),
    );
    y += lh + pad / 4.0;
    if !sm.rules.mentoring {
        note(f, (r.x, y), r.w, &f.tr("ui.social.off"));
        return;
    }
    if let Some(p) = &sm.mentor {
        let label = f.tr("ui.social.my_mentor");
        person_line(f, (r.x, y + (bh - lh) / 2.0), r.w - bw - pad, p, &label);
        let id = format!("unmentor:{}", p.name);
        if confirm_button(
            f,
            Rect::new(r.x + r.w - bw, y, bw, bh),
            "ui.social.end",
            id,
            &mut st.confirm,
        ) {
            push(f, SocialAct::EndMentoring(p.name.clone()));
        }
        y += bh + pad / 4.0;
    }
    for p in &sm.apprentices {
        if y + bh > r.y + r.h - bh - pad {
            break;
        }
        let label = f.tr("ui.social.apprentice");
        person_line(f, (r.x, y + (bh - lh) / 2.0), r.w - bw - pad, p, &label);
        let id = format!("unmentor:{}", p.name);
        if confirm_button(
            f,
            Rect::new(r.x + r.w - bw, y, bw, bh),
            "ui.social.end",
            id,
            &mut st.confirm,
        ) {
            push(f, SocialAct::EndMentoring(p.name.clone()));
        }
        y += bh + pad / 4.0;
    }
    if sm.mentor.is_none() && sm.apprentices.is_empty() {
        note_wrap(f, (r.x, y), r.w, &f.tr("ui.social.no_mentoring"));
    }
    let br = Rect::new(r.x, r.y + r.h - bh, f.px(180.0), bh);
    if f.button(br, &f.tr("ui.social.offer_mentor")) && !name.is_empty() {
        push(f, SocialAct::OfferMentor(name));
    }
}

#[allow(clippy::too_many_arguments)]
fn bounties(
    f: &mut Frame<'_>,
    sm: &SocialModel,
    st: &mut CommunityState,
    r: Rect,
    lh: f32,
    bh: f32,
    fh: f32,
) {
    let pad = f.px(f.theme.sizes.padding);
    if !sm.rules.bounties {
        note(f, (r.x, r.y), r.w, &f.tr("ui.social.off"));
        return;
    }
    let used = note_wrap(f, (r.x, r.y), r.w, &f.tr("ui.bounty.hint"));
    let mut y = r.y + used + pad;
    let nw = r.w * 0.45;
    labeled_field(
        f,
        BOUNTY_NAME_FIELD,
        Rect::new(r.x, y, nw, fh),
        "ui.social.someone",
        &mut st.bounty_name,
        16,
    );
    let cw = r.w - nw - f.px(110.0) - 2.0 * pad;
    labeled_field(
        f,
        BOUNTY_COINS_FIELD,
        Rect::new(r.x + nw + pad, y, cw, fh),
        "ui.bounty.coins",
        &mut st.bounty_coins,
        12,
    );
    st.bounty_coins.retain(|ch| ch.is_ascii_digit());
    if f.button(
        Rect::new(r.x + r.w - f.px(110.0), y + lh, f.px(110.0), bh),
        &f.tr("ui.bounty.place"),
    ) {
        let coins = digits(&st.bounty_coins);
        if coins > 0 && !st.bounty_name.trim().is_empty() {
            push(f, SocialAct::PlaceBounty(st.bounty_name.trim().to_owned(), coins));
            st.bounty_coins.clear();
        }
    }
    y += fh + pad / 2.0;
    let min = f.tr_args("ui.bounty.min", &[Arg::Str(copper(f, sm.rules.bounty_min))]);
    note(f, (r.x, y), r.w, &min);
    y += lh + pad;
    let c = f.theme.colors.clone();
    let s = f.theme.sizes.clone();
    f.label_fit(
        Role::Text,
        s.small,
        (r.x, y),
        r.w,
        c.highlight,
        &f.tr("ui.bounty.top"),
    );
    y += lh + pad / 4.0;
    if sm.bounties.is_empty() {
        note(f, (r.x, y), r.w, &f.tr("ui.bounty.none"));
    }
    for (name, coins) in &sm.bounties {
        if y + lh > r.y + r.h {
            break;
        }
        let line = format!("{name} · {}", copper(f, *coins));
        f.label_fit(Role::Text, s.small, (r.x, y), r.w, c.text, &line);
        y += lh + pad / 4.0;
    }
}

/// Small slots of the backpack for picking what goes in a letter or on the
/// market. Returns the slot clicked.
fn bag_picker(f: &mut Frame<'_>, m: &HudModel, r: Rect, picked: &[u16]) -> Option<u16> {
    let pad = f.px(f.theme.sizes.padding);
    let side = f.px(34.0);
    let cols = ((r.w + pad / 4.0) / (side + pad / 4.0)).floor().max(1.0) as usize;
    let mut hit = None;
    let mut tip = None;
    let c = f.theme.colors.clone();
    for (n, (slot, item)) in m
        .bag
        .iter()
        .enumerate()
        .filter_map(|(i, b)| Some((i, b.as_ref()?)))
        .enumerate()
    {
        let (col, row) = (n % cols, n / cols);
        let sr = Rect::new(
            r.x + col as f32 * (side + pad / 4.0),
            r.y + row as f32 * (side + pad / 4.0),
            side,
            side,
        );
        if sr.y + side > r.y + r.h {
            break;
        }
        let slot = u16::try_from(slot).unwrap_or(u16::MAX);
        let on = picked.contains(&slot);
        f.panel(sr, on || sr.contains(f.input.mouse));
        if let Some(uv) = item.icon {
            f.painter.image(sr.shrink(pad / 4.0), uv, [1.0; 4]);
        } else {
            let first: String = item.name.chars().take(2).collect();
            f.label_center(Role::Text, f.theme.sizes.small, sr, c.text, &first);
        }
        rarity_corner(f, sr, item.rarity);
        if item.count > 1 {
            let count = item.count.to_string();
            let s = f.theme.sizes.small * 0.85;
            let lh = f.line_height(Role::Numbers, s);
            f.label(
                Role::Numbers,
                s,
                (sr.x + pad / 4.0, sr.y + sr.h - lh),
                c.text,
                &count,
            );
        }
        if on {
            f.painter.rect(
                Rect::new(sr.x, sr.y + sr.h - f.px(3.0), sr.w, f.px(3.0)),
                c.highlight,
            );
        }
        if sr.contains(f.input.mouse) {
            tip = Some(item_title(f, &item.name, item.rarity));
            if f.input.clicked {
                hit = Some(slot);
            }
        }
    }
    if let Some(t) = tip {
        overlay::tooltip(f, &t);
    }
    hit
}

fn goods_line(f: &mut Frame<'_>, at: (f32, f32), w: f32, g: &GoodsModel) {
    let s = f.theme.sizes.clone();
    let lh = f.line_height(Role::Text, s.small);
    let side = lh * 1.2;
    if let Some(uv) = g.icon {
        f.painter.image(Rect::new(at.0, at.1, side, side), uv, [1.0; 4]);
    }
    let color = f.theme.colors.of_rarity(g.rarity);
    let text = if g.qty > 1 {
        format!("{} ×{}", g.name, g.qty)
    } else {
        g.name.clone()
    };
    f.label_fit(
        Role::Text,
        s.small,
        (at.0 + side + f.px(4.0), at.1),
        w - side,
        color,
        &text,
    );
}

/// The mailbox: letters at the left, the open one (or a new one) at the
/// right.
pub(super) fn mail(f: &mut Frame<'_>, m: &HudModel, st: &mut CommunityState) -> bool {
    let s = f.theme.sizes.clone();
    let pad = f.px(s.padding);
    let w = f.px(600.0).min(f.input.screen.0 - 2.0 * pad);
    let h = f.px(460.0).min(f.input.screen.1 - 2.0 * pad);
    let r = Rect::new(
        (f.input.screen.0 - w) / 2.0 + f.px(20.0),
        (f.input.screen.1 - h) / 3.0,
        w,
        h,
    );
    let (y, closed) = window(f, r, "ui.mail.title", Some(&key_of(m, MenuWindow::Mail)));
    let lh = f.line_height(Role::Text, s.small);
    let bh = f.line_height(Role::Text, s.text) + pad / 2.0;
    let c = f.theme.colors.clone();
    let lw = (r.w * 0.38).max(f.px(160.0));
    // The list.
    if f.button(Rect::new(r.x + pad, y, lw - pad, bh), &f.tr("ui.mail.new")) {
        st.compose = true;
        st.letter = None;
        st.attached.clear();
    }
    let ly = y + bh + pad / 2.0;
    let row = 2.0 * lh + pad / 2.0;
    let area = Rect::new(r.x + pad, ly, lw - pad, r.y + r.h - ly - pad);
    if m.mail.is_empty() {
        note(f, (area.x, area.y), area.w, &f.tr("ui.mail.empty"));
    }
    let heights = vec![row; m.mail.len()];
    let mut first = st.scroll;
    let shown = scroll_rows(f, area, &heights, &mut first);
    st.scroll = first;
    for (n, i) in shown.enumerate() {
        let Some(l) = m.mail.get(i) else { continue };
        let rr = Rect::new(
            area.x,
            area.y + n as f32 * row,
            area.w - f.px(6.0),
            row - pad / 4.0,
        );
        let open = st.letter == Some(l.id);
        let hover = rr.contains(f.input.mouse);
        f.panel(rr, open || hover);
        let title_color = if l.read { c.dim_text } else { c.highlight };
        f.label_fit(
            Role::Text,
            s.small,
            (rr.x + pad / 2.0, rr.y + pad / 4.0),
            rr.w - pad,
            title_color,
            &l.title,
        );
        let sub = format!("{} · {}", l.from, l.age);
        f.label_fit(
            Role::Text,
            s.small,
            (rr.x + pad / 2.0, rr.y + pad / 4.0 + lh),
            rr.w - pad,
            c.dim_text,
            &sub,
        );
        if hover && f.input.clicked {
            st.letter = Some(l.id);
            st.compose = false;
            if !l.read {
                push(f, SocialAct::MailRead(l.id));
            }
        }
    }
    // The right side.
    let rx = r.x + lw + pad;
    let rw = r.x + r.w - rx - pad;
    let right = Rect::new(rx, y, rw, r.y + r.h - y - pad);
    if st.compose {
        compose(f, m, st, right, lh, bh);
    } else if let Some(l) = st.letter.and_then(|id| m.mail.iter().find(|l| l.id == id)) {
        letter(f, l, st, right, lh, bh);
    } else {
        note(f, (right.x, right.y), right.w, &f.tr("ui.mail.pick"));
    }
    closed
}

fn letter(f: &mut Frame<'_>, l: &MailModel, st: &mut CommunityState, r: Rect, lh: f32, bh: f32) {
    let s = f.theme.sizes.clone();
    let pad = f.px(s.padding);
    let c = f.theme.colors.clone();
    f.label_fit(Role::Text, s.small, (r.x, r.y), r.w, c.highlight, &l.title);
    let mut y = r.y + lh;
    let from = f.tr_args("ui.mail.from", &[Arg::Str(l.from.clone())]);
    note(f, (r.x, y), r.w, &from);
    y += lh + pad / 2.0;
    for line in f.fonts.wrap(Role::Text, f.px(s.small), &l.body, r.w) {
        if y + lh > r.y + r.h - 3.0 * bh {
            break;
        }
        f.label(Role::Text, s.small, (r.x, y), c.text, &line);
        y += lh;
    }
    y += pad / 2.0;
    let carries = l.coins > 0 || !l.goods.is_empty();
    if l.coins > 0 {
        let coins = copper(f, l.coins);
        f.label_fit(Role::Text, s.small, (r.x, y), r.w, c.highlight, &coins);
        y += lh + pad / 4.0;
    }
    for g in &l.goods {
        if y + lh > r.y + r.h - bh - pad {
            break;
        }
        goods_line(f, (r.x, y), r.w, g);
        y += lh * 1.3;
    }
    let by = r.y + r.h - bh;
    let bw = (r.w - pad) / 2.0;
    if carries {
        if f.button_primary(Rect::new(r.x, by, bw, bh), &f.tr("ui.mail.take")) {
            push(f, SocialAct::MailTake(l.id));
        }
    } else if confirm_button(
        f,
        Rect::new(r.x, by, bw, bh),
        "ui.mail.delete",
        format!("mail:{}", l.id),
        &mut st.confirm,
    ) {
        push(f, SocialAct::MailDelete(l.id));
        st.letter = None;
    }
    if !l.from.is_empty()
        && l.from != f.tr("ui.mail.server")
        && f.button(Rect::new(r.x + bw + pad, by, bw, bh), &f.tr("ui.mail.reply"))
    {
        st.compose = true;
        st.to = l.from.clone();
        st.subject = f
            .tr_args("ui.mail.re", &[Arg::Str(l.title.clone())])
            .chars()
            .take(40)
            .collect();
        st.attached.clear();
    }
}

fn compose(f: &mut Frame<'_>, m: &HudModel, st: &mut CommunityState, r: Rect, lh: f32, bh: f32) {
    let s = f.theme.sizes.clone();
    let pad = f.px(s.padding);
    let fh = lh + bh;
    let Some(sm) = m.social.as_ref() else { return };
    let mut y = r.y;
    labeled_field(
        f,
        MAIL_TO_FIELD,
        Rect::new(r.x, y, r.w, fh),
        "ui.mail.to",
        &mut st.to,
        16,
    );
    y += fh + pad / 2.0;
    labeled_field(
        f,
        MAIL_SUBJECT_FIELD,
        Rect::new(r.x, y, r.w, fh),
        "ui.mail.subject",
        &mut st.subject,
        40,
    );
    y += fh + pad / 2.0;
    labeled_field(
        f,
        MAIL_BODY_FIELD,
        Rect::new(r.x, y, r.w, fh),
        "ui.mail.body",
        &mut st.body,
        200,
    );
    y += fh + pad / 2.0;
    labeled_field(
        f,
        MAIL_COINS_FIELD,
        Rect::new(r.x, y, r.w * 0.5, fh),
        "ui.mail.coins",
        &mut st.mail_coins,
        12,
    );
    st.mail_coins.retain(|ch| ch.is_ascii_digit());
    y += fh + pad / 2.0;
    let hint = f.tr_args(
        "ui.mail.attach_hint",
        &[
            Arg::Int(i64::try_from(st.attached.len()).unwrap_or(0)),
            Arg::Int(i64::from(sm.rules.max_attachments)),
        ],
    );
    note(f, (r.x, y), r.w, &hint);
    y += lh + pad / 4.0;
    let picker = Rect::new(r.x, y, r.w, r.y + r.h - y - 2.0 * lh - bh - pad);
    if let Some(slot) = bag_picker(f, m, picker, &st.attached) {
        if let Some(i) = st.attached.iter().position(|s| *s == slot) {
            st.attached.remove(i);
        } else if st.attached.len() < usize::from(sm.rules.max_attachments) {
            st.attached.push(slot);
        }
    }
    let n = u64::try_from(st.attached.len()).unwrap_or(0);
    let cost = sm
        .rules
        .postage
        .saturating_add(sm.rules.per_attachment.saturating_mul(n));
    let cost_text = f.tr_args("ui.mail.postage", &[Arg::Str(copper(f, cost))]);
    note(f, (r.x, r.y + r.h - bh - lh - pad / 2.0), r.w, &cost_text);
    let send = Rect::new(r.x, r.y + r.h - bh, f.px(140.0), bh);
    if f.button_primary(send, &f.tr("ui.mail.send")) && !st.to.trim().is_empty() {
        let items = st
            .attached
            .iter()
            .filter_map(|slot| {
                let b = m.bag.get(usize::from(*slot))?.as_ref()?;
                Some((*slot, b.count.max(1)))
            })
            .collect();
        push(
            f,
            SocialAct::SendMail {
                to: st.to.trim().to_owned(),
                subject: st.subject.clone(),
                body: st.body.clone(),
                items,
                coins: digits(&st.mail_coins),
            },
        );
        st.compose = false;
        st.attached.clear();
        st.subject.clear();
        st.body.clear();
        st.mail_coins.clear();
    }
    if f.button(
        Rect::new(send.x + send.w + pad, send.y, f.px(110.0), bh),
        &f.tr("ui.mail.cancel"),
    ) {
        st.compose = false;
        st.attached.clear();
    }
}

/// The market: browse and buy, sell from the backpack, the player's own
/// listings.
pub(super) fn market(f: &mut Frame<'_>, m: &HudModel, st: &mut CommunityState) -> bool {
    let s = f.theme.sizes.clone();
    let pad = f.px(s.padding);
    let w = f.px(600.0).min(f.input.screen.0 - 2.0 * pad);
    let h = f.px(480.0).min(f.input.screen.1 - 2.0 * pad);
    let r = Rect::new(
        (f.input.screen.0 - w) / 2.0 - f.px(20.0),
        (f.input.screen.1 - h) / 3.0,
        w,
        h,
    );
    let (mut y, closed) = window(f, r, "ui.market.title", Some(&key_of(m, MenuWindow::Market)));
    let lh = f.line_height(Role::Text, s.small);
    let bh = f.line_height(Role::Text, s.text) + pad / 2.0;
    let fh = lh + bh;
    let keys = ["ui.market.browse", "ui.market.sell", "ui.market.mine"];
    let (hit, th) = tabs(f, r.x + pad, y, &keys, st.market_tab);
    if let Some(t) = hit {
        st.market_tab = t;
        st.confirm = None;
        st.page = 0;
        if t != 1 {
            push(
                f,
                SocialAct::MarketSearch {
                    query: if t == 0 { st.search.clone() } else { String::new() },
                    mine: t == 2,
                    page: 0,
                },
            );
        }
    }
    y += th + pad;
    let inner = Rect::new(r.x + pad, y, r.w - 2.0 * pad, r.y + r.h - y - pad);
    let Some(sm) = m.social.as_ref() else {
        return closed;
    };
    match st.market_tab {
        1 => sell(f, m, sm, st, inner, lh, bh, fh),
        tab => {
            let mut top = inner.y;
            if tab == 0 {
                let bw = f.px(110.0);
                let entered = labeled_field(
                    f,
                    MARKET_SEARCH_FIELD,
                    Rect::new(inner.x, top, inner.w - bw - pad, fh),
                    "ui.market.search",
                    &mut st.search,
                    32,
                );
                let go = f.button(
                    Rect::new(inner.x + inner.w - bw, top + lh, bw, bh),
                    &f.tr("ui.market.find"),
                );
                if entered || go {
                    st.page = 0;
                    push(
                        f,
                        SocialAct::MarketSearch {
                            query: st.search.trim().to_owned(),
                            mine: false,
                            page: 0,
                        },
                    );
                }
                top += fh + pad;
            }
            listings(
                f,
                m,
                st,
                Rect::new(inner.x, top, inner.w, inner.y + inner.h - top),
                lh,
                bh,
                tab == 2,
            );
        }
    }
    closed
}

fn listings(f: &mut Frame<'_>, m: &HudModel, st: &mut CommunityState, r: Rect, lh: f32, bh: f32, mine: bool) {
    let s = f.theme.sizes.clone();
    let pad = f.px(s.padding);
    let c = f.theme.colors.clone();
    let Some(mk) = m.market.as_ref() else {
        note(f, (r.x, r.y), r.w, &f.tr("ui.social.loading"));
        return;
    };
    if mk.rows.is_empty() {
        note(f, (r.x, r.y), r.w, &f.tr("ui.market.empty"));
    }
    let row = bh + pad / 4.0;
    let bw = f.px(96.0);
    let mut y = r.y;
    for l in &mk.rows {
        if y + row > r.y + r.h - bh - pad {
            break;
        }
        let name_w = r.w * 0.42;
        goods_line(f, (r.x, y + (bh - lh * 1.2) / 2.0), name_w, &l.goods);
        let who = format!("{} · {}", l.seller, l.expires);
        f.label_fit(
            Role::Text,
            s.small,
            (r.x + name_w + pad / 2.0, y + (bh - lh) / 2.0),
            r.w * 0.2,
            c.dim_text,
            &who,
        );
        let price = copper(f, l.price);
        f.label_fit(
            Role::Text,
            s.small,
            (r.x + r.w - bw - f.px(110.0), y + (bh - lh) / 2.0),
            f.px(104.0),
            c.highlight,
            &price,
        );
        let br = Rect::new(r.x + r.w - bw, y, bw, bh);
        if l.mine {
            if confirm_button(
                f,
                br,
                "ui.market.cancel",
                format!("cancel:{}", l.id),
                &mut st.confirm,
            ) {
                push(f, SocialAct::MarketCancel(l.id));
                push(
                    f,
                    SocialAct::MarketSearch {
                        query: String::new(),
                        mine,
                        page: st.page,
                    },
                );
            }
        } else if confirm_button(f, br, "ui.market.buy", format!("buy:{}", l.id), &mut st.confirm) {
            push(f, SocialAct::MarketBuy(l.id, l.price));
            push(
                f,
                SocialAct::MarketSearch {
                    query: st.search.clone(),
                    mine,
                    page: st.page,
                },
            );
        }
        y += row;
    }
    // Pages.
    let py = r.y + r.h - bh;
    let pw = f.px(44.0);
    let pages = mk.pages.max(1);
    let label = f.tr_args(
        "ui.market.page",
        &[Arg::Int(i64::from(mk.page + 1)), Arg::Int(i64::from(pages))],
    );
    note(f, (r.x + pw + pad, py + (bh - lh) / 2.0), r.w / 2.0, &label);
    let query = if mine { String::new() } else { st.search.clone() };
    if mk.page > 0 && f.button(Rect::new(r.x, py, pw, bh), "‹") {
        st.page = mk.page - 1;
        push(
            f,
            SocialAct::MarketSearch {
                query: query.clone(),
                mine,
                page: st.page,
            },
        );
    }
    if mk.page + 1 < pages && f.button(Rect::new(r.x + r.w - pw, py, pw, bh), "›") {
        st.page = mk.page + 1;
        push(
            f,
            SocialAct::MarketSearch {
                query,
                mine,
                page: st.page,
            },
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn sell(
    f: &mut Frame<'_>,
    m: &HudModel,
    sm: &SocialModel,
    st: &mut CommunityState,
    r: Rect,
    lh: f32,
    bh: f32,
    fh: f32,
) {
    let pad = f.px(f.theme.sizes.padding);
    let used = note_wrap(f, (r.x, r.y), r.w, &f.tr("ui.market.sell_hint"));
    let picked: Vec<u16> = st.sell_slot.into_iter().collect();
    let picker = Rect::new(r.x, r.y + used + pad / 2.0, r.w, r.h * 0.42);
    if let Some(slot) = bag_picker(f, m, picker, &picked) {
        st.sell_slot = Some(slot);
        let count = m
            .bag
            .get(usize::from(slot))
            .and_then(|b| b.as_ref())
            .map_or(1, |b| b.count.max(1));
        st.sell_qty = count.to_string();
    }
    let mut y = picker.y + picker.h + pad;
    let chosen = st
        .sell_slot
        .and_then(|slot| m.bag.get(usize::from(slot))?.as_ref());
    match chosen {
        Some(b) => {
            let g = GoodsModel {
                name: b.name.clone(),
                icon: b.icon,
                qty: b.count,
                rarity: b.rarity,
            };
            goods_line(f, (r.x, y), r.w, &g);
        }
        None => note(f, (r.x, y), r.w, &f.tr("ui.market.pick")),
    }
    y += lh * 1.4 + pad / 2.0;
    let half = (r.w - pad) / 2.0;
    labeled_field(
        f,
        MARKET_QTY_FIELD,
        Rect::new(r.x, y, half, fh),
        "ui.market.qty",
        &mut st.sell_qty,
        6,
    );
    labeled_field(
        f,
        MARKET_PRICE_FIELD,
        Rect::new(r.x + half + pad, y, half, fh),
        "ui.market.price",
        &mut st.sell_price,
        12,
    );
    st.sell_qty.retain(|ch| ch.is_ascii_digit());
    st.sell_price.retain(|ch| ch.is_ascii_digit());
    y += fh + pad / 2.0;
    let price = digits(&st.sell_price);
    let fee = price.saturating_mul(u64::from(sm.rules.fee_permille)) / 1000;
    let terms = f.tr_args(
        "ui.market.terms",
        &[
            Arg::Str(copper(f, sm.rules.listing_cost)),
            Arg::Str(copper(f, price.saturating_sub(fee))),
        ],
    );
    note(f, (r.x, y), r.w, &terms);
    let lr = Rect::new(r.x, r.y + r.h - bh, f.px(160.0), bh);
    if f.button_primary(lr, &f.tr("ui.market.list"))
        && let Some(slot) = st.sell_slot
        && price > 0
    {
        let qty = u32::try_from(digits(&st.sell_qty)).unwrap_or(0).max(1);
        push(f, SocialAct::MarketList { slot, qty, price });
        st.sell_slot = None;
        st.sell_price.clear();
    }
}

/// The server tab: goals, firsts and rankings, shown in the log.
fn server(f: &mut Frame<'_>, sm: &SocialModel, r: Rect, lh: f32, bh: f32) {
    let pad = f.px(f.theme.sizes.padding);
    let bw = (r.w - pad) / 2.0;
    let mut y = r.y;
    if sm.goals && f.button(Rect::new(r.x, y, bw, bh), &f.tr("ui.social.goals")) {
        push(f, SocialAct::Goals);
    }
    if f.button(Rect::new(r.x + bw + pad, y, bw, bh), &f.tr("ui.social.firsts")) {
        push(f, SocialAct::Firsts);
    }
    y += bh + pad;
    if sm.rankings.is_empty() {
        return;
    }
    note(f, (r.x, y), r.w, &f.tr("ui.social.rankings"));
    y += lh + pad / 2.0;
    for (i, (id, name)) in sm.rankings.iter().enumerate() {
        let col = (i % 2) as f32;
        let ry = y + (i / 2) as f32 * (bh + pad / 2.0);
        if ry + bh > r.y + r.h {
            break;
        }
        if f.button(Rect::new(r.x + col * (bw + pad), ry, bw, bh), name) {
            push(f, SocialAct::Ranking(id.clone()));
        }
    }
}
