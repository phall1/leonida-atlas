//! The map in a Rune view: the effect slot the renderer paints, the labels over it as Rune
//! text, and the gesture handlers that drive the [`MapModel`].

use rune::{
    Drag, El, GesturePhase, MagnifyEvent, Phase, PointerButton, PointerEvent, RotateEvent, Tx,
    WheelEvent, el, text,
};

use crate::fonts::MapFonts;
use crate::labels::{Label, LabelKey};
use crate::model::{self, MapModel, Scroll};
use crate::palette::MapPalette;

/// The effect slot's key; the compositor finds the slot by its mark.
pub const SLOT_KEY: &str = "atlas-map/slot";

/// The map: put it where the map goes, with a `mark` the compositor paints and a `lens` from the
/// app's state to its [`MapModel`]. The handlers move the camera, pick on tap and report
/// [`crate::MapEvent`]s (`MapModel::take_events`).
pub fn map_view<S: 'static>(model: &MapModel, mark: u32, lens: fn(&mut S) -> &mut MapModel) -> El {
    let placed = model.labels(&model.layout());
    let (palette, fonts) = (model.scene.palette, model.scene.fonts);
    let mut root = el()
        .key("atlas-map")
        .w_full()
        .h_full()
        .clip_soft(0.0)
        .child(rune::effect(mark).key(SLOT_KEY).w_full().h_full());
    for label in &placed {
        root = root.child(label_el(label, &palette, &fonts));
    }
    handlers(root, lens)
}

fn handlers<S: 'static>(root: El, lens: fn(&mut S) -> &mut MapModel) -> El {
    root.hit()
        .on_layout(move |s: &mut S, r: [f32; 4]| lens(s).resize(f64::from(r[2]), f64::from(r[3])))
        .pointer_buttons([PointerButton::Secondary])
        .on_drag(move |s: &mut S, d: &mut Drag, tx: &mut Tx| drag(lens(s), d, tx))
        .on_wheel(move |s: &mut S, ev: WheelEvent, tx: &mut Tx| {
            let scroll = Scroll {
                touch: ev.touch,
                precise: ev.precise,
                phase: phase(ev.phase, ev.cancelled),
                t: ev.time.unwrap_or_else(|| tx.clock()),
            };
            let (dx, dy) = (f64::from(ev.dx), f64::from(ev.dy));
            lens(s).scroll(dx, dy, f64::from(ev.x), f64::from(ev.y), scroll);
            true
        })
        .on_magnify(move |s: &mut S, ev: MagnifyEvent, tx: &mut Tx| {
            let (delta, x, y) = (f64::from(ev.delta), f64::from(ev.x), f64::from(ev.y));
            if ev.wheel {
                // Ctrl + wheel: a notch glides like the wheel; a trackpad's steps follow at once.
                if ev.ticks.is_some() {
                    lens(s).magnify_glide(delta, x, y);
                } else {
                    lens(s).magnify(delta, x, y);
                }
            } else {
                let p = phase(ev.phase, ev.cancelled);
                lens(s).pinch(delta, x, y, tx.clock(), p);
            }
            true
        })
        .on_rotate(move |s: &mut S, ev: RotateEvent, tx: &mut Tx| {
            let p = phase(ev.phase, ev.cancelled);
            let (x, y) = (f64::from(ev.x), f64::from(ev.y));
            lens(s).twist(f64::from(ev.degrees), x, y, tx.clock(), p);
            true
        })
        .on_pointer_move_local(move |s: &mut S, ev: PointerEvent, _: &mut Tx| {
            if !ev.pressing {
                lens(s).hover(f64::from(ev.x), f64::from(ev.y));
            }
        })
}

fn drag(m: &mut MapModel, d: &Drag, tx: &Tx) {
    let (x, y) = (f64::from(d.x), f64::from(d.y));
    match d.phase {
        Phase::Down => {
            let mods = tx.mods();
            m.press(
                x,
                y,
                tx.button() == PointerButton::Secondary || mods.ctrl || mods.shift,
            );
        }
        Phase::Move => m.drag_to_at(x, y, d.time()),
        Phase::Up if d.cancelled() => m.cancel_drag(),
        Phase::Up => m.release_at(
            x,
            y,
            d.velocity.map(f64::from),
            d.clicks,
            d.touch(),
            d.time(),
        ),
    }
}

/// A Rune gesture phase as the model's.
fn phase(p: GesturePhase, cancelled: bool) -> model::GesturePhase {
    match p {
        GesturePhase::Began => model::GesturePhase::Began,
        GesturePhase::Moved => model::GesturePhase::Moved,
        GesturePhase::Ended if cancelled => model::GesturePhase::Cancelled,
        GesturePhase::Ended => model::GesturePhase::Ended,
    }
}

/// A label's element key: a letter for what it names and its id in hex. Nine bytes at most,
/// so Rune keeps it inline (no allocation per label per frame).
fn label_key(key: LabelKey, buf: &mut [u8; 9]) -> &str {
    let (kind, id) = match key {
        LabelKey::Region(i) => (b'r', i),
        LabelKey::Place(i) => (b'p', i),
        LabelKey::Result(i) => (b'm', i),
        LabelKey::Count(i) => (b'c', i),
    };
    buf[0] = kind;
    let mut len = 1;
    let mut started = false;
    for shift in (0..8).rev() {
        let nibble = (id >> (shift * 4)) & 0xf;
        if nibble != 0 || started || shift == 0 {
            started = true;
            buf[len] = b"0123456789abcdef"[nibble as usize];
            len += 1;
        }
    }
    std::str::from_utf8(&buf[..len]).expect("ASCII")
}

/// A label as Rune text in its box, with a halo stroked outside the glyphs (behind the fill).
fn label_el(l: &Label, palette: &MapPalette, fonts: &MapFonts) -> El {
    let paint = l.style.paint(palette);
    let color = paint.color.with_alpha(paint.color.a * l.alpha).rune();
    let mut t = text(&*l.text)
        .font(l.style.text_style(fonts))
        .color(color)
        .nowrap();
    let halo = l.style.halo();
    if halo > 0.0 {
        // The halo fades faster than the text (alpha squared), so a fading label never shows its
        // stroke through its fill (an embossed, smudged look).
        let a = paint.halo.a * l.alpha * l.alpha;
        t = t.text_stroke(halo, paint.halo.with_alpha(a).rune());
    }
    // Keyed by what it names, so a label that stays keeps its element as the map moves.
    let mut key = [0u8; 9];
    el().key(label_key(l.key, &mut key))
        .absolute(l.x as f32, l.y as f32)
        .size(l.w as f32, l.h as f32)
        .center()
        .child(t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn label_keys_are_short_and_distinct() {
        let mut a = [0u8; 9];
        let mut b = [0u8; 9];
        assert_eq!(label_key(LabelKey::Place(0), &mut a), "p0");
        assert_eq!(label_key(LabelKey::Region(0x1f), &mut a), "r1f");
        assert_eq!(label_key(LabelKey::Result(u32::MAX), &mut a), "mffffffff");
        assert_ne!(
            label_key(LabelKey::Count(7), &mut a),
            label_key(LabelKey::Place(7), &mut b)
        );
    }
}
