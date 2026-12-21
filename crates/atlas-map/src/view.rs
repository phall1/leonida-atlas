//! The map in a Rune view: the effect slot the renderer paints, the labels over it as Rune
//! text, and the gesture handlers that drive the [`MapModel`].

use rune::{
    Drag, El, GesturePhase, MagnifyEvent, Phase, PointerButton, PointerEvent, RotateEvent,
    TextStyle, Tx, WheelEvent, el, text,
};

use crate::labels::{self, Label};
use crate::model::{self, MapModel, Scroll};
use crate::palette::MapPalette;

/// The effect slot's key; the compositor finds the slot by its mark.
pub const SLOT_KEY: &str = "atlas-map/slot";

/// The map: put it where the map goes, with a `mark` the compositor paints and a `lens` from the
/// app's state to its [`MapModel`]. The handlers move the camera, pick on tap and report
/// [`crate::MapEvent`]s (`MapModel::take_events`).
pub fn map_view<S: 'static>(model: &MapModel, mark: u32, lens: fn(&mut S) -> &mut MapModel) -> El {
    let frame = model.layout();
    let placed = labels::layout(&model.scene, &model.index(), &model.camera, &frame);
    let palette = model.scene.palette;
    let mut root = el()
        .key("atlas-map")
        .w_full()
        .h_full()
        .clip_soft(0.0)
        .child(rune::effect(mark).key(SLOT_KEY).w_full().h_full());
    for label in &placed {
        root = root.child(label_el(label, &palette));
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

/// A label as Rune text in its box, with a halo of hard shadows.
fn label_el(l: &Label, palette: &MapPalette) -> El {
    let (size, weight, halo) = l.style.metrics();
    let paint = l.style.paint(palette);
    let color = paint.color.with_alpha(paint.color.a * l.alpha).rune();
    let mut t = text(&*l.text)
        .font(TextStyle::new(size, weight))
        .color(color)
        .nowrap();
    if halo > 0.0 {
        let h = paint.halo.with_alpha(paint.halo.a * l.alpha).rune();
        let r = halo * 0.55;
        for (dx, dy) in [
            (r, 0.0),
            (-r, 0.0),
            (0.0, r),
            (0.0, -r),
            (r, r),
            (-r, -r),
            (r, -r),
            (-r, r),
        ] {
            t = t.text_shadow(dx, dy, 0.0, h);
        }
        t = t.text_shadow(0.0, 0.0, halo, h);
    }
    // Keyed by text, so a label that stays keeps its element as the map moves.
    el().key(format!("atlas-map/label/{:?}/{}", l.style, l.text))
        .absolute(l.x as f32, l.y as f32)
        .size(l.w as f32, l.h as f32)
        .center()
        .child(t)
}
