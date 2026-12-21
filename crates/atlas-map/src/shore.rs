//! The shore field the water shades by: the land mask over the basemap's box, blurred three
//! times (red narrow, for the glow along the shoreline; green wide, for the shallows; blue
//! widest, the wide one blurred again three times, for the shelf where the sea deepens). Ported from
//! `buildShore` in `src/web/engine/gl.ts`, which blurs on the GPU; this does it once on the CPU
//! when the basemap arrives (a few tens of milliseconds) so the renderer needs no extra passes.

use crate::basemap::Basemap;

/// Texels per side.
pub const SIZE: usize = 512;
/// Metres of open sea kept round the island's box.
const MARGIN: f64 = 1200.0;
/// Kernel half-width in texels, and the two Gaussians' `2σ²` (as `gl.ts`'s `BLUR_FS`).
const TAPS: i32 = 28;
const NARROW: f32 = 4.5;
const WIDE: f32 = 162.0;

/// The field: `SIZE²` texels of `[narrow, wide, shelf, 255]`, row 0 at `min.1` (south).
#[derive(Clone, Debug, PartialEq)]
pub struct ShoreField {
    /// The box's south-west corner and size, metres from the basemap's origin.
    pub min: [f32; 2],
    pub extent: [f32; 2],
    pub texels: Vec<[u8; 4]>,
}

impl ShoreField {
    pub fn new(map: &Basemap) -> ShoreField {
        let b = map.bounds;
        let min = [
            (b.min_x - MARGIN - map.origin.0) as f32,
            (b.min_y - MARGIN - map.origin.1) as f32,
        ];
        let extent = [
            (b.max_x - b.min_x + 2.0 * MARGIN) as f32,
            (b.max_y - b.min_y + 2.0 * MARGIN) as f32,
        ];
        let mask = rasterise(map, min, extent);
        let narrow_x = blur(&mask, [1, 0], NARROW);
        let wide_x = blur(&mask, [1, 0], WIDE);
        let narrow = blur(&narrow_x, [0, 1], NARROW);
        let wide = blur(&wide_x, [0, 1], WIDE);
        let mut shelf = wide.clone();
        for _ in 0..3 {
            shelf = box_blur(&box_blur(&shelf, [1, 0]), [0, 1]);
        }
        let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        let texels = narrow
            .iter()
            .zip(&wide)
            .zip(&shelf)
            .map(|((&n, &w), &s)| [byte(n), byte(w), byte(s), 255])
            .collect();
        ShoreField {
            min,
            extent,
            texels,
        }
    }

    /// The field at a point (metres from the origin), nearest texel; zero outside.
    pub fn at(&self, x: f32, y: f32) -> [u8; 4] {
        let (u, v) = (
            (x - self.min[0]) / self.extent[0],
            (y - self.min[1]) / self.extent[1],
        );
        if !(0.0..1.0).contains(&u) || !(0.0..1.0).contains(&v) {
            return [0, 0, 0, 0];
        }
        self.texels[(v * SIZE as f32) as usize * SIZE + (u * SIZE as f32) as usize]
    }
}

/// Land is 1, sea 0, sampled at texel centres.
fn rasterise(map: &Basemap, min: [f32; 2], extent: [f32; 2]) -> Vec<f32> {
    let mut mask = vec![0.0f32; SIZE * SIZE];
    let scale = [SIZE as f32 / extent[0], SIZE as f32 / extent[1]];
    let p = &map.land.positions;
    let texel = |q: [f32; 2]| [(q[0] - min[0]) * scale[0], (q[1] - min[1]) * scale[1]];
    for t in map.land.indices.as_chunks::<3>().0 {
        let [a, b, c] = [
            texel(p[t[0] as usize]),
            texel(p[t[1] as usize]),
            texel(p[t[2] as usize]),
        ];
        let area = edge(a, b, c);
        if area.abs() < 1e-9 {
            continue;
        }
        let lo = |i: usize| (a[i].min(b[i]).min(c[i]).floor().max(0.0)) as usize;
        let hi = |i: usize| (a[i].max(b[i]).max(c[i]).ceil().min(SIZE as f32)) as usize;
        for y in lo(1)..hi(1) {
            for x in lo(0)..hi(0) {
                let q = [x as f32 + 0.5, y as f32 + 0.5];
                let (w0, w1, w2) = (
                    edge(b, c, q) / area,
                    edge(c, a, q) / area,
                    edge(a, b, q) / area,
                );
                if w0 >= 0.0 && w1 >= 0.0 && w2 >= 0.0 {
                    mask[y * SIZE + x] = 1.0;
                }
            }
        }
    }
    mask
}

fn edge(a: [f32; 2], b: [f32; 2], q: [f32; 2]) -> f32 {
    (b[0] - a[0]) * (q[1] - a[1]) - (b[1] - a[1]) * (q[0] - a[0])
}

/// Texels either side the shelf's box blur averages; three passes make it near Gaussian.
const SHELF: i32 = 22;

/// One axis of a box blur of half-width `SHELF`, clamped at the edges, with a running sum so
/// its cost doesn't grow with the width.
fn box_blur(src: &[f32], dir: [usize; 2]) -> Vec<f32> {
    let mut out = vec![0.0f32; src.len()];
    let last = SIZE as i32 - 1;
    let n = (2 * SHELF + 1) as f32;
    for line in 0..SIZE {
        let at = |i: i32| {
            let i = i.clamp(0, last) as usize;
            if dir[0] == 1 {
                line * SIZE + i
            } else {
                i * SIZE + line
            }
        };
        let mut sum: f32 = (-SHELF..=SHELF).map(|i| src[at(i)]).sum();
        for i in 0..SIZE as i32 {
            out[at(i)] = sum / n;
            sum += src[at(i + SHELF + 1)] - src[at(i - SHELF)];
        }
    }
    out
}

/// One axis of a normalised Gaussian, clamped at the edges.
fn blur(src: &[f32], dir: [usize; 2], two_sigma_sq: f32) -> Vec<f32> {
    let weights: Vec<f32> = (-TAPS..=TAPS)
        .map(|i| (-(i * i) as f32 / two_sigma_sq).exp())
        .collect();
    let total: f32 = weights.iter().sum();
    let mut out = vec![0.0f32; src.len()];
    let last = SIZE as i32 - 1;
    for y in 0..SIZE {
        for x in 0..SIZE {
            let mut sum = 0.0;
            for (k, w) in weights.iter().enumerate() {
                let d = k as i32 - TAPS;
                let (sx, sy) = (
                    (x as i32 + d * dir[0] as i32).clamp(0, last),
                    (y as i32 + d * dir[1] as i32).clamp(0, last),
                );
                sum += src[sy as usize * SIZE + sx as usize] * w;
            }
            out[y * SIZE + x] = sum / total;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::basemap::Mesh;
    use crate::camera::Bounds;

    #[test]
    fn land_is_bright_and_the_open_sea_dark() {
        let s = 2000.0f32;
        let map = Basemap {
            origin: (0.0, 0.0),
            quant: 0.5,
            bounds: Bounds::new(-4000.0, -4000.0, 4000.0, 4000.0),
            land: Mesh {
                positions: vec![[-s, -s], [s, -s], [s, s], [-s, s]],
                indices: vec![0, 1, 2, 0, 2, 3],
            },
            ..Basemap::default()
        };
        let field = ShoreField::new(&map);
        assert_eq!(field.at(0.0, 0.0), [255, 255, 255, 255], "deep inland");
        let shore = field.at(s + 15.0, 0.0);
        assert!(
            shore[0] > 20 && shore[0] < 200,
            "just offshore glows: {shore:?}"
        );
        assert!(
            field.at(s + 200.0, 0.0)[1] > 20,
            "the shallows reach further"
        );
        let shelf = field.at(s + 900.0, 0.0);
        assert!(shelf[2] > shelf[1], "the shelf reaches furthest: {shelf:?}");
        assert_eq!(field.at(4900.0, 4900.0)[..2], [0, 0], "open sea");
    }
}
