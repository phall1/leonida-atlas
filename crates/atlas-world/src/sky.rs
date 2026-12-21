//! Time-of-day lighting, computed by the HoloRune program `sky.holo` (port of `src/world/sun.ts`):
//! the sun over Leonida (about 26° N, early summer), the light (the moon at night), and the sky's
//! palette by sun elevation. The program takes `hours` and outputs scalars and RGB triples; this
//! module runs it with `holorune_core::Engine` whenever the hour changes.
//!
//! Colours are linear RGB; intensities above 1 are fine (the renderer tone maps).

use holorune_core::{Engine, Inputs, Outputs};

/// The program's source, shipped with the crate.
pub const SKY_PROGRAM: &str = include_str!("../sky.holo");

pub type Rgb = [f32; 3];

/// The lighting for one hour of the day.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SkyState {
    pub hours: f32,
    /// Unit vector toward the light in scene space (x east, y up, z south). The moon at night.
    pub light_dir: [f32; 3],
    /// The sun's own direction (even below the horizon), for the sky's glow.
    pub sun_dir: [f32; 3],
    /// Sun elevation in degrees (negative below the horizon).
    pub elevation: f32,
    pub light: Rgb,
    pub zenith: Rgb,
    pub horizon: Rgb,
    /// Ambient light from the sky.
    pub ambient: Rgb,
    /// 0 by day, 1 at night: city lights come on.
    pub night: f32,
    /// Golden-hour glow, 0 … 1.
    pub golden: f32,
    pub exposure: f32,
    /// Haze per metre at sea level.
    pub haze: f32,
    /// How bright lit windows glow.
    pub windows: f32,
    /// The air's aerosol density relative to a clear day (haze).
    pub aerosol: f32,
    /// The share of windows lit at this hour.
    pub occupancy: f32,
}

/// Runs `sky.holo` and remembers the last hour it ran for.
pub struct Sky {
    engine: Engine,
    last: Option<(f64, SkyState)>,
}

impl Sky {
    /// The crate's own program.
    pub fn new() -> Sky {
        Sky::from_source(SKY_PROGRAM).expect("sky.holo is a valid HoloRune program")
    }

    /// Another program with the same inputs and outputs (a theme's own sky, an experiment).
    pub fn from_source(source: &str) -> Result<Sky, String> {
        let mut engine = Engine::default();
        engine.load_str(source)?;
        let mut sky = Sky { engine, last: None };
        sky.at(12.0)?;
        Ok(sky)
    }

    /// The lighting it last ran for.
    pub fn last(&self) -> Option<SkyState> {
        self.last.map(|(_, s)| s)
    }

    /// The lighting at `hours`; reuses the last result for the same hour.
    pub fn at(&mut self, hours: f64) -> Result<SkyState, String> {
        if let Some((h, state)) = self.last
            && h == hours
        {
            return Ok(state);
        }
        let inputs: Inputs = [("hours".to_string(), hours)].into_iter().collect();
        let out = self.engine.frame(0.0, &inputs)?;
        let state = read(&out)?;
        self.last = Some((hours, state));
        Ok(state)
    }
}

impl Default for Sky {
    fn default() -> Sky {
        Sky::new()
    }
}

fn read(out: &Outputs) -> Result<SkyState, String> {
    let scalar = |name: &str| -> Result<f32, String> {
        out.get(name)
            .and_then(|v| v.first())
            .map(|&v| v as f32)
            .ok_or_else(|| format!("sky.holo has no output {name}"))
    };
    let rgb = |name: &str| -> Result<Rgb, String> {
        match out.get(name).map(Vec::as_slice) {
            Some(&[r, g, b]) => Ok([r as f32, g as f32, b as f32]),
            _ => Err(format!("sky.holo output {name} is not an RGB triple")),
        }
    };
    Ok(SkyState {
        hours: scalar("hours")?,
        light_dir: [scalar("light_x")?, scalar("light_y")?, scalar("light_z")?],
        sun_dir: [scalar("sun_x")?, scalar("sun_y")?, scalar("sun_z")?],
        elevation: scalar("elevation")?,
        light: rgb("light")?,
        zenith: rgb("zenith")?,
        horizon: rgb("horizon")?,
        ambient: rgb("ambient")?,
        night: scalar("night")?,
        golden: scalar("golden")?,
        exposure: scalar("exposure")?,
        haze: scalar("haze")?,
        windows: scalar("windows")?,
        aerosol: scalar("aerosol")?,
        occupancy: scalar("occupancy")?,
    })
}

/// The hour of the evening golden hour: the sun about 5° above the horizon, to the minute.
pub fn golden_hour() -> f64 {
    let mut best = (18.0, f64::INFINITY);
    let mut minute = 15.0 * 60.0;
    while minute < 21.0 * 60.0 {
        let h = minute / 60.0;
        let error = (sun_elevation(h).to_degrees() - 5.0).abs();
        if error < best.1 {
            best = (h, error);
        }
        minute += 1.0;
    }
    (best.0 * 60.0).round() / 60.0
}

/// Sun elevation in radians at local solar time (the program's first steps, for `golden_hour`).
pub fn sun_elevation(hours: f64) -> f64 {
    let (lat, dec) = (26f64.to_radians(), 18f64.to_radians());
    let h = (hours - 12.0) / 24.0 * std::f64::consts::TAU;
    (lat.sin() * dec.sin() + lat.cos() * dec.cos() * h.cos()).asin()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `src/world/sun.ts`, line for line, to check the program against.
    mod reference {
        use std::f64::consts::{PI, TAU};

        type Key = (f64, [f64; 3], [f64; 3], [f64; 3], [f64; 3], f64);
        const KEYS: [Key; 7] = [
            (
                -18.0,
                [0.09, 0.13, 0.26],
                [0.003, 0.006, 0.02],
                [0.016, 0.026, 0.06],
                [0.03, 0.045, 0.09],
                1.8,
            ),
            (
                -8.0,
                [0.12, 0.15, 0.3],
                [0.01, 0.016, 0.05],
                [0.08, 0.05, 0.11],
                [0.045, 0.055, 0.11],
                2.2,
            ),
            (
                -2.0,
                [0.7, 0.24, 0.1],
                [0.035, 0.05, 0.16],
                [0.75, 0.28, 0.17],
                [0.09, 0.08, 0.14],
                2.8,
            ),
            (
                3.0,
                [2.6, 1.05, 0.38],
                [0.08, 0.14, 0.36],
                [1.15, 0.52, 0.27],
                [0.12, 0.13, 0.22],
                1.05,
            ),
            (
                10.0,
                [3.1, 1.85, 0.95],
                [0.1, 0.22, 0.55],
                [0.95, 0.72, 0.55],
                [0.17, 0.2, 0.32],
                0.9,
            ),
            (
                25.0,
                [3.4, 3.0, 2.5],
                [0.08, 0.22, 0.65],
                [0.55, 0.68, 0.85],
                [0.22, 0.28, 0.42],
                0.82,
            ),
            (
                90.0,
                [3.6, 3.45, 3.2],
                [0.06, 0.2, 0.7],
                [0.48, 0.64, 0.86],
                [0.24, 0.31, 0.46],
                0.8,
            ),
        ];

        fn smoothstep(a: f64, b: f64, x: f64) -> f64 {
            let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        }
        fn dir(el: f64, az: f64) -> [f64; 3] {
            [el.cos() * az.sin(), el.sin(), -el.cos() * az.cos()]
        }
        fn lerp3(a: [f64; 3], b: [f64; 3], t: f64) -> [f64; 3] {
            [
                a[0] + (b[0] - a[0]) * t,
                a[1] + (b[1] - a[1]) * t,
                a[2] + (b[2] - a[2]) * t,
            ]
        }

        pub struct State {
            pub light_dir: [f64; 3],
            pub sun_dir: [f64; 3],
            pub elevation: f64,
            pub colours: [[f64; 3]; 4],
            pub night: f64,
            pub golden: f64,
            pub exposure: f64,
        }

        pub fn sun_state(hours: f64) -> State {
            let wrapped = hours.rem_euclid(24.0);
            let (lat, dec) = (26f64.to_radians(), 18f64.to_radians());
            let h = (wrapped - 12.0) / 24.0 * TAU;
            let el = (lat.sin() * dec.sin() + lat.cos() * dec.cos() * h.cos()).asin();
            let cos_az = (dec.sin() - el.sin() * lat.sin()) / (el.cos() * lat.cos());
            let mut az = cos_az.clamp(-1.0, 1.0).acos();
            if h > 0.0 {
                az = TAU - az;
            }
            let deg = el.to_degrees();
            let mut i = 0;
            while i < KEYS.len() - 2 && deg > KEYS[i + 1].0 {
                i += 1;
            }
            let (a, b) = (KEYS[i], KEYS[i + 1]);
            let t = smoothstep(a.0, b.0, deg.clamp(a.0, b.0));
            let moon = dir(48f64.to_radians(), az + PI * 0.85);
            let light_dir = if el > (-3f64).to_radians() {
                dir(el.max(1.5f64.to_radians()), az)
            } else {
                moon
            };
            State {
                light_dir,
                sun_dir: dir(el, az),
                elevation: deg,
                colours: [
                    lerp3(a.1, b.1, t),
                    lerp3(a.2, b.2, t),
                    lerp3(a.3, b.3, t),
                    lerp3(a.4, b.4, t),
                ],
                night: smoothstep(2.0, -7.0, deg),
                golden: smoothstep(-3.0, 2.0, deg) * (1.0 - smoothstep(6.0, 16.0, deg)),
                exposure: a.5 + (b.5 - a.5) * t,
            }
        }
    }

    fn near(a: f32, b: f64, what: &str, hours: f64) {
        assert!(
            (f64::from(a) - b).abs() < 2e-4,
            "{what} at {hours}: program {a}, sun.ts {b}"
        );
    }

    #[test]
    fn the_program_matches_sun_ts_through_the_day() {
        let mut sky = Sky::new();
        for step in 0..=24 * 12 {
            let hours = f64::from(step) / 12.0 - 1.0;
            let s = sky.at(hours).unwrap();
            let r = reference::sun_state(hours);
            near(s.elevation, r.elevation, "elevation", hours);
            for i in 0..3 {
                near(s.light_dir[i], r.light_dir[i], "light_dir", hours);
                near(s.sun_dir[i], r.sun_dir[i], "sun_dir", hours);
                for (k, (c, name)) in [s.light, s.zenith, s.horizon, s.ambient]
                    .iter()
                    .zip(["light", "zenith", "horizon", "ambient"])
                    .enumerate()
                {
                    near(c[i], r.colours[k][i], name, hours);
                }
            }
            near(s.night, r.night, "night", hours);
            near(s.golden, r.golden, "golden", hours);
            near(s.exposure, r.exposure, "exposure", hours);
        }
    }

    #[test]
    fn golden_hour_is_evening_with_a_low_warm_sun() {
        let hours = golden_hour();
        assert!(hours > 17.0 && hours < 20.0, "{hours}");
        let s = Sky::new().at(hours).unwrap();
        assert!((s.elevation - 5.0).abs() < 0.5);
        assert!(s.golden > 0.5);
        assert_eq!(s.night, 0.0);
        assert!(s.light[0] > s.light[2]);
    }

    #[test]
    fn midnight_is_night_noon_is_not() {
        let mut sky = Sky::new();
        assert_eq!(sky.at(0.0).unwrap().night, 1.0);
        assert_eq!(sky.at(12.0).unwrap().night, 0.0);
        assert!(sky.at(12.0).unwrap().elevation > 70.0);
        assert!((sky.at(24.5).unwrap().hours - 0.5).abs() < 1e-6);
        assert!(sky.at(23.0).unwrap().windows > 1.0);
        // More windows lit in the evening than in the small hours.
        assert!(sky.at(21.0).unwrap().occupancy > sky.at(3.5).unwrap().occupancy + 0.4);
        // Hazier with the sun low than at noon.
        assert!(sky.at(golden_hour()).unwrap().aerosol > sky.at(12.0).unwrap().aerosol);
    }
}
