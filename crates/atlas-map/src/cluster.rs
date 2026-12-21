//! Gathering crowded marks on screen: results into count discs, and highlight blips so they
//! never pile up. Pure functions over screen positions.

use std::collections::HashMap;

/// Screen points closer than a radius, as one group.
#[derive(Clone, Debug, PartialEq)]
pub struct Cluster {
    /// Indices into the input, in input order; the first is the seed.
    pub members: Vec<usize>,
    /// The members' mean position.
    pub x: f64,
    pub y: f64,
}

/// Groups screen points that sit closer than `radius`, greedily in their order (the first, most
/// important, point seeds the first group). Points that aren't finite are skipped.
pub fn cluster(points: &[[f64; 2]], radius: f64) -> Vec<Cluster> {
    let mut out: Vec<Cluster> = Vec::new();
    let mut cells: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    let key = |v: f64| (v / radius).floor() as i64;
    for (i, &[x, y]) in points.iter().enumerate() {
        if !x.is_finite() || !y.is_finite() {
            continue;
        }
        let (cx, cy) = (key(x), key(y));
        let near = |c: &usize| {
            let seed = points[out[*c].members[0]];
            (seed[0] - x).hypot(seed[1] - y) < radius
        };
        let joined = (-1..=1)
            .flat_map(|dx| (-1..=1).map(move |dy| (cx + dx, cy + dy)))
            .find_map(|k| {
                cells
                    .get(&k)
                    .and_then(|list| list.iter().copied().find(near))
            });
        if let Some(c) = joined {
            let g = &mut out[c];
            g.members.push(i);
            let n = g.members.len() as f64;
            g.x += (x - g.x) / n;
            g.y += (y - g.y) / n;
            continue;
        }
        cells.entry((cx, cy)).or_default().push(out.len());
        out.push(Cluster {
            members: vec![i],
            x,
            y,
        });
    }
    out
}

/// Space taken on screen by marks already shown: a free spot is one no taken mark is within
/// `radius` of.
pub struct Occupancy {
    radius: f64,
    cells: HashMap<(i64, i64), Vec<[f64; 2]>>,
}

impl Occupancy {
    pub fn new(radius: f64) -> Occupancy {
        Occupancy {
            radius: radius.max(1e-3),
            cells: HashMap::new(),
        }
    }

    fn key(&self, v: f64) -> i64 {
        (v / self.radius).floor() as i64
    }

    pub fn take(&mut self, p: [f64; 2]) {
        let k = (self.key(p[0]), self.key(p[1]));
        self.cells.entry(k).or_default().push(p);
    }

    pub fn is_free(&self, p: [f64; 2]) -> bool {
        let (cx, cy) = (self.key(p[0]), self.key(p[1]));
        (-1..=1)
            .flat_map(|dx| (-1..=1).map(move |dy| (cx + dx, cy + dy)))
            .all(|k| {
                self.cells.get(&k).is_none_or(|list| {
                    list.iter()
                        .all(|q| (q[0] - p[0]).hypot(q[1] - p[1]) >= self.radius)
                })
            })
    }

    /// Takes the spot if it is free; returns whether it was.
    pub fn claim(&mut self, p: [f64; 2]) -> bool {
        let free = self.is_free(p);
        if free {
            self.take(p);
        }
        free
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clusters_gather_close_points_in_order_and_average_their_centre() {
        let pts = [
            [100.0, 100.0],
            [110.0, 100.0],
            [300.0, 300.0],
            [104.0, 120.0],
            [f64::NAN, 0.0],
        ];
        let groups = cluster(&pts, 30.0);
        assert_eq!(
            groups.iter().map(|g| g.members.clone()).collect::<Vec<_>>(),
            vec![vec![0, 1, 3], vec![2]]
        );
        assert!((groups[0].x - (100.0 + 110.0 + 104.0) / 3.0).abs() < 1e-6);
        assert!((groups[0].y - (100.0 + 100.0 + 120.0) / 3.0).abs() < 1e-6);
    }

    #[test]
    fn occupancy_keeps_marks_a_radius_apart() {
        let mut o = Occupancy::new(10.0);
        assert!(o.claim([0.0, 0.0]));
        assert!(!o.claim([5.0, 5.0]));
        assert!(o.claim([12.0, 0.0]));
        assert!(!o.is_free([-9.0, 0.0]));
    }
}
