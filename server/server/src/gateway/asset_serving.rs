//! Art and sound for clients: the manifest after login, the files they ask
//! for, and the new manifest when `assets/` changes ([D112](../../../docs/decisions.md)).

use super::*;

/// Asset bytes one connection may fetch: the game's art once over, and then
/// some. A client that asks for more is not served.
const ASSET_BUDGET: u64 = 512 * 1024 * 1024;

impl Gateway {
    /// The list of files, and every change to it from now on.
    pub(super) fn send_asset_manifest(&mut self, c: ConnectionId) {
        let Some(conn) = self.conns.get_mut(&c) else {
            return;
        };
        conn.wants_assets = true;
        for frame in &self.cfg.assets.frames {
            self.net.send(c, frame.clone());
        }
    }

    /// The files at `indexes` of the manifest `hash`, one after another. A
    /// hash that is not the current one is ignored: the client has already
    /// been sent the new manifest.
    pub(super) fn send_assets(&mut self, c: ConnectionId, hash: u64, indexes: &[u16]) {
        if hash != self.cfg.assets.hash || indexes.len() > protocol::MAX_ASSET_REQUEST {
            return;
        }
        let Some(conn) = self.conns.get_mut(&c) else {
            return;
        };
        for &i in indexes {
            if conn.asset_bytes >= ASSET_BUDGET {
                warn!(conn = ?c, "asset budget used up: no more files for this connection");
                return;
            }
            for msg in self.cfg.assets.file_frames(i) {
                let mut buf = Vec::new();
                if protocol::encode(&msg, &mut buf).is_err() {
                    continue;
                }
                conn.asset_bytes += buf.len() as u64;
                self.net.send(c, Bytes::from(buf));
            }
        }
    }

    /// `assets/` changed: everyone who asked for the manifest gets the new one.
    pub(super) fn on_assets_changed(&mut self, set: crate::assets::AssetSet) {
        self.cfg.assets = set;
        for (&c, conn) in &self.conns {
            if conn.wants_assets && matches!(conn.phase, Phase::Authenticated | Phase::InZone(_)) {
                for frame in &self.cfg.assets.frames {
                    self.net.send(c, frame.clone());
                }
            }
        }
    }
}
