//! Which tiles to draw and which to load (port of the quadtree walk in `src/world/World.ts`).
//!
//! Each frame the walk starts at the level-0 tiles, splits a tile when the eye is within
//! `detail` tile sizes of it and all four children are loaded (or failed), and asks for what is
//! missing, nearest and coarsest first. Level 2 keeps its roads and buildings drawn over its
//! level-3 children, which own none.

use std::collections::{HashMap, HashSet};

use crate::camera::Vec3;
use crate::format::{MAX_LEVEL, Manifest, TileKey};
use crate::math::{Aabb, Frustum};
use crate::scene::to_scene;

/// Where a tile is in its life.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TileState {
    Idle,
    Loading,
    /// Decoded, waiting for its meshes.
    Arrived,
    Ready,
    Failed,
}

/// What a frame draws and wants.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Selection {
    /// Tiles whose terrain draws.
    pub draw: Vec<TileKey>,
    /// Tiles whose roads and buildings draw.
    pub features: Vec<TileKey>,
    /// Tiles to load, with a priority (lower first).
    pub wanted: Vec<(TileKey, f64)>,
}

/// The quadtree's bookkeeping: which tiles exist, their state and their boxes.
pub struct Quadtree {
    exists: HashSet<TileKey>,
    roots: Vec<TileKey>,
    states: HashMap<TileKey, TileState>,
    /// Height ranges (scene y) of loaded tiles, for their boxes.
    heights: HashMap<TileKey, (f64, f64)>,
    /// How eagerly tiles refine: distance below which a tile splits, in tile sizes.
    pub detail: f64,
}

impl Quadtree {
    pub fn new(manifest: &Manifest) -> Quadtree {
        let exists: HashSet<TileKey> = manifest.keys().filter(|k| k.level <= MAX_LEVEL).collect();
        let mut roots: Vec<TileKey> = exists.iter().copied().filter(|k| k.level == 0).collect();
        roots.sort();
        Quadtree {
            exists,
            roots,
            states: HashMap::new(),
            heights: HashMap::new(),
            detail: 1.7,
        }
    }

    pub fn exists(&self, key: TileKey) -> bool {
        self.exists.contains(&key)
    }

    pub fn state(&self, key: TileKey) -> TileState {
        self.states.get(&key).copied().unwrap_or(TileState::Idle)
    }

    pub fn set_state(&mut self, key: TileKey, state: TileState) {
        if state == TileState::Idle {
            self.states.remove(&key);
            self.heights.remove(&key);
        } else {
            self.states.insert(key, state);
        }
    }

    /// Records a loaded tile's height range (sea level to its tallest roof).
    pub fn set_heights(&mut self, key: TileKey, low: f64, high: f64) {
        self.heights.insert(key, (low, high));
    }

    /// The tile's box in scene metres.
    pub fn bounds(&self, key: TileKey) -> Aabb {
        let size = key.size();
        let [x, y] = key.origin();
        let (low, high) = self.heights.get(&key).copied().unwrap_or((-40.0, 450.0));
        let a = to_scene(x, y, 0.0);
        let b = to_scene(x + size, y + size, 0.0);
        Aabb {
            min: [a[0].min(b[0]), low.min(0.0) - 10.0, a[2].min(b[2])],
            max: [a[0].max(b[0]), high.max(0.0) + 10.0, a[2].max(b[2])],
        }
    }

    /// The walk for a camera at `eye` (scene metres); `frustum` None selects regardless of view
    /// (prefetching a fly-to's destination).
    pub fn select(&self, eye: Vec3, frustum: Option<&Frustum>) -> Selection {
        let mut out = Selection::default();
        for &root in &self.roots {
            self.visit(root, eye, frustum, &mut out);
        }
        out
    }

    fn ready(&self, key: TileKey) -> bool {
        self.state(key) == TileState::Ready
    }

    fn want(&self, key: TileKey, priority: f64, out: &mut Selection) {
        if matches!(self.state(key), TileState::Idle | TileState::Loading) {
            out.wanted.push((key, priority));
        }
    }

    fn visit(&self, key: TileKey, eye: Vec3, frustum: Option<&Frustum>, out: &mut Selection) {
        let bounds = self.bounds(key);
        let distance = bounds.distance(eye);
        if !self.ready(key) {
            self.want(key, f64::from(key.level) * 2000.0 + distance, out);
            return;
        }
        if frustum.is_some_and(|f| !f.intersects(&bounds)) {
            return;
        }
        if self.splits(key, distance) && self.refine(key, eye, frustum, out) {
            return;
        }
        out.draw.push(key);
        out.features.push(key);
    }

    fn splits(&self, key: TileKey, distance: f64) -> bool {
        key.level < MAX_LEVEL && distance < key.size() * self.detail
    }

    /// Draws the children instead of `key` once all four are in; asks for the rest meanwhile.
    fn refine(
        &self,
        key: TileKey,
        eye: Vec3,
        frustum: Option<&Frustum>,
        out: &mut Selection,
    ) -> bool {
        let kids = key.children();
        if !kids.iter().all(|&k| self.exists(k)) {
            return false;
        }
        for &k in &kids {
            if !self.ready(k) {
                self.want(
                    k,
                    f64::from(k.level) * 2000.0 + self.bounds(k).distance(eye) - 500.0,
                    out,
                );
            }
        }
        if !kids
            .iter()
            .all(|&k| matches!(self.state(k), TileState::Ready | TileState::Failed))
        {
            return false;
        }
        // Level 2 keeps its roads and buildings over its level-3 children.
        if key.level == 2 {
            out.features.push(key);
        }
        for k in kids.into_iter().filter(|&k| self.ready(k)) {
            self.visit(k, eye, frustum, out);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest() -> Manifest {
        let mut tiles = vec![vec!["0/0_0".to_string()], vec![], vec![], vec![]];
        for k in TileKey::new(0, 0, 0).children() {
            tiles[1].push(k.name());
        }
        Manifest::parse(&format!(
            r#"{{"version":"t","maxLevel":3,"tiles":{},"regions":[],"heights":{{"min":0,"max":10}}}}"#,
            serde_json_tiles(&tiles)
        ))
        .unwrap()
    }

    fn serde_json_tiles(tiles: &[Vec<String>]) -> String {
        let levels: Vec<String> = tiles
            .iter()
            .map(|l| {
                format!(
                    "[{}]",
                    l.iter()
                        .map(|k| format!("\"{k}\""))
                        .collect::<Vec<_>>()
                        .join(",")
                )
            })
            .collect();
        format!("[{}]", levels.join(","))
    }

    #[test]
    fn the_root_loads_first_then_children_near_the_eye() {
        let mut q = Quadtree::new(&manifest());
        let root = TileKey::new(0, 0, 0);
        let centre = q.bounds(root);
        let eye = [
            (centre.min[0] + centre.max[0]) / 2.0,
            300.0,
            (centre.min[2] + centre.max[2]) / 2.0,
        ];
        let first = q.select(eye, None);
        assert_eq!(first.wanted, vec![(root, 0.0)]);
        assert!(first.draw.is_empty());
        q.set_state(root, TileState::Ready);
        let second = q.select(eye, None);
        assert_eq!(
            second.draw,
            vec![root],
            "the root draws until its children are in"
        );
        assert_eq!(second.wanted.len(), 4);
        for k in root.children() {
            q.set_state(k, TileState::Ready);
        }
        let third = q.select(eye, None);
        assert_eq!(third.draw.len(), 4);
        assert!(third.wanted.is_empty());
    }

    #[test]
    fn a_far_eye_keeps_the_root() {
        let mut q = Quadtree::new(&manifest());
        q.set_state(TileKey::new(0, 0, 0), TileState::Ready);
        let s = q.select([90000.0, 300.0, 90000.0], None);
        assert_eq!(s.draw, vec![TileKey::new(0, 0, 0)]);
        assert!(s.wanted.is_empty());
    }
}
