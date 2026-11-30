//! Common value kinds.

/// STR, VIT, AGI, DEX, INT, SPI.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum Attribute {
    Str,
    Vit,
    Agi,
    Dex,
    Int,
    Spi,
}

impl Attribute {
    pub const ALL: [Attribute; 6] = [
        Attribute::Str,
        Attribute::Vit,
        Attribute::Agi,
        Attribute::Dex,
        Attribute::Int,
        Attribute::Spi,
    ];
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Resource {
    Hp,
    Mp,
    Vigor,
}

impl Resource {
    pub const ALL: [Resource; 3] = [Resource::Hp, Resource::Mp, Resource::Vigor];
}

/// Most parts a look has (`content/appearance/appearance.ron`).
pub const MAX_LOOK_PARTS: usize = 8;

/// One part of a look: the option and the colour of its palette, as dense
/// positions in the part's lists.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct LookPart {
    pub option: u8,
    pub color: u8,
}

/// What a player chose at character creation: one [`LookPart`] per part of
/// `content/appearance/appearance.ron`, in its order; parts past the
/// game's own are zero. Saves name the options by text id; only the wire
/// and the client use these numbers. A position past the end of its list
/// draws the first one.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Look {
    pub parts: [LookPart; MAX_LOOK_PARTS],
}

impl Look {
    /// The part at `i` (zero past the end).
    pub fn part(&self, i: usize) -> LookPart {
        self.parts.get(i).copied().unwrap_or_default()
    }
}
