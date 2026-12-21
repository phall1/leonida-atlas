//! Ground heights under the camera, from the finest loaded tile. The renderer fills it as tiles
//! arrive and the camera controls read it; both hold a clone of the same handle.

use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use crate::format::{MAX_LEVEL, ORIGIN, Tile, TileKey, tile_size};
use crate::scene::to_game;

#[derive(Clone, Default)]
pub struct Ground {
    tiles: Arc<RwLock<HashMap<TileKey, Arc<Tile>>>>,
}

impl Ground {
    /// Ground height (scene y) under scene (x, z), from the finest loaded tile; 0 (the sea) when
    /// nothing there is loaded, and never below the sea.
    pub fn at(&self, sx: f64, sz: f64) -> f64 {
        let [gx, gy] = to_game(sx, sz);
        let Ok(tiles) = self.tiles.read() else {
            return 0.0;
        };
        for level in (0..=MAX_LEVEL).rev() {
            let size = tile_size(level);
            let (col, row) = (
                ((gx - ORIGIN[0]) / size).floor(),
                ((gy - ORIGIN[1]) / size).floor(),
            );
            if col < 0.0 || row < 0.0 {
                return 0.0;
            }
            if let Some(tile) = tiles.get(&TileKey::new(level, col as u32, row as u32)) {
                return f64::from(tile.height_at(gx, gy)).max(0.0);
            }
        }
        0.0
    }

    pub fn insert(&self, tile: Arc<Tile>) {
        if let Ok(mut tiles) = self.tiles.write() {
            tiles.insert(tile.key, tile);
        }
    }

    pub fn remove(&self, key: TileKey) {
        if let Ok(mut tiles) = self.tiles.write() {
            tiles.remove(&key);
        }
    }

    /// The tiles loaded now, for picking.
    pub fn tiles(&self) -> Vec<Arc<Tile>> {
        self.tiles
            .read()
            .map(|t| t.values().cloned().collect())
            .unwrap_or_default()
    }

    pub fn len(&self) -> usize {
        self.tiles.read().map(|t| t.len()).unwrap_or(0)
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}
