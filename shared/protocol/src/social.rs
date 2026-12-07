//! What players do together beyond the zone (protocol 33): friends,
//! letters, the market, guilds, bounties, mentors and spouses. All of it is
//! answered by the gateway; anything that moves coins or items goes
//! through custody.

use base::{BoundedString, CharacterName, ChatText, ItemId, Rarity};
use serde::{Deserialize, Serialize};

/// Subject of a letter.
pub type MailSubject = BoundedString<40>;
/// Name of a guild, and the short tag beside its members' names.
pub type GuildName = BoundedString<24>;
pub type GuildTag = BoundedString<5>;

/// Who takes the drops of a group's kills.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum LootRule {
    #[default]
    FreeForAll,
    RoundRobin,
    Leader,
}

/// A social action, sent from the windows (never typed).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SocialMsg {
    /// Sends the `Social` view again.
    Refresh,
    AddFriend {
        name: CharacterName,
    },
    RemoveFriend {
        name: CharacterName,
    },
    /// Sends the `Mail` list.
    MailList,
    MailRead {
        id: u64,
    },
    /// What a letter carries goes into the backpack.
    MailTake {
        id: u64,
    },
    /// Deletes an empty letter.
    MailDelete {
        id: u64,
    },
    /// A letter with `(backpack slot, quantity)` and copper attached.
    SendMail {
        to: CharacterName,
        subject: MailSubject,
        body: ChatText,
        items: Vec<(u16, u32)>,
        coins: u64,
    },
    /// Market listings, cheapest first; `item`: only that one; `mine`: only
    /// the player's own.
    MarketSearch {
        item: Option<ItemId>,
        mine: bool,
        page: u32,
    },
    /// Lists `qty` of a backpack slot for `price` copper in all.
    MarketList {
        slot: u16,
        qty: u32,
        price: u64,
    },
    /// Buys a listing at the price the player saw.
    MarketBuy {
        listing: u64,
        price: u64,
    },
    MarketCancel {
        listing: u64,
    },
    FoundGuild {
        name: GuildName,
        tag: GuildTag,
    },
    /// Invites a character online into the guild.
    GuildInvite {
        name: CharacterName,
    },
    GuildLeave,
    /// The leader sets a rank (0 leader, 1 officer, 2 member); `None`
    /// removes the member (leader or officer).
    GuildRank {
        name: CharacterName,
        rank: Option<u8>,
    },
    /// Adds copper to the bounty on a character.
    PlaceBounty {
        name: CharacterName,
        coins: u64,
    },
    /// Offers to mentor a character online.
    OfferMentor {
        name: CharacterName,
    },
    /// Ends the apprenticeship with this character (mentor or apprentice).
    EndMentoring {
        name: CharacterName,
    },
    /// Proposes marriage to a character online.
    Propose {
        name: CharacterName,
    },
    Divorce,
    /// Answers the latest `SocialAsk`.
    Answer {
        accept: bool,
    },
    /// Protocol 42: who may visit the player's home.
    HomeVisits {
        rule: HomeVisits,
    },
    /// Protocol 42: goes to this character's home, while they are in it
    /// and their rule lets the player in.
    VisitHome {
        name: CharacterName,
    },
}

/// Who may visit a home (protocol 42). Stored as its position: append only.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum HomeVisits {
    /// Nobody.
    #[default]
    Private,
    /// Characters the owner lists as friends.
    Friends,
    /// The owner's group.
    Group,
    /// The owner's guild.
    Guild,
    /// Anyone.
    Everyone,
}

impl HomeVisits {
    pub const ALL: [HomeVisits; 5] = [
        HomeVisits::Private,
        HomeVisits::Friends,
        HomeVisits::Group,
        HomeVisits::Guild,
        HomeVisits::Everyone,
    ];

    /// Its stored number.
    pub fn code(self) -> u8 {
        match self {
            HomeVisits::Private => 0,
            HomeVisits::Friends => 1,
            HomeVisits::Group => 2,
            HomeVisits::Guild => 3,
            HomeVisits::Everyone => 4,
        }
    }

    /// From its stored number; an unknown one is `Private`.
    pub fn from_code(n: u8) -> HomeVisits {
        HomeVisits::ALL
            .into_iter()
            .find(|v| v.code() == n)
            .unwrap_or_default()
    }
}

/// What a `SocialAsk` asks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AskKind {
    /// Join the guild named in `what`.
    Guild,
    /// Become the sender's apprentice.
    Mentor,
    /// Marry the sender.
    Marriage,
}

/// A friend, a member or a relation, as the social window lists them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Person {
    pub name: CharacterName,
    pub level: u8,
    pub online: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuildInfo {
    pub name: GuildName,
    pub tag: GuildTag,
    /// The player's rank (0 leader, 1 officer, 2 member).
    pub rank: u8,
    /// Leader first, then by rank and name: `(person, rank)`.
    pub members: Vec<(Person, u8)>,
    pub max_members: u16,
}

/// The social window: friends, guild, mentoring, spouse, bounties and what
/// the rules allow.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SocialView {
    pub friends: Vec<Person>,
    pub max_friends: u16,
    pub guild: Option<GuildInfo>,
    pub mentor: Option<Person>,
    pub apprentices: Vec<Person>,
    pub spouse: Option<Person>,
    pub unread_mail: u32,
    /// The biggest bounties: name and copper.
    pub bounties: Vec<(CharacterName, u64)>,
    /// Costs and limits from `social/rules.ron`.
    pub rules: SocialRulesInfo,
    /// Protocol 42: who may visit the player's home; `None`: the game has
    /// no homes.
    pub home_visits: Option<HomeVisits>,
    /// Protocol 42: the game's rankings, for their buttons.
    pub rankings: Vec<(crate::RankingId, base::TextId)>,
    /// Protocol 42: the game has server goals.
    pub goals: bool,
}

/// The parts of the rules the windows show before an action.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SocialRulesInfo {
    pub mail: bool,
    pub postage: u64,
    pub per_attachment: u64,
    pub max_attachments: u8,
    /// Protocol 38: level to send letters and to use the market.
    pub mail_level: u8,
    pub market: bool,
    pub market_level: u8,
    pub listing_cost: u64,
    pub market_fee_permille: u32,
    pub guilds: bool,
    pub found_cost: u64,
    pub found_level: u8,
    pub bounties: bool,
    pub bounty_min: u64,
    pub mentoring: bool,
    pub mentor_level: u8,
    pub mentor_gap: u8,
    pub marriage: bool,
    pub marriage_cost: u64,
    pub global_chat: bool,
    pub trade_chat: bool,
}

/// One letter.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MailInfo {
    pub id: u64,
    /// The sender; `None`: the server (market, bounties, mentoring).
    pub from: Option<CharacterName>,
    pub kind: MailKind,
    /// The item a market letter is about.
    pub item: Option<ItemId>,
    pub subject: String,
    pub body: String,
    /// What it carries: copper, stacks, and pieces with their rarity.
    pub coins: u64,
    pub stacks: Vec<(ItemId, u32)>,
    pub pieces: Vec<(ItemId, Rarity)>,
    pub read: bool,
    /// Seconds since it was sent.
    pub age_secs: u64,
}

/// Who wrote a letter. New kinds are appended.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MailKind {
    Letter,
    /// The market sold the player's listing: the payment.
    Sold,
    /// What the player bought on the market.
    Bought,
    /// Goods that came back: a cancelled listing, or no room in the backpack.
    Returned,
    /// A listing that was not sold in time.
    Expired,
    /// A bounty taken.
    Bounty,
    /// A mentor's pay for an apprentice's level.
    Mentor,
}

impl MailKind {
    pub fn parse(s: &str) -> MailKind {
        match s {
            "sold" => MailKind::Sold,
            "bought" => MailKind::Bought,
            "returned" => MailKind::Returned,
            "expired" => MailKind::Expired,
            "bounty" => MailKind::Bounty,
            "mentor" => MailKind::Mentor,
            _ => MailKind::Letter,
        }
    }
}

/// One market listing.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListingInfo {
    pub id: u64,
    pub seller: CharacterName,
    pub item: ItemId,
    pub qty: u32,
    pub rarity: Rarity,
    /// For the whole listing.
    pub price: u64,
    pub mine: bool,
    pub expires_in_secs: u64,
}

/// A page of the market.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MarketView {
    pub listings: Vec<ListingInfo>,
    pub page: u32,
    /// Listings that match, in all pages.
    pub total: u32,
    pub per_page: u32,
}
