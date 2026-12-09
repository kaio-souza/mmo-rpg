//! The Effects screen: `assets/effects.ron` (the bursts of particles and
//! which one shows for each event and technique). Saving goes through
//! `defs::EffectConfig::check`, like `validate`.

use defs::EffectConfig;
use serde_json::{Value, json};
use std::path::Path;

/// Everything the screen shows: the file, the events the client fires,
/// the techniques of the content, the limits of a burst and the warnings.
pub fn overview(assets: &Path, content: &[(String, String)]) -> Result<Value, String> {
    let config = defs::read_effects(assets)?;
    let (techniques, _) = crate::sounds::content_ids(content);
    let warnings = config.check_refs(techniques.iter().map(String::as_str));
    Ok(json!({
        "config": config,
        "events": defs::EFFECT_EVENTS,
        "techniques": techniques,
        "warnings": warnings,
        "limits": {
            "count": defs::MAX_BURST_COUNT,
            "colors": defs::MAX_BURST_COLORS,
            "size": defs::MAX_BURST_SIZE,
            "speed": defs::MAX_BURST_SPEED,
            "rise": defs::MAX_BURST_RISE,
            "gravity": defs::MAX_BURST_GRAVITY,
            "life": defs::BURST_LIFE,
            "travel": defs::MAX_BOLT_TRAVEL,
        },
    }))
}

/// Writes the whole `effects.ron` in the fixed layout; refuses on any error.
pub fn save(assets: &Path, config: &EffectConfig) -> Result<(), String> {
    let errs = config.check();
    if !errs.is_empty() {
        return Err(errs.join(" · "));
    }
    std::fs::create_dir_all(assets).map_err(|e| e.to_string())?;
    crate::looks::write(&assets.join("effects.ron"), &config.to_ron())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn real() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/everyday-system/assets")
    }

    #[test]
    fn the_overview_lists_events_and_the_shipped_bursts() {
        let content = vec![("techniques/fireball.ron".to_owned(), String::new())];
        let v = overview(&real(), &content).unwrap();
        assert_eq!(v["events"].as_array().unwrap().len(), defs::EFFECT_EVENTS.len());
        assert!(v["config"]["bursts"].get("spark").is_some());
        // Warnings depend on the content sample given; they must be a list.
        assert!(v["warnings"].as_array().is_some());
    }

    #[test]
    fn saving_checks_the_file_first() {
        let dir = std::env::temp_dir().join(format!("editor-effects-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut c = EffectConfig::default();
        c.events.insert("hit".into(), "missing".into());
        assert!(save(&dir, &c).unwrap_err().contains("no burst"));
        c.events.clear();
        save(&dir, &c).unwrap();
        assert_eq!(defs::read_effects(&dir).unwrap(), c);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
