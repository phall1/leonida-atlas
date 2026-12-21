//! WCAG AA: text tiers on every surface, map labels on land and water, the signal, and tones
//! as category text. A theme that misses any of these does not load.

use crate::color::Rgba;
use crate::spec::ThemeSpec;

/// Normal text (WCAG 1.4.3).
pub const AA: f64 = 4.5;
/// Large text and graphics (WCAG 1.4.11): the signal on the map is a line and a dot.
pub const AA_GRAPHIC: f64 = 3.0;

/// One pair that misses its minimum.
#[derive(Clone, Debug, PartialEq)]
pub struct Shortfall {
    pub what: String,
    pub ratio: f64,
    pub min: f64,
}

impl std::fmt::Display for Shortfall {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} is {:.2}:1, needs {}:1",
            self.what, self.ratio, self.min
        )
    }
}

/// Every pair in `spec` below its WCAG AA minimum (empty when the theme passes).
pub fn shortfalls(spec: &ThemeSpec) -> Vec<Shortfall> {
    let mut checks = Vec::new();
    text_on_surfaces(spec, &mut checks);
    labels_on_ground(spec, &mut checks);
    signal(spec, &mut checks);
    tones_on_sheet(spec, &mut checks);
    checks
        .into_iter()
        .filter_map(|(what, fg, bg, min)| {
            let ratio = fg.contrast(bg);
            (ratio < min).then_some(Shortfall { what, ratio, min })
        })
        .collect()
}

type Check = (String, Rgba, Rgba, f64);

fn text_on_surfaces(spec: &ThemeSpec, out: &mut Vec<Check>) {
    let ui = &spec.ui;
    let surfaces = [
        ("page", ui.page),
        ("sheet", ui.sheet),
        ("raised", ui.raised),
    ];
    let tiers = [
        ("textStrong", ui.text_strong),
        ("text", ui.text),
        ("text2", ui.text2),
        ("text3", ui.text3),
        ("textSoft", ui.text_soft),
        ("muted", ui.muted),
    ];
    for (surface, bg) in surfaces {
        out.extend(
            tiers
                .iter()
                .map(|&(tier, fg)| (format!("{tier} on {surface}"), fg, bg, AA)),
        );
    }
    out.push(("subtle on page".into(), ui.subtle, ui.page, AA));
    out.push(("subtle on sheet".into(), ui.subtle, ui.sheet, AA));
}

/// A label sits on its halo, which sits on the map: judge it against the halo over each ground.
fn labels_on_ground(spec: &ThemeSpec, out: &mut Vec<Check>) {
    let map = &spec.map;
    for (name, label) in map.labels.entries() {
        for (ground, bg) in [("land", map.land), ("water", map.water)] {
            out.push((
                format!("{name} label on {ground}"),
                label.color,
                label.halo.flatten(bg),
                AA,
            ));
        }
    }
}

fn signal(spec: &ThemeSpec, out: &mut Vec<Check>) {
    let (ui, map) = (&spec.ui, &spec.map);
    out.push(("signal on page".into(), ui.signal, ui.page, AA));
    out.push(("signal on sheet".into(), ui.signal, ui.sheet, AA));
    out.push(("text on the signal".into(), ui.on_signal, ui.signal, AA));
    out.push(("signal on land".into(), ui.signal, map.land, AA_GRAPHIC));
    out.push(("signal on water".into(), ui.signal, map.water, AA_GRAPHIC));
}

fn tones_on_sheet(spec: &ThemeSpec, out: &mut Vec<Check>) {
    out.extend(spec.tones.iter().map(|(tone, c)| {
        (
            format!("tone {tone} on sheet"),
            c,
            spec.ui.sheet,
            AA_GRAPHIC,
        )
    }));
}
