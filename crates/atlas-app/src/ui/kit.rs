//! The panel's atoms, in the theme's tokens only: type, rows, buttons, chips, the status dot and
//! the progress rule. No colour literals: every colour is an atlas-theme token or tone.

use atlas_theme::{Theme, Tone, UiColors, Weight};
use rune::{El, Family, Icon, Spring, TextStyle, el, icon, row, text};

use crate::format;
use crate::model::State;

/// The motion the panel moves with (the theme's `page` duration, barely bouncing).
pub fn spring(theme: &Theme) -> Spring {
    Spring::new(theme.motion().page_ms / 1000.0 + 0.1, 0.05)
}

/// The theme as the view reads it.
#[derive(Clone, Copy)]
pub struct K {
    pub t: &'static Theme,
    pub ui: &'static UiColors,
    text: Family,
    display: Family,
}

impl K {
    pub fn of(s: &State) -> K {
        let ty = s.theme.typography();
        K {
            t: s.theme,
            ui: s.theme.ui(),
            text: ty.text_family(),
            display: ty.display_family(),
        }
    }

    pub fn style(&self, step: usize, weight: Weight) -> TextStyle {
        let ty = self.t.typography();
        TextStyle::new(ty.size(step), ty.weight(weight)).family(self.text)
    }

    /// The display face at `step` on the scale.
    pub fn display(&self, step: usize) -> TextStyle {
        let ty = self.t.typography();
        TextStyle::new(ty.size(step), ty.weight(Weight::Display)).family(self.display)
    }

    pub fn small(&self) -> TextStyle {
        self.style(0, Weight::Body)
    }

    /// 10 px caps, for kind tags.
    pub fn tiny(&self) -> TextStyle {
        TextStyle {
            size: 10.0,
            ..self.style(0, Weight::Emphasis)
        }
    }

    pub fn label(&self) -> TextStyle {
        self.style(1, Weight::Body)
    }

    pub fn body(&self) -> TextStyle {
        // 15 px between the scale's 14 and 16, as the web panel's rows.
        TextStyle::new(15.0, self.t.typography().weight(Weight::Body)).family(self.text)
    }

    pub fn strong(&self) -> TextStyle {
        TextStyle::new(15.0, self.t.typography().weight(Weight::Emphasis)).family(self.text)
    }

    pub fn title(&self) -> TextStyle {
        self.display(4)
    }

    pub fn heading(&self) -> TextStyle {
        self.display(3)
    }

    pub fn eyebrow(&self) -> TextStyle {
        self.style(0, Weight::Emphasis).tracking(0.6)
    }

    pub fn tone(&self, tone: &str) -> rune::Color {
        self.t.tone(Tone::or_neutral(Some(tone)))
    }

    pub fn radii(&self) -> atlas_theme::Radii {
        self.t.radii()
    }
}

/// A glyph in a colour.
pub fn glyph(i: &'static Icon, size: f32, color: rune::Color) -> El {
    icon(i, size).color(color).a11y_hidden()
}

/// A section title, with an optional quiet aside and action.
pub fn section_head(k: K, title: &str, aside: Option<String>) -> El {
    let mut r = row()
        .w_full()
        .px(16.0)
        .pb(6.0)
        .gap(8.0)
        .items_center()
        .child(
            text(title.to_uppercase())
                .font(k.eyebrow())
                .color(k.ui.subtle)
                .role("heading"),
        );
    if let Some(aside) = aside {
        r = r.child(text(aside).font(k.small()).color(k.ui.faint));
    }
    r
}

/// A pressable row: hover and press washes, focusable, a role and label for the mirror.
pub fn press_row(k: K, key: String, label: String) -> El {
    row()
        .key(key)
        .w_full()
        .min_h(48.0)
        .px(12.0)
        .py(8.0)
        .gap(12.0)
        .items_center()
        .radius(k.radii().plate + 4.0)
        .hover_fill(k.ui.rule_soft)
        .press_fill(k.ui.lit)
        .role("button")
        .label(label)
        .focusable(true)
}

/// The two-line text of a row: a name and a quiet line under it.
pub fn two_lines(k: K, name: &str, sub: Option<String>) -> El {
    let mut c = rune::col().grow(1.0).shrink().min_w(0.0).gap(2.0).child(
        text(name.to_owned())
            .font(k.body())
            .color(k.ui.text)
            .truncate(),
    );
    if let Some(sub) = sub.filter(|s| !s.is_empty()) {
        c = c.child(text(sub).font(k.small()).color(k.ui.muted).truncate());
    }
    c
}

/// A number at the end of a row, tabular.
pub fn trailing(k: K, value: String) -> El {
    text(value)
        .font(k.small().features("'tnum' 1"))
        .color(k.ui.muted)
}

/// A small caps tag naming a kind ("Vehicle").
pub fn tag(k: K, label: &str) -> El {
    el().px(6.0)
        .py(2.0)
        .radius(k.radii().tag)
        .fill(k.ui.raised)
        .border(1.0, k.ui.rule)
        .child(
            text(label.to_uppercase())
                .font(k.tiny().tracking(0.5))
                .color(k.ui.text3),
        )
}

/// The dot that says how a fact is known; unknown stays grey.
pub fn status_dot(k: K, status: &str) -> El {
    let color = format::status_tone(status).map_or(k.ui.unknown, |t| k.t.tone(t));
    el().size(7.0, 7.0)
        .radius(3.5)
        .fill(color)
        .label(format::status_name(status))
        .help(format::status_name(status))
}

/// A button: `primary` in the signal colour (one per card), otherwise a quiet plate.
pub fn button(k: K, key: &str, label: &str, primary: bool) -> El {
    let (fill, hover, color) = if primary {
        (k.ui.signal, k.ui.signal_hover, k.ui.on_signal)
    } else {
        (k.ui.raised, k.ui.raised_hover, k.ui.text)
    };
    let mut b = row()
        .key(key.to_owned())
        .h(44.0)
        .px(18.0)
        .gap(8.0)
        .center()
        .radius(k.radii().plate + 4.0)
        .fill(fill)
        .hover_fill(hover)
        .press_scale(0.97)
        .role("button")
        .label(label.to_owned())
        .focusable(true)
        .child(
            text(label.to_owned())
                .font(k.style(1, Weight::Emphasis))
                .color(color),
        );
    if !primary {
        b = b.border(1.0, k.ui.rule);
    }
    b
}

/// A round icon button (close, share).
pub fn icon_button(k: K, key: &str, i: &'static Icon, label: &str) -> El {
    el().key(key.to_owned())
        .size(36.0, 36.0)
        .center()
        .radius(18.0)
        .fill(k.ui.raised)
        .hover_fill(k.ui.raised_hover)
        .press_scale(0.94)
        .role("button")
        .label(label.to_owned())
        .focusable(true)
        .child(glyph(i, 18.0, k.ui.text2))
}

/// Progress through a set as a thin rule, filled in the set's tone.
pub fn progress(k: K, found: usize, total: usize, color: rune::Color) -> El {
    let share = if total == 0 {
        0.0
    } else {
        (found as f32 / total as f32).min(1.0)
    };
    el().w_full()
        .h(3.0)
        .radius(1.5)
        .fill(k.ui.track)
        .role("progressbar")
        .label(format!("{found} of {total}"))
        .child(el().w_frac(share).h_full().radius(1.5).fill(color))
}

/// A skeleton line while something loads.
pub fn skeleton(k: K, rows: usize) -> El {
    let mut c = rune::col()
        .w_full()
        .px(16.0)
        .gap(14.0)
        .py(8.0)
        .label("Loading");
    for i in 0..rows {
        let w = [0.62, 0.48, 0.7, 0.4, 0.56][i % 5];
        c = c.child(
            row()
                .gap(12.0)
                .items_center()
                .child(el().size(22.0, 22.0).radius(11.0).fill(k.ui.rule_soft))
                .child(
                    rune::col()
                        .grow(1.0)
                        .gap(6.0)
                        .child(el().w_frac(w).h(11.0).radius(4.0).fill(k.ui.rule))
                        .child(el().w_frac(w * 0.5).h(9.0).radius(4.0).fill(k.ui.rule_soft)),
                ),
        );
    }
    c
}

#[cfg(test)]
mod tests {
    use atlas_theme::Theme;

    /// Rune registers each of the app's font files under the family the theme asks for.
    #[test]
    fn rune_registers_the_fonts_under_the_themes_faces() {
        let ty = Theme::fallback().typography();
        for (url, face) in crate::FONTS.iter().zip([ty.text_face(), ty.display_face()]) {
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../static")
                .join(url.trim_start_matches('/'));
            let woff2 = std::fs::read(&path).expect("font file");
            let sfnt = rune::text::decode_woff2(&woff2).expect("decodes");
            assert_eq!(rune::text::add_font(sfnt), vec![face.to_owned()], "{url}");
        }
    }
}
