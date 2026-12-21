//! Shortest driving routes over the road graph read from the game files,
//! with A* on straight-line distance. A port of `src/atlas/Roads.ts`; the
//! heap and the scan orders are the same, so equal-cost ties resolve the same.

use crate::model::{Point, RoadGraphData};
use std::collections::HashMap;
use std::sync::Mutex;

const CELL: f64 = 250.0;
const MAX_RING: i32 = 40;

/// A binary min-heap keyed by f64, sifting exactly as the TypeScript one.
#[derive(Default)]
struct MinHeap {
    ids: Vec<u32>,
    keys: Vec<f64>,
}

impl MinHeap {
    fn push(&mut self, id: u32, key: f64) {
        let mut i = self.ids.len();
        self.ids.push(id);
        self.keys.push(key);
        while i > 0 {
            let parent = (i - 1) >> 1;
            if self.keys[parent] <= key {
                break;
            }
            self.ids[i] = self.ids[parent];
            self.keys[i] = self.keys[parent];
            i = parent;
        }
        self.ids[i] = id;
        self.keys[i] = key;
    }

    fn pop(&mut self) -> Option<u32> {
        let top = *self.ids.first()?;
        let last_id = self.ids.pop()?;
        let last_key = self.keys.pop()?;
        let n = self.ids.len();
        if n == 0 {
            return Some(top);
        }
        let mut i = 0;
        loop {
            let l = 2 * i + 1;
            if l >= n {
                break;
            }
            let r = l + 1;
            let c = if r < n && self.keys[r] < self.keys[l] {
                r
            } else {
                l
            };
            if self.keys[c] >= last_key {
                break;
            }
            self.ids[i] = self.ids[c];
            self.keys[i] = self.keys[c];
            i = c;
        }
        self.ids[i] = last_id;
        self.keys[i] = last_key;
        Some(top)
    }
}

/// A route: road distance plus the straight connectors at both ends.
#[derive(Clone, Debug, PartialEq)]
pub struct RouteResult {
    pub distance: f64,
    pub path: Vec<[f64; 2]>,
    /// How far the endpoints are from the nearest road, in metres.
    pub off_road: f64,
}

struct Scratch {
    g: Vec<f64>,
    /// The straight-line distance to the goal, set when a node is first seen.
    h: Vec<f64>,
    prev: Vec<i32>,
    seen: Vec<u32>,
    closed: Vec<u32>,
    generation: u32,
}

/// The road graph, ready for routing.
pub struct Roads {
    x: Vec<f64>,
    y: Vec<f64>,
    /// Whether the node has an outgoing edge in the source graph.
    linked: Vec<bool>,
    offsets: Vec<u32>,
    targets: Vec<u32>,
    /// The length of each edge in `targets`, so a search computes none of them.
    lengths: Vec<f64>,
    /// Connected component per node: a route between components is answered at once.
    component: Vec<u32>,
    grid: HashMap<(i32, i32), Vec<u32>>,
    scratch: Mutex<Scratch>,
}

/// The grid cell of a coordinate, clamped so that ring offsets never overflow.
fn cell(v: f64) -> i32 {
    (v / CELL).floor().clamp(-1e6, 1e6) as i32
}

impl Roads {
    pub fn new(graph: &RoadGraphData) -> Roads {
        let n = graph.xy.len() / 2;
        let x: Vec<f64> = (0..n).map(|i| f64::from(graph.xy[2 * i]) / 10.0).collect();
        let y: Vec<f64> = (0..n)
            .map(|i| f64::from(graph.xy[2 * i + 1]) / 10.0)
            .collect();
        let mut grid: HashMap<(i32, i32), Vec<u32>> = HashMap::new();
        for i in 0..n {
            grid.entry((cell(x[i]), cell(y[i])))
                .or_default()
                .push(i as u32);
        }
        let linked = (0..n)
            .map(|u| graph.offsets[u + 1] > graph.offsets[u])
            .collect();
        let (offsets, targets) = both_directions(graph, n);
        let lengths = edge_lengths(&x, &y, &offsets, &targets);
        let component = components(&offsets, &targets);
        let scratch = Scratch {
            g: vec![0.0; n],
            h: vec![0.0; n],
            prev: vec![-1; n],
            seen: vec![0; n],
            closed: vec![0; n],
            generation: 0,
        };
        Roads {
            x,
            y,
            linked,
            offsets,
            targets,
            lengths,
            component,
            grid,
            scratch: Mutex::new(scratch),
        }
    }

    pub fn node_count(&self) -> usize {
        self.x.len()
    }

    /// Nearest node that has at least one edge, searched in growing rings.
    pub fn nearest_node(&self, px: f64, py: f64) -> Option<(u32, f64)> {
        let (cx, cy) = (cell(px), cell(py));
        let mut best: Option<(u32, f64)> = None;
        for ring in 0..=MAX_RING {
            for i in -ring..=ring {
                for j in -ring..=ring {
                    if i.abs().max(j.abs()) != ring {
                        continue;
                    }
                    self.scan_cell(
                        (cx.saturating_add(i), cy.saturating_add(j)),
                        px,
                        py,
                        &mut best,
                    );
                }
            }
            // Anything in a further ring is at least ring * CELL away.
            if best.is_some_and(|(_, d)| d <= f64::from(ring) * CELL) {
                break;
            }
        }
        best
    }

    fn scan_cell(&self, key: (i32, i32), px: f64, py: f64, best: &mut Option<(u32, f64)>) {
        let Some(nodes) = self.grid.get(&key) else {
            return;
        };
        for &node in nodes {
            if !self.linked[node as usize] {
                continue;
            }
            let d = crate::geo::hypot(self.x[node as usize] - px, self.y[node as usize] - py);
            if best.is_none_or(|(_, bd)| d < bd) {
                *best = Some((node, d));
            }
        }
    }

    /// The shortest road route between two points, if a road connects them.
    pub fn route(&self, from: Point, to: Point) -> Option<RouteResult> {
        let (start, start_off) = self.nearest_node(from.x, from.y)?;
        let (goal, goal_off) = self.nearest_node(to.x, to.y)?;
        if self.component[start as usize] != self.component[goal as usize] {
            return None;
        }
        let mut s = self
            .scratch
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let generation = next_generation(&mut s);
        self.search(&mut s, generation, start as usize, goal as usize);
        if s.seen[goal as usize] != generation {
            return None;
        }
        let mut path = Vec::new();
        let mut v = goal as i32;
        while v != -1 {
            path.push([self.x[v as usize], self.y[v as usize]]);
            v = s.prev[v as usize];
        }
        path.reverse();
        Some(RouteResult {
            distance: s.g[goal as usize] + start_off + goal_off,
            path,
            off_road: start_off.max(goal_off),
        })
    }

    fn search(&self, s: &mut Scratch, generation: u32, start: usize, goal: usize) {
        let (gx, gy) = (self.x[goal], self.y[goal]);
        let mut heap = MinHeap::default();
        s.g[start] = 0.0;
        s.h[start] = crate::geo::hypot(self.x[start] - gx, self.y[start] - gy);
        s.prev[start] = -1;
        s.seen[start] = generation;
        heap.push(start as u32, s.h[start]);
        while let Some(u) = heap.pop() {
            let u = u as usize;
            if u == goal {
                break;
            }
            if s.closed[u] == generation {
                continue;
            }
            s.closed[u] = generation;
            self.relax(s, generation, u, (gx, gy), &mut heap);
        }
    }

    fn relax(
        &self,
        s: &mut Scratch,
        generation: u32,
        u: usize,
        goal: (f64, f64),
        heap: &mut MinHeap,
    ) {
        let gu = s.g[u];
        for e in self.offsets[u] as usize..self.offsets[u + 1] as usize {
            let v = self.targets[e] as usize;
            if s.closed[v] == generation {
                continue;
            }
            let cost = gu + self.lengths[e];
            let first = s.seen[v] != generation;
            if first {
                s.h[v] = crate::geo::hypot(self.x[v] - goal.0, self.y[v] - goal.1);
            }
            if first || cost < s.g[v] {
                s.seen[v] = generation;
                s.g[v] = cost;
                s.prev[v] = u as i32;
                heap.push(v as u32, cost + s.h[v]);
            }
        }
    }
}

fn next_generation(s: &mut Scratch) -> u32 {
    if s.generation == u32::MAX {
        s.seen.fill(0);
        s.closed.fill(0);
        s.generation = 0;
    }
    s.generation += 1;
    s.generation
}

/// One flat adjacency table holding both directions, outgoing edges first.
fn both_directions(graph: &RoadGraphData, n: usize) -> (Vec<u32>, Vec<u32>) {
    let mut incoming = vec![0u32; n];
    for &v in &graph.targets {
        incoming[v as usize] += 1;
    }
    let mut offsets = vec![0u32; n + 1];
    for u in 0..n {
        offsets[u + 1] = offsets[u] + (graph.offsets[u + 1] - graph.offsets[u]) + incoming[u];
    }
    let mut targets = vec![0u32; 2 * graph.targets.len()];
    let mut cursor = offsets.clone();
    let out_edges =
        |u: usize| &graph.targets[graph.offsets[u] as usize..graph.offsets[u + 1] as usize];
    for u in 0..n {
        for &v in out_edges(u) {
            targets[cursor[u] as usize] = v;
            cursor[u] += 1;
        }
    }
    for u in 0..n {
        for &v in out_edges(u) {
            targets[cursor[v as usize] as usize] = u as u32;
            cursor[v as usize] += 1;
        }
    }
    (offsets, targets)
}

/// The length of every edge, in the order of `targets`.
fn edge_lengths(x: &[f64], y: &[f64], offsets: &[u32], targets: &[u32]) -> Vec<f64> {
    let mut lengths = Vec::with_capacity(targets.len());
    for u in 0..offsets.len() - 1 {
        for &v in &targets[offsets[u] as usize..offsets[u + 1] as usize] {
            lengths.push(crate::geo::hypot(
                x[u] - x[v as usize],
                y[u] - y[v as usize],
            ));
        }
    }
    lengths
}

/// Labels each node with its connected component (edges go both ways).
fn components(offsets: &[u32], targets: &[u32]) -> Vec<u32> {
    let n = offsets.len() - 1;
    let mut component = vec![u32::MAX; n];
    let mut stack = Vec::new();
    for root in 0..n {
        if component[root] != u32::MAX {
            continue;
        }
        component[root] = root as u32;
        stack.push(root);
        while let Some(u) = stack.pop() {
            for &v in &targets[offsets[u] as usize..offsets[u + 1] as usize] {
                if component[v as usize] == u32::MAX {
                    component[v as usize] = root as u32;
                    stack.push(v as usize);
                }
            }
        }
    }
    component
}

/// Douglas–Peucker, so a 900-node route draws as a light polyline.
pub fn simplify(points: &[[f64; 2]], tolerance: f64) -> Vec<[f64; 2]> {
    if points.len() <= 2 {
        return points.to_vec();
    }
    let mut keep = vec![false; points.len()];
    keep[0] = true;
    keep[points.len() - 1] = true;
    let mut stack = vec![(0usize, points.len() - 1)];
    while let Some((a, b)) = stack.pop() {
        let (index, max) = farthest(points, a, b);
        if max > tolerance && index > 0 {
            keep[index] = true;
            stack.push((a, index));
            stack.push((index, b));
        }
    }
    points
        .iter()
        .zip(keep)
        .filter(|(_, k)| *k)
        .map(|(p, _)| *p)
        .collect()
}

fn farthest(points: &[[f64; 2]], a: usize, b: usize) -> (usize, f64) {
    let [ax, ay] = points[a];
    let [bx, by] = points[b];
    let len = crate::geo::hypot(bx - ax, by - ay);
    let len = if len == 0.0 { 1.0 } else { len };
    let mut max = 0.0;
    let mut index = 0;
    for (i, &[px, py]) in points.iter().enumerate().take(b).skip(a + 1) {
        let d = ((by - ay) * px - (bx - ax) * py + bx * ay - by * ax).abs() / len;
        if d > max {
            max = d;
            index = i;
        }
    }
    (index, max)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simplify_keeps_corners_and_drops_collinear_points() {
        let line = [[0.0, 0.0], [1.0, 0.0], [2.0, 0.0], [2.0, 5.0]];
        assert_eq!(
            simplify(&line, 0.5),
            vec![[0.0, 0.0], [2.0, 0.0], [2.0, 5.0]]
        );
    }

    #[test]
    fn far_off_points_find_no_node_without_overflowing() {
        let graph = RoadGraphData {
            xy: vec![0, 0, 100, 0],
            offsets: vec![0, 1, 1],
            targets: vec![1],
            ..RoadGraphData::default()
        };
        let roads = Roads::new(&graph);
        assert_eq!(roads.nearest_node(1.0, 0.0).map(|(node, _)| node), Some(0));
        for far in [f64::MAX, f64::MIN, 1e300, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(roads.nearest_node(far, far), None, "{far}");
            assert_eq!(roads.nearest_node(far, 0.0), None, "{far}");
        }
    }
}
