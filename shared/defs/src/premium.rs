//! `economy/premium.ron`: the premium currency of a game (D102). Off by
//! default. It is never real money: the kit credits it only through an
//! admin command or the editor; a game that sells credits does it on its
//! own site.

use serde::{Deserialize, Serialize};

/// The premium currency. Nothing can be credited while `on` is false.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(feature = "editor", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields, default)]
pub struct PremiumCurrency {
    /// Turns the currency on for this game.
    pub on: bool,
    /// The most one credit may add (1 to 1000000000).
    pub max_credit: u32,
}

impl Default for PremiumCurrency {
    fn default() -> Self {
        PremiumCurrency {
            on: false,
            max_credit: 10_000,
        }
    }
}

impl PremiumCurrency {
    /// Problems of the values, as messages for the catalog.
    pub fn problems(&self) -> Vec<String> {
        if self.max_credit == 0 || self.max_credit > 1_000_000_000 {
            vec!["economy/premium.ron: max_credit must be 1 to 1000000000".into()]
        } else {
            Vec::new()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::PremiumCurrency;

    #[test]
    fn off_by_default_and_a_bad_maximum_is_a_problem() {
        let d = PremiumCurrency::default();
        assert!(!d.on);
        assert!(d.problems().is_empty());
        let bad = PremiumCurrency {
            on: true,
            max_credit: 0,
        };
        assert_eq!(bad.problems().len(), 1);
        let ron: PremiumCurrency = ron::from_str("(on: true, max_credit: 500)").unwrap();
        assert_eq!(
            ron,
            PremiumCurrency {
                on: true,
                max_credit: 500
            }
        );
    }
}
