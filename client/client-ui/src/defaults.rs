//! A game's asset, or the kit's default when the game has none: the game's
//! file always wins ([`kit`]).

use std::path::Path;

/// The bytes of `rel` (`themes/isekai.ron`) in the game's `assets` folder,
/// else the kit's default file.
pub fn read(assets: &Path, rel: &str) -> Option<Vec<u8>> {
    client_files::read(assets.join(rel))
        .ok()
        .or_else(|| kit::file(rel).map(<[u8]>::to_vec))
}

/// The same as text.
pub fn read_to_string(assets: &Path, rel: &str) -> Option<String> {
    read(assets, rel).and_then(|b| String::from_utf8(b).ok())
}
