//! The camera, as pure values: a point on the ground (game metres, x east, y north), a zoom
//! (MapLibre-compatible, so zoom 12 here is zoom 12 there), a pitch from straight down (0) to a
//! low angle, and a bearing (radians clockwise from north: the compass direction at the top).
//! The viewport is in CSS pixels (Rune points). Every move returns a new camera.

use std::f64::consts::PI;

/// Pixels per metre at zoom 0: 512 px per 360 degrees of 111,319.49 m.
const K: f64 = 512.0 / (360.0 * 111_319.490_793);
/// MapLibre's 36.87 degrees.
pub const FOV: f64 = 0.643_501_108_793_284_4;
pub const MIN_ZOOM: f64 = 9.0;
pub const MAX_ZOOM: f64 = 19.5;
/// About 63 degrees.
pub const MAX_PITCH: f64 = 1.1;

/// A box on the ground, in game metres.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bounds {
    pub min_x: f64,
    pub min_y: f64,
    pub max_x: f64,
    pub max_y: f64,
}

impl Bounds {
    pub const fn new(min_x: f64, min_y: f64, max_x: f64, max_y: f64) -> Bounds {
        Bounds {
            min_x,
            min_y,
            max_x,
            max_y,
        }
    }

    /// The smallest box around `points`; None when there are none.
    pub fn around(points: impl IntoIterator<Item = (f64, f64)>) -> Option<Bounds> {
        points.into_iter().fold(None, |b, (x, y)| {
            let b = b.unwrap_or(Bounds::new(x, y, x, y));
            Some(Bounds::new(
                b.min_x.min(x),
                b.min_y.min(y),
                b.max_x.max(x),
                b.max_y.max(y),
            ))
        })
    }

    pub fn grow(self, by: f64) -> Bounds {
        Bounds::new(
            self.min_x - by,
            self.min_y - by,
            self.max_x + by,
            self.max_y + by,
        )
    }

    pub fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.min_x && x <= self.max_x && y >= self.min_y && y <= self.max_y
    }

    pub fn centre(&self) -> (f64, f64) {
        (
            (self.min_x + self.max_x) / 2.0,
            (self.min_y + self.max_y) / 2.0,
        )
    }
}

/// Space the page draws over the map (a panel, a sheet), in CSS pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Padding {
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
    pub left: f64,
}

impl Padding {
    pub const fn new(top: f64, right: f64, bottom: f64, left: f64) -> Padding {
        Padding {
            top,
            right,
            bottom,
            left,
        }
    }
}

/// Where the camera is and what it looks at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    pub x: f64,
    pub y: f64,
    pub zoom: f64,
    pub pitch: f64,
    pub bearing: f64,
    /// Viewport in CSS pixels.
    pub width: f64,
    pub height: f64,
}

impl Default for Camera {
    fn default() -> Self {
        Camera {
            x: 0.0,
            y: 0.0,
            zoom: 11.0,
            pitch: 0.0,
            bearing: 0.0,
            width: 1.0,
            height: 1.0,
        }
    }
}

/// An angle in (-π, π].
pub fn wrap_angle(a: f64) -> f64 {
    let t = (a + PI) % (2.0 * PI);
    (if t <= 0.0 { t + 2.0 * PI } else { t }) - PI
}

/// The shortest turn from `from` to `to`.
pub fn angle_delta(from: f64, to: f64) -> f64 {
    wrap_angle(to - from)
}

/// CSS pixels per metre at a zoom.
pub fn scale_at(zoom: f64) -> f64 {
    2f64.powf(zoom) * K
}

/// The zoom at which a metre is `scale` CSS pixels.
pub fn zoom_for(scale: f64) -> f64 {
    (scale / K).log2()
}

impl Camera {
    /// A camera over (x, y) at `zoom`, straight down, north up, in a viewport.
    pub fn new(x: f64, y: f64, zoom: f64, width: f64, height: f64) -> Camera {
        Camera {
            x,
            y,
            ..Camera::default()
        }
        .sized(width, height)
        .with_zoom(zoom)
    }

    /// The same camera in a viewport of this size (CSS pixels).
    pub fn sized(self, width: f64, height: f64) -> Camera {
        Camera {
            width: width.max(1.0),
            height: height.max(1.0),
            ..self
        }
    }

    pub fn with_zoom(self, zoom: f64) -> Camera {
        Camera {
            zoom: zoom.clamp(MIN_ZOOM, MAX_ZOOM),
            ..self
        }
    }

    pub fn with_pitch(self, pitch: f64) -> Camera {
        Camera {
            pitch: pitch.clamp(0.0, MAX_PITCH),
            ..self
        }
    }

    pub fn with_bearing(self, bearing: f64) -> Camera {
        Camera {
            bearing: wrap_angle(bearing),
            ..self
        }
    }

    pub fn at(self, x: f64, y: f64) -> Camera {
        Camera { x, y, ..self }
    }

    /// CSS pixels per metre at the centre.
    pub fn scale(&self) -> f64 {
        scale_at(self.zoom)
    }

    /// Distance from the eye to the centre, in pixels.
    pub fn distance(&self) -> f64 {
        0.5 * self.height / (FOV / 2.0).tan()
    }

    /// The projection for this camera, with ground positions measured from `origin`.
    pub fn projector(&self) -> Projector {
        Projector::new(self, (0.0, 0.0))
    }

    /// A world point (game metres, height in metres) to CSS pixels; None when behind the camera.
    pub fn project(&self, x: f64, y: f64) -> Option<[f64; 2]> {
        self.projector().project(x, y, 0.0)
    }

    /// The ground point under a CSS pixel.
    pub fn unproject(&self, sx: f64, sy: f64) -> [f64; 2] {
        self.projector().unproject(sx, sy)
    }

    /// The ground box the view can see (the frustum footprint's bounding box), grown by `margin` px.
    pub fn footprint(&self, margin: f64) -> Bounds {
        let p = self.projector();
        let (w, h) = (self.width + margin, self.height + margin);
        let corners = [(-margin, -margin), (w, -margin), (-margin, h), (w, h)]
            .map(|(sx, sy)| p.unproject(sx, sy));
        Bounds::around(corners.iter().map(|c| (c[0], c[1]))).expect("four corners")
    }

    /// Moves the camera so ground point (gx, gy) sits under CSS pixel (sx, sy).
    pub fn keep_under(self, gx: f64, gy: f64, sx: f64, sy: f64) -> Camera {
        let [x, y] = self.unproject(sx, sy);
        Camera {
            x: self.x + gx - x,
            y: self.y + gy - y,
            ..self
        }
    }

    /// Drags the ground by (dx, dy) CSS pixels: what was under the pointer follows it.
    pub fn pan_by(self, dx: f64, dy: f64) -> Camera {
        let (cx, cy) = (self.width / 2.0, self.height / 2.0);
        let [gx, gy] = self.unproject(cx, cy);
        self.keep_under(gx, gy, cx + dx, cy + dy)
    }

    /// Zooms by `delta` levels, keeping the ground under CSS pixel (sx, sy) where it is.
    pub fn zoom_around(self, delta: f64, sx: f64, sy: f64) -> Camera {
        let [gx, gy] = self.unproject(sx, sy);
        self.with_zoom(self.zoom + delta).keep_under(gx, gy, sx, sy)
    }

    /// Turns the map by `delta` radians (clockwise bearing), around CSS pixel (sx, sy).
    pub fn rotate_around(self, delta: f64, sx: f64, sy: f64) -> Camera {
        let [gx, gy] = self.unproject(sx, sy);
        self.with_bearing(self.bearing + delta)
            .keep_under(gx, gy, sx, sy)
    }

    /// Tilts by `delta` radians, keeping the centre where it is.
    pub fn tilt_by(self, delta: f64) -> Camera {
        self.with_pitch(self.pitch + delta)
    }

    /// Keeps the centre over `bounds`.
    pub fn clamp_to(self, bounds: &Bounds) -> Camera {
        Camera {
            x: self.x.clamp(bounds.min_x, bounds.max_x),
            y: self.y.clamp(bounds.min_y, bounds.max_y),
            ..self
        }
    }

    /// The view that fits a box inside the padded viewport, straight down, at the current bearing.
    pub fn fit(&self, b: &Bounds, padding: Padding, max_zoom: f64) -> Camera {
        let w = (self.width - padding.left - padding.right).max(40.0);
        let h = (self.height - padding.top - padding.bottom).max(40.0);
        let (bw, bh) = ((b.max_x - b.min_x).max(1.0), (b.max_y - b.min_y).max(1.0));
        let (cb, sb) = (self.bearing.cos().abs(), self.bearing.sin().abs());
        let scale = (w / (cb * bw + sb * bh)).min(h / (sb * bw + cb * bh));
        let zoom = zoom_for(scale).clamp(MIN_ZOOM, max_zoom.min(MAX_ZOOM));
        let (x, y) = b.centre();
        self.centred(x, y, zoom, padding, 0.0, self.bearing)
    }

    /// The view that puts a ground point at the centre of the padded viewport.
    pub fn centred(
        &self,
        x: f64,
        y: f64,
        zoom: f64,
        padding: Padding,
        pitch: f64,
        bearing: f64,
    ) -> Camera {
        let k = scale_at(zoom);
        // Screen right and screen up, in metres, turned into the world by the bearing.
        let right = -(padding.left - padding.right) / 2.0 / k;
        let up = (padding.top - padding.bottom) / 2.0 / k / pitch.cos().max(0.35);
        let (cb, sb) = (bearing.cos(), bearing.sin());
        Camera {
            x: x + right * cb + up * sb,
            y: y - right * sb + up * cb,
            ..*self
        }
        .with_zoom(zoom)
        .with_pitch(pitch)
        .with_bearing(bearing)
    }

    /// The zoom at the bottom of the screen: the nearest ground, when tilted.
    pub fn near_zoom(&self) -> f64 {
        if self.pitch <= 0.05 {
            return self.zoom;
        }
        let p = self.projector();
        let [x, y] = p.unproject(self.width / 2.0, self.height);
        self.zoom + (self.distance() / p.clip_w(x, y).max(1.0)).log2()
    }
}

/// The smooth, efficient path between two views (van Wijk and Nuij, "Smooth and efficient
/// zooming and panning", 2003; MapLibre's `flyTo`): over a long distance it backs out, crosses
/// high, and comes back in, so the eye never loses its place. `RHO` trades zooming for panning.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlyPath {
    from: Camera,
    to: Camera,
    /// The view's width in metres at the start, the distance to travel (metres), the path's
    /// start parameter and its length (in `RHO`-scaled screenfuls).
    w0: f64,
    u1: f64,
    r0: f64,
    length: f64,
    /// No real travel: the zoom changes at a steady rate, +1 out, -1 in, 0 not at all.
    zoom_only: Option<f64>,
}

impl FlyPath {
    /// MapLibre's default `curve`: the "optimal" ratio of zooming to panning.
    pub const RHO: f64 = 1.42;

    pub fn new(from: Camera, to: Camera) -> FlyPath {
        let rho = FlyPath::RHO;
        let px = from.width.max(from.height);
        let (w0, w1) = (px / from.scale(), px / scale_at(to.zoom));
        let u1 = (to.x - from.x).hypot(to.y - from.y);
        let mut path = FlyPath {
            from,
            to,
            w0,
            u1,
            r0: 0.0,
            length: 0.0,
            zoom_only: None,
        };
        if u1 < w0.min(w1) * 1e-6 {
            path.length = (w1 / w0).ln().abs() / rho;
            path.zoom_only = Some(if path.length > 1e-9 {
                (w1 - w0).signum()
            } else {
                0.0
            });
            return path;
        }
        let (rho2, rho4) = (rho * rho, rho.powi(4));
        let b =
            |w: f64, sign: f64| (w1 * w1 - w0 * w0 + sign * rho4 * u1 * u1) / (2.0 * w * rho2 * u1);
        // r(b) = ln(sqrt(b² + 1) - b) = -asinh(b), which stays exact for large b.
        let (r0, r1) = (-b(w0, 1.0).asinh(), -b(w1, -1.0).asinh());
        path.r0 = r0;
        path.length = (r1 - r0) / rho;
        path
    }

    /// The path's length S: screenfuls travelled, zooming counted in. A flight lasts S / speed.
    pub fn length(&self) -> f64 {
        self.length
    }

    /// The view at fraction `t` (0 to 1) of the path's length. Bearing and pitch turn in step.
    pub fn at(&self, t: f64) -> Camera {
        if t >= 1.0 {
            return self.to;
        }
        let t = t.max(0.0);
        let (a, b) = (self.from, self.to);
        let rho = FlyPath::RHO;
        let s = t * self.length;
        let (travelled, width) = if let Some(sign) = self.zoom_only {
            (t * self.u1, self.w0 * (sign * rho * s).exp())
        } else {
            let (c0, s0) = (self.r0.cosh(), self.r0.sinh());
            let u = self.w0 / (rho * rho) * (c0 * (rho * s + self.r0).tanh() - s0);
            (u, self.w0 * c0 / (rho * s + self.r0).cosh())
        };
        let k = if self.u1 > 0.0 {
            travelled / self.u1
        } else {
            0.0
        };
        let px = a.width.max(a.height);
        Camera {
            x: a.x + (b.x - a.x) * k,
            y: a.y + (b.y - a.y) * k,
            pitch: a.pitch + (b.pitch - a.pitch) * t,
            ..a
        }
        .with_zoom(zoom_for(px / width))
        .with_bearing(a.bearing + angle_delta(a.bearing, b.bearing) * t)
    }
}

/// A camera's clip-from-world matrix and its inverse, for many projections in a row. Positions
/// are game metres minus `origin` (the GPU keeps them small so `f32` stays exact).
#[derive(Clone, Copy, Debug)]
pub struct Projector {
    pub matrix: [f64; 16],
    inverse: [f64; 16],
    origin: (f64, f64),
    width: f64,
    height: f64,
}

impl Projector {
    /// The projection of `camera`, for positions measured from `origin`.
    pub fn new(camera: &Camera, origin: (f64, f64)) -> Projector {
        let (w, h, pitch) = (camera.width, camera.height, camera.pitch);
        let d = camera.distance();
        let near = d * 0.04;
        let far = d * (pitch.cos() / (pitch + FOV / 2.0 + 0.02).min(1.5).cos() + 1.2).min(60.0);
        let f = 1.0 / (FOV / 2.0).tan();
        #[rustfmt::skip]
        let proj = [
            f / (w / h), 0.0, 0.0, 0.0,
            0.0, f, 0.0, 0.0,
            0.0, 0.0, (far + near) / (near - far), -1.0,
            0.0, 0.0, (2.0 * far * near) / (near - far), 0.0,
        ];
        let (c, s, k) = ((-pitch).cos(), (-pitch).sin(), camera.scale());
        let (cb, sb) = (camera.bearing.cos(), camera.bearing.sin());
        let (x, y) = (camera.x - origin.0, camera.y - origin.1);
        // view = T(0, 0, -d) * Rx(-pitch) * Rz(bearing) * S(k) * T(-x, -y, 0)
        #[rustfmt::skip]
        let view = [
            k * cb, c * k * sb, s * k * sb, 0.0,
            -k * sb, c * k * cb, s * k * cb, 0.0,
            0.0, -k * s, k * c, 0.0,
            -k * (cb * x - sb * y), -c * k * (sb * x + cb * y), -s * k * (sb * x + cb * y) - d, 1.0,
        ];
        let matrix = mul(&proj, &view);
        Projector {
            matrix,
            inverse: invert(&matrix),
            origin,
            width: w,
            height: h,
        }
    }

    /// The matrix as the GPU takes it (column-major `f32`).
    pub fn matrix_f32(&self) -> [f32; 16] {
        self.matrix.map(|v| v as f32)
    }

    /// The clip-space w of a ground point: its distance from the eye along the view (CSS px).
    pub fn clip_w(&self, x: f64, y: f64) -> f64 {
        let m = &self.matrix;
        m[3] * (x - self.origin.0) + m[7] * (y - self.origin.1) + m[15]
    }

    /// A world point to CSS pixels; None when behind the camera.
    pub fn project(&self, x: f64, y: f64, z: f64) -> Option<[f64; 2]> {
        let m = &self.matrix;
        let (x, y) = (x - self.origin.0, y - self.origin.1);
        let cw = m[3] * x + m[7] * y + m[11] * z + m[15];
        if cw < 1e-3 {
            return None;
        }
        let cx = (m[0] * x + m[4] * y + m[8] * z + m[12]) / cw;
        let cy = (m[1] * x + m[5] * y + m[9] * z + m[13]) / cw;
        Some([
            (cx + 1.0) * 0.5 * self.width,
            (1.0 - cy) * 0.5 * self.height,
        ])
    }

    /// The ground point (z = 0) under CSS pixel (sx, sy).
    pub fn unproject(&self, sx: f64, sy: f64) -> [f64; 2] {
        let nx = sx / self.width * 2.0 - 1.0;
        let ny = 1.0 - sy / self.height * 2.0;
        let m = &self.inverse;
        let at = |nz: f64| {
            let w = m[3] * nx + m[7] * ny + m[11] * nz + m[15];
            [
                (m[0] * nx + m[4] * ny + m[8] * nz + m[12]) / w,
                (m[1] * nx + m[5] * ny + m[9] * nz + m[13]) / w,
                (m[2] * nx + m[6] * ny + m[10] * nz + m[14]) / w,
            ]
        };
        let (a, b) = (at(-1.0), at(1.0));
        let t = if (b[2] - a[2]).abs() < 1e-9 {
            0.0
        } else {
            a[2] / (a[2] - b[2])
        };
        let t = t.clamp(0.0, 1.0);
        [
            a[0] + (b[0] - a[0]) * t + self.origin.0,
            a[1] + (b[1] - a[1]) * t + self.origin.1,
        ]
    }
}

fn mul(a: &[f64; 16], b: &[f64; 16]) -> [f64; 16] {
    let mut o = [0.0; 16];
    for c in 0..4 {
        for r in 0..4 {
            o[c * 4 + r] = (0..4).map(|k| a[k * 4 + r] * b[c * 4 + k]).sum();
        }
    }
    o
}

fn invert(m: &[f64; 16]) -> [f64; 16] {
    let [
        a00,
        a01,
        a02,
        a03,
        a10,
        a11,
        a12,
        a13,
        a20,
        a21,
        a22,
        a23,
        a30,
        a31,
        a32,
        a33,
    ] = *m;
    let (b00, b01, b02) = (
        a00 * a11 - a01 * a10,
        a00 * a12 - a02 * a10,
        a00 * a13 - a03 * a10,
    );
    let (b03, b04, b05) = (
        a01 * a12 - a02 * a11,
        a01 * a13 - a03 * a11,
        a02 * a13 - a03 * a12,
    );
    let (b06, b07, b08) = (
        a20 * a31 - a21 * a30,
        a20 * a32 - a22 * a30,
        a20 * a33 - a23 * a30,
    );
    let (b09, b10, b11) = (
        a21 * a32 - a22 * a31,
        a21 * a33 - a23 * a31,
        a22 * a33 - a23 * a32,
    );
    let det = 1.0 / (b00 * b11 - b01 * b10 + b02 * b09 + b03 * b08 - b04 * b07 + b05 * b06);
    [
        (a11 * b11 - a12 * b10 + a13 * b09) * det,
        (a02 * b10 - a01 * b11 - a03 * b09) * det,
        (a31 * b05 - a32 * b04 + a33 * b03) * det,
        (a22 * b04 - a21 * b05 - a23 * b03) * det,
        (a12 * b08 - a10 * b11 - a13 * b07) * det,
        (a00 * b11 - a02 * b08 + a03 * b07) * det,
        (a32 * b02 - a30 * b05 - a33 * b01) * det,
        (a20 * b05 - a22 * b02 + a23 * b01) * det,
        (a10 * b10 - a11 * b08 + a13 * b06) * det,
        (a01 * b08 - a00 * b10 - a03 * b06) * det,
        (a30 * b04 - a31 * b02 + a33 * b00) * det,
        (a21 * b02 - a20 * b04 - a23 * b00) * det,
        (a11 * b07 - a10 * b09 - a12 * b06) * det,
        (a00 * b09 - a01 * b07 + a02 * b06) * det,
        (a31 * b01 - a30 * b03 - a32 * b00) * det,
        (a20 * b03 - a21 * b01 + a22 * b00) * det,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A phone-sized camera over (1000, -500), as test/engine-camera.test.ts sets one up.
    fn camera(zoom: f64, pitch: f64, bearing: f64) -> Camera {
        Camera::new(1000.0, -500.0, zoom, 390.0, 844.0)
            .with_pitch(pitch)
            .with_bearing(bearing)
    }

    fn close(a: f64, b: f64, eps: f64) -> bool {
        (a - b).abs() < eps
    }

    #[test]
    fn project_and_unproject_agree_at_any_bearing_and_pitch() {
        for bearing in [0.0, 0.7, -2.4, PI] {
            for pitch in [0.0, 0.6, 1.0] {
                let c = camera(14.0, pitch, bearing);
                for (sx, sy) in [(195.0, 422.0), (20.0, 700.0), (370.0, 820.0)] {
                    let [x, y] = c.unproject(sx, sy);
                    let p = c.project(x, y).expect("in front");
                    assert!(
                        close(p[0], sx, 0.01) && close(p[1], sy, 0.01),
                        "{bearing} {pitch}: {p:?} vs {sx},{sy}"
                    );
                }
            }
        }
    }

    #[test]
    fn bearing_turns_the_map_so_the_compass_direction_at_the_top_is_the_bearing() {
        let c = camera(14.0, 0.0, PI / 2.0);
        // Facing east, a point east of the centre is straight up the screen.
        let p = c.project(1100.0, -500.0).unwrap();
        assert!(close(p[0], 195.0, 0.001));
        assert!(p[1] < 422.0);
    }

    #[test]
    fn centred_keeps_a_point_in_the_padded_centre_when_turned() {
        let c = camera(15.0, 0.0, 1.1);
        let padding = Padding::new(72.0, 28.0, 400.0, 28.0);
        let c = c.centred(200.0, 300.0, 15.0, padding, c.pitch, c.bearing);
        let p = c.project(200.0, 300.0).unwrap();
        assert!(close(p[0], 28.0 + (390.0 - 56.0) / 2.0, 0.1));
        assert!(close(p[1], 72.0 + (844.0 - 472.0) / 2.0, 0.1));
    }

    #[test]
    fn angles_wrap_into_minus_pi_to_pi() {
        assert!(close(wrap_angle(PI), PI, 1e-10));
        assert!(close(wrap_angle(-PI), PI, 1e-10));
        assert!(close(wrap_angle(3.0 * PI / 2.0), -PI / 2.0, 1e-10));
    }

    #[test]
    fn zoom_around_keeps_the_point_under_the_pointer() {
        for pitch in [0.0, 0.8] {
            let c = camera(13.0, pitch, 0.4);
            let g = c.unproject(60.0, 700.0);
            let z = c.zoom_around(1.5, 60.0, 700.0);
            assert!(close(z.zoom, 14.5, 1e-9));
            let p = z.project(g[0], g[1]).unwrap();
            assert!(close(p[0], 60.0, 0.01) && close(p[1], 700.0, 0.01));
        }
    }

    #[test]
    fn zoom_is_clamped_to_its_limits() {
        assert_eq!(
            camera(14.0, 0.0, 0.0).zoom_around(-40.0, 0.0, 0.0).zoom,
            MIN_ZOOM
        );
        assert_eq!(camera(14.0, 0.0, 0.0).with_zoom(40.0).zoom, MAX_ZOOM);
        assert_eq!(camera(14.0, 0.0, 0.0).tilt_by(9.0).pitch, MAX_PITCH);
    }

    #[test]
    fn pan_moves_the_ground_with_the_pointer() {
        let c = camera(15.0, 0.0, 0.9);
        let g = c.unproject(100.0, 100.0);
        let p = c.pan_by(30.0, -12.0).project(g[0], g[1]).unwrap();
        assert!(close(p[0], 130.0, 0.01) && close(p[1], 88.0, 0.01));
    }

    #[test]
    fn rotate_around_keeps_its_anchor_and_wraps() {
        let c = camera(15.0, 0.3, 3.0);
        let g = c.unproject(50.0, 60.0);
        let r = c.rotate_around(0.5, 50.0, 60.0);
        assert!(close(r.bearing, wrap_angle(3.5), 1e-9));
        let p = r.project(g[0], g[1]).unwrap();
        assert!(close(p[0], 50.0, 0.01) && close(p[1], 60.0, 0.01));
    }

    #[test]
    fn fit_shows_the_whole_box_inside_the_padding() {
        let c = camera(10.0, 0.7, 0.6);
        let b = Bounds::new(-9600.0, -7936.0, 2432.0, 9472.0);
        let pad = Padding::new(28.0, 72.0, 28.0, 40.0);
        let f = c.fit(&b, pad, MAX_ZOOM);
        assert_eq!(f.pitch, 0.0);
        for (x, y) in [
            (b.min_x, b.min_y),
            (b.max_x, b.max_y),
            (b.min_x, b.max_y),
            (b.max_x, b.min_y),
        ] {
            let p = f.project(x, y).unwrap();
            assert!(
                p[0] >= pad.left - 0.5 && p[0] <= 390.0 - pad.right + 0.5,
                "{p:?}"
            );
            assert!(
                p[1] >= pad.top - 0.5 && p[1] <= 844.0 - pad.bottom + 0.5,
                "{p:?}"
            );
        }
    }

    #[test]
    fn clamp_keeps_the_centre_over_the_bounds() {
        let b = Bounds::new(0.0, 0.0, 10.0, 10.0);
        let c = camera(12.0, 0.0, 0.0).at(-5.0, 30.0).clamp_to(&b);
        assert_eq!((c.x, c.y), (0.0, 10.0));
    }

    #[test]
    fn footprint_holds_the_ground_under_every_corner() {
        let c = camera(14.0, 0.5, 0.3);
        let f = c.footprint(0.0);
        for (sx, sy) in [(0.0, 0.0), (390.0, 844.0), (195.0, 422.0)] {
            let [x, y] = c.unproject(sx, sy);
            assert!(f.grow(1e-6).contains(x, y));
        }
    }

    #[test]
    fn a_tilted_camera_sees_nearer_ground_at_the_bottom() {
        assert!(camera(14.0, 0.9, 0.0).near_zoom() > 14.0);
        assert_eq!(camera(14.0, 0.0, 0.0).near_zoom(), 14.0);
    }

    #[test]
    fn an_offset_origin_projects_the_same() {
        let c = camera(14.0, 0.6, 1.0);
        let a = c.projector();
        let b = Projector::new(&c, (-3584.0, 768.0));
        assert_eq!(
            a.project(1010.0, -480.0, 0.0)
                .map(|p| p.map(|v| (v * 1e6).round())),
            b.project(1010.0, -480.0, 0.0)
                .map(|p| p.map(|v| (v * 1e6).round()))
        );
        let (ua, ub) = (a.unproject(10.0, 20.0), b.unproject(10.0, 20.0));
        assert!(close(ua[0], ub[0], 1e-6) && close(ua[1], ub[1], 1e-6));
    }

    #[test]
    fn the_fly_path_backs_out_over_a_long_way_and_lands_on_both_ends() {
        let a = Camera::new(0.0, 0.0, 16.0, 1280.0, 800.0);
        let b = Camera::new(12_000.0, -5_000.0, 15.0, 1280.0, 800.0).with_bearing(1.0);
        let path = FlyPath::new(a, b);
        assert!(path.length() > 3.0, "{}", path.length());
        assert_eq!(path.at(0.0).zoom, a.zoom);
        assert!(close(path.at(0.0).x, 0.0, 1e-6));
        assert_eq!(path.at(1.0), b);
        let mid = path.at(0.5);
        assert!(mid.zoom < 13.0, "high over the middle: {}", mid.zoom);
        assert!(close(mid.bearing, 0.5, 1e-9));
        // Travel only ever goes forward.
        let along: Vec<f64> = (0..=20).map(|i| path.at(f64::from(i) / 20.0).x).collect();
        assert!(along.windows(2).all(|w| w[1] >= w[0] - 1e-9));
    }

    #[test]
    fn a_fly_path_that_only_zooms_changes_zoom_at_a_steady_rate() {
        let a = Camera::new(100.0, 100.0, 12.0, 400.0, 300.0);
        let path = FlyPath::new(a, a.with_zoom(16.0));
        assert!(close(path.length(), 4.0 * 2f64.ln() / FlyPath::RHO, 1e-9));
        assert!(close(path.at(0.25).zoom, 13.0, 1e-9));
        assert!(close(path.at(0.5).x, 100.0, 1e-9));
        let still = FlyPath::new(a, a.with_bearing(0.4));
        assert_eq!(still.length(), 0.0);
        assert!(close(still.at(0.5).bearing, 0.2, 1e-12) && still.at(0.5).zoom == 12.0);
    }
}
