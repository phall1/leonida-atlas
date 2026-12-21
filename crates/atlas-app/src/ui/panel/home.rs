//! The home view: suggestions, browse, collectible sets, layers and themes.

use super::*;

pub(super) fn home(s: &State, k: K) -> El {
    col()
        .w_full()
        .gap(24.0)
        .child(suggestions(s, k))
        .child(browse(s, k))
        .child(collectibles(s, k))
        .child(layers(s, k))
        .child(themes(s, k))
}

pub(super) fn intent_label(s: &State, intent: Intent) -> String {
    if intent != Intent::Flamingos {
        return intent.title().to_owned();
    }
    let total = s
        .category(FLAMINGOS)
        .map_or(125.0, |c| c.total.unwrap_or(c.count).get());
    format!("Flamingos ({}/{total})", s.found_in(FLAMINGOS))
}

pub(super) fn intent_tone(intent: Intent) -> &'static str {
    match intent {
        Intent::Cars | Intent::BestCar => "slate",
        Intent::Scores => "clay",
        Intent::Flamingos => "brass",
        Intent::Plan => "sage",
    }
}

pub(super) fn intent_row(s: &State, k: K, intent: Intent) -> El {
    let label = intent_label(s, intent);
    let glyph_icon = match intent {
        Intent::Cars | Intent::BestCar => &icons::CAR,
        Intent::Scores => &icons::DOLLAR,
        Intent::Flamingos => &icons::STAR,
        Intent::Plan => &icons::FLAG,
    };
    press_row(k, format!("intent/{}", intent.id()), label.clone())
        .on_press(move |s: &mut State| s.pick_intent(intent))
        .child(glyph(glyph_icon, 20.0, k.tone(intent_tone(intent))))
        .child(
            text(label)
                .font(k.body())
                .color(k.ui.text)
                .grow(1.0)
                .truncate(),
        )
        .child(glyph(&icons::CHEVRON, 14.0, k.ui.faint))
}

pub(super) fn suggestions(s: &State, k: K) -> El {
    let mut c = col().w_full().gap(2.0).px(4.0);
    for q in &s.recent {
        let q2 = q.clone();
        c = c.child(
            press_row(k, format!("recent/{q}"), format!("Search again: {q}"))
                .on_press(move |s: &mut State| s.pick_recent(&q2))
                .child(glyph(&icons::CLOCK, 18.0, k.ui.subtle))
                .child(
                    text(q.clone())
                        .font(k.body())
                        .color(k.ui.text2)
                        .grow(1.0)
                        .truncate(),
                ),
        );
    }
    for intent in Intent::ALL {
        c = c.child(intent_row(s, k, intent));
    }
    col()
        .w_full()
        .child(section_head(k, "Ask the atlas", None))
        .child(c)
}

/// Every list, with how many records it holds.
pub(super) fn browse(s: &State, k: K) -> El {
    let Some(atlas) = &s.atlas else {
        return el();
    };
    let mut list = col().w_full().px(4.0).gap(0.0);
    for l in crate::browse::LISTS {
        let n = if l.kind == crate::browse::CATEGORY {
            s.categories().len()
        } else {
            atlas.entities_of(Some(l.kind)).len()
        };
        if n == 0 {
            continue;
        }
        let kind = l.kind;
        let icon = match kind {
            "vehicle" => &icons::CAR,
            "weapon" => &icons::CROSSHAIR,
            "robbery" => &icons::SAFE,
            "mission" => &icons::FLAG,
            "property" => &icons::HOUSE,
            "business" => &icons::SKULL,
            "character" => &icons::PIN,
            "collectible" | "reward" => &icons::STAR,
            "species" => &icons::PAW,
            _ => &icons::LAYERS,
        };
        list = list.child(
            press_row(k, format!("browse/{kind}"), format!("{}, {n}", l.title))
                .min_h(42.0)
                .on_press(move |s: &mut State| s.open_list_kind(kind))
                .child(glyph(icon, 18.0, k.tone(l.tone)))
                .child(
                    text(l.title)
                        .font(k.body())
                        .color(k.ui.text)
                        .grow(1.0)
                        .truncate(),
                )
                .child(trailing(k, format::thousands(n as f64)))
                .child(glyph(&icons::CHEVRON, 14.0, k.ui.faint)),
        );
    }
    col()
        .w_full()
        .child(section_head(k, "Browse", Some("⌘K finds anything".into())))
        .child(list)
}

pub(super) fn collectibles(s: &State, k: K) -> El {
    let mut sets: Vec<(&atlas_core::model::Category, usize)> = s
        .categories()
        .iter()
        .filter(|c| c.collectible && c.layer == "collectibles")
        .map(|c| (c, s.found_in(&c.id)))
        .collect();
    if sets.is_empty() {
        return el();
    }
    let total = |c: &atlas_core::model::Category| c.total.unwrap_or(c.count).get() as usize;
    sets.sort_by(|a, b| (b.1 > 0).cmp(&(a.1 > 0)).then(total(b.0).cmp(&total(a.0))));
    let shown = if s.all_sets {
        sets.len()
    } else {
        SETS_SHOWN.min(sets.len())
    };
    let color = k.tone(s.layer("collectibles").map_or("bone", |l| l.tone.as_str()));
    let mut list = col().w_full().px(4.0).gap(2.0);
    for (c, found) in &sets[..shown] {
        let (id, name, total) = (c.id.clone(), c.name.clone(), total(c));
        list = list.child(
            press_row(
                k,
                format!("set/{id}"),
                format!("Hunt {name}: {found} of {total} found"),
            )
            .on_press(move |s: &mut State| s.start_hunt(&id))
            .child(
                col()
                    .grow(1.0)
                    .gap(7.0)
                    .child(
                        row()
                            .w_full()
                            .gap(8.0)
                            .child(
                                text(name)
                                    .font(k.body())
                                    .color(k.ui.text)
                                    .grow(1.0)
                                    .truncate(),
                            )
                            .child(trailing(k, format!("{found}/{total}"))),
                    )
                    .child(progress(k, *found, total, color)),
            ),
        );
    }
    let more = (sets.len() > SETS_SHOWN).then(|| {
        let label = if s.all_sets {
            "Fewer".to_owned()
        } else {
            format!("All {}", sets.len())
        };
        text_link(k, "sets/more", &label, |s: &mut State| {
            s.all_sets = !s.all_sets
        })
    });
    let (all_found, all_total) = s.completion();
    let aside = (all_total > 0).then(|| {
        format!(
            "{} of {} · {}%",
            format::thousands(all_found as f64),
            format::thousands(all_total as f64),
            (all_found * 100 / all_total.max(1))
        )
    });
    let mut head = row()
        .w_full()
        .items_center()
        .child(section_head(k, "Collectibles", aside).grow(1.0));
    if let Some(m) = more {
        head = head.child(m.mr(16.0));
    }
    col().w_full().child(head).child(list)
}

pub(super) fn text_link(k: K, key: &str, label: &str, on: fn(&mut State)) -> El {
    el().key(key.to_owned())
        .role("button")
        .label(label.to_owned())
        .focusable(true)
        .px(4.0)
        .py(2.0)
        .on_press(on)
        .child(
            text(label.to_owned())
                .font(k.style(0, Weight::Emphasis))
                .color(k.ui.signal_text_soft),
        )
}

pub(super) fn layers(s: &State, k: K) -> El {
    let any_on = s.layers().iter().any(|l| !s.hidden.contains(&l.id));
    let toggle_all = if any_on { "Hide all" } else { "Show all" };
    let mut list = col().w_full().px(4.0).gap(0.0);
    for layer in s.layers() {
        let on = !s.hidden.contains(&layer.id);
        let count: f64 = s
            .categories()
            .iter()
            .filter(|c| c.layer == layer.id)
            .map(|c| c.count.get())
            .sum();
        let id = layer.id.clone();
        let tone = k.tone(&layer.tone);
        list = list.child(
            press_row(k, format!("layer/{id}"), layer.name.clone())
                .min_h(40.0)
                .role("switch")
                .checked(on)
                .help(layer.description.clone())
                .on_press(move |s: &mut State| s.toggle_layer(&id))
                .child(glyph(
                    layer_glyph(&layer.id),
                    18.0,
                    if on { tone } else { k.ui.faint },
                ))
                .child(
                    text(layer.name.clone())
                        .font(k.body())
                        .color(if on { k.ui.text } else { k.ui.subtle })
                        .grow(1.0)
                        .truncate(),
                )
                .child(trailing(k, format::thousands(count)))
                .child(switch(k, on, tone)),
        );
    }
    let on_all = !any_on;
    let head = row()
        .w_full()
        .items_center()
        .child(section_head(k, "On the map", None).grow(1.0))
        .child(
            el().key("layers/all")
                .role("button")
                .label(toggle_all)
                .focusable(true)
                .px(4.0)
                .py(2.0)
                .mr(16.0)
                .on_press(move |s: &mut State| s.set_all_layers(on_all))
                .child(
                    text(toggle_all)
                        .font(k.style(0, Weight::Emphasis))
                        .color(k.ui.signal_text_soft),
                ),
        );
    col().w_full().child(head).child(list)
}

pub(super) fn switch(k: K, on: bool, tone: rune::Color) -> El {
    let spring = kit::spring(k.t);
    el().size(30.0, 18.0)
        .radius(9.0)
        .fill(if on { tone } else { k.ui.track })
        .motion(spring)
        .a11y_hidden()
        .child(
            el().size(14.0, 14.0)
                .radius(7.0)
                .fill(if on { k.ui.on_found } else { k.ui.control })
                .absolute(if on { 14.0 } else { 2.0 }, 2.0)
                .motion(spring),
        )
}

pub(super) fn themes(s: &State, k: K) -> El {
    let mut seg = row()
        .w_full()
        .padding(3.0)
        .gap(2.0)
        .radius(k.radii().plate + 4.0)
        .fill(k.ui.raised)
        .border(1.0, k.ui.rule)
        .role("radiogroup")
        .label("Theme");
    for t in Theme::all() {
        let on = t.id() == s.theme.id();
        let id = t.id().to_owned();
        seg = seg.child(
            el().key(format!("theme/{id}"))
                .grow(1.0)
                .h(32.0)
                .center()
                .radius(k.radii().plate + 2.0)
                .fill(if on {
                    k.ui.raised_hover
                } else {
                    k.ui.raised.alpha(0.0)
                })
                .role("radio")
                .checked(on)
                .label(t.name().to_owned())
                .focusable(true)
                .on_press(move |s: &mut State| s.pick_theme(&id))
                .child(
                    text(t.name().to_owned())
                        .font(k.style(1, if on { Weight::Emphasis } else { Weight::Body }))
                        .color(if on { k.ui.text_strong } else { k.ui.muted }),
                ),
        );
    }
    col()
        .w_full()
        .child(section_head(k, "Theme", None))
        .child(el().w_full().px(16.0).child(seg))
}
