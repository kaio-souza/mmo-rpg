//! Town treasuries: the gateway is the only writer. Zones report the taxes
//! their shops and trades took; they are summed per town and put in the
//! treasury in one transaction, and what a ceiling does not hold is
//! destroyed ([D113](../../../docs/decisions.md)).

use super::*;
use std::collections::BTreeMap;

impl Gateway {
    pub(super) fn collect_taxes(&mut self, rows: Vec<(String, sim::TaxKind, u64)>) {
        let content = crate::content::slot_get(&self.cfg.slot);
        let at = login::now_unix();
        let mut by_town: BTreeMap<String, Vec<(String, u64)>> = BTreeMap::new();
        for (town, kind, amount) in rows {
            by_town
                .entry(town)
                .or_default()
                .push((kind.name().to_owned(), amount));
        }
        for (town, taxes) in by_town {
            let Some(def) = content.catalog.towns().iter().find(|t| t.id == town) else {
                // Content changed under the report: the town is gone.
                warn!(%town, "taxes for a town that no longer exists: dropped");
                continue;
            };
            let (start, ceiling) = (def.treasury, def.ceiling);
            let repo = self.repo.clone();
            tokio::spawn(async move {
                match repo.town_collect(at, town.clone(), start, ceiling, taxes).await {
                    Ok(0) => {}
                    Ok(over) => info!(%town, over, "the treasury is full: the excess is destroyed"),
                    Err(e) => warn!(%town, error = %e, "taxes not saved"),
                }
            });
        }
    }
}
