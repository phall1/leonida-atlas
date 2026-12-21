//! Answers: rankings, the chapter planner, the hunt and the route.

use super::*;

pub(super) fn answer_head(k: K, intent: Intent, aside: &str, share: String) -> El {
    row()
        .w_full()
        .px(16.0)
        .gap(12.0)
        .items_center()
        .child(
            el().w(3.0)
                .h(40.0)
                .radius(1.5)
                .fill(k.tone(intent_tone(intent))),
        )
        .child(
            col()
                .grow(1.0)
                .gap(4.0)
                .child(
                    text(intent.title())
                        .font(k.title())
                        .color(k.ui.text_strong)
                        .role("heading"),
                )
                .child(
                    text(aside.to_owned())
                        .font(k.label())
                        .color(k.ui.muted)
                        .wrap(),
                ),
        )
        .child(share_button(
            k,
            "answer/share",
            intent.title().to_owned(),
            share,
        ))
}

pub(super) fn ranking(s: &State, k: K, r: &Ranking) -> El {
    let (aside, noun, what) = match r.intent {
        Intent::Cars => (
            "Speed rating out of 10, and where they spawn",
            "vehicles",
            "speed rating",
        ),
        _ => ("Highest reported take first", "targets", "reported take"),
    };
    let mut c =
        col()
            .w_full()
            .gap(14.0)
            .child(answer_head(k, r.intent, aside, s.current_route().to_url()));
    let mut list = col().w_full().px(4.0);
    if r.intent == Intent::Cars {
        let rows = format::unique_by_name(
            r.page.items.iter().map(format::vehicle_row).collect(),
            |v| v.name.as_str(),
        );
        for (i, v) in rows.into_iter().enumerate() {
            let meta = [
                v.kind.clone(),
                v.spawns.map(|n| {
                    if n == 1.0 {
                        "1 spawn".to_owned()
                    } else {
                        format!("{n} spawns")
                    }
                }),
                v.chapter.map(|c| format!("Ch {c}")),
            ]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(", ");
            let id = v.id.clone();
            let mut row_el = press_row(k, format!("rank/{id}"), format!("{}. {}", i + 1, v.name))
                .on_press(move |s: &mut State| s.open_entity(&id))
                .child(
                    text(format!("{}", i + 1))
                        .font(k.strong().features("'tnum' 1"))
                        .color(k.ui.subtle)
                        .w(22.0),
                )
                .child(two_lines(k, &v.name, Some(meta)));
            if let Some(speed) = v.speed {
                row_el = row_el.child(
                    col()
                        .w(64.0)
                        .gap(5.0)
                        .items_end()
                        .label(format!("Speed rating {speed:.1} of 10"))
                        .child(
                            text(format!("{speed:.1}"))
                                .font(k.strong().features("'tnum' 1"))
                                .color(k.ui.text_strong),
                        )
                        .child(
                            el().w_full().h(3.0).radius(1.5).fill(k.ui.track).child(
                                el().w_frac((speed / 10.0).min(1.0) as f32)
                                    .h_full()
                                    .radius(1.5)
                                    .fill(k.ui.signal),
                            ),
                        ),
                );
            }
            list = list.child(row_el);
        }
    } else {
        for sr in r.page.items.iter().map(format::score_row) {
            let meta = [
                sr.security
                    .as_ref()
                    .map(|s| format!("{}{} security", s[..1].to_uppercase(), &s[1..])),
                sr.kind.clone(),
                sr.chapter.map(|c| format!("Ch {c}")),
            ]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(", ");
            let id = sr.id.clone();
            let mut row_el = press_row(k, format!("rank/{id}"), sr.name.clone())
                .on_press(move |s: &mut State| s.open_entity(&id))
                .child(two_lines(k, &sr.name, Some(meta)));
            if let Some(take) = sr.take {
                row_el = row_el.child(
                    text(take)
                        .font(k.strong().features("'tnum' 1"))
                        .color(k.ui.text_strong),
                );
            }
            list = list.child(row_el);
        }
    }
    c = c.child(list);
    if let Some(cov) = r.page.coverage.first().filter(|c| c.unknown > 0) {
        c = c.child(text(format!("Ranked by {what}. {} of {} {noun} have one on record; the rest are unknown, not zero.", cov.known, cov.known + cov.unknown)).font(k.small()).color(k.ui.subtle).wrap().px(16.0));
    }
    c
}

pub(super) fn planner(s: &State, k: K, plan: &atlas_core::planner::PlannerResult) -> El {
    let mut seg = row()
        .gap(2.0)
        .padding(3.0)
        .radius(k.radii().plate + 4.0)
        .fill(k.ui.raised)
        .border(1.0, k.ui.rule)
        .role("radiogroup")
        .label("Your chapter");
    for n in 1..=5u8 {
        let on = n == s.chapter;
        seg = seg.child(
            el().key(format!("chapter/{n}"))
                .size(40.0, 32.0)
                .center()
                .radius(k.radii().plate + 2.0)
                .fill(if on {
                    k.ui.signal
                } else {
                    k.ui.raised.alpha(0.0)
                })
                .hover_fill(if on {
                    k.ui.signal_hover
                } else {
                    k.ui.raised_hover
                })
                .role("radio")
                .checked(on)
                .label(format!("Chapter {n}"))
                .focusable(true)
                .on_press(move |s: &mut State| s.pick_chapter(n))
                .child(
                    text(n.to_string())
                        .font(k.style(1, Weight::Emphasis))
                        .color(if on { k.ui.on_signal } else { k.ui.text2 }),
                ),
        );
    }
    let mut c = col()
        .w_full()
        .gap(18.0)
        .child(answer_head(
            k,
            Intent::Plan,
            "What a chapter opens up, ranked",
            s.current_route().to_url(),
        ))
        .child(
            row()
                .px(16.0)
                .gap(12.0)
                .items_center()
                .child(text("Chapter").font(k.label()).color(k.ui.muted))
                .child(seg),
        );
    for section in plan.sections.iter().filter(|s| !s.candidates.is_empty()) {
        let aside =
            (section.total > section.candidates.len() as u64).then(|| section.total.to_string());
        let mut list = col().w_full().px(4.0);
        for cand in &section.candidates {
            let id = cand.id.clone();
            let mut r = press_row(k, format!("plan/{}/{id}", section.kind), cand.name.clone())
                .on_press(move |s: &mut State| s.open_entity(&id))
                .child(
                    text(cand.name.clone())
                        .font(k.body())
                        .color(k.ui.text)
                        .grow(1.0)
                        .truncate(),
                );
            if let Some(v) = format::candidate_value(&section.kind, &cand.facts) {
                r = r.child(
                    text(v)
                        .font(k.strong().features("'tnum' 1"))
                        .color(k.ui.text_strong),
                );
            }
            list = list.child(r);
        }
        c = c.child(
            col()
                .w_full()
                .child(section_head(k, format::plan_section(&section.kind), aside))
                .child(list),
        );
    }
    for note in &plan.unknowns {
        c = c.child(
            row()
                .px(16.0)
                .gap(8.0)
                .items_start()
                .child(status_dot(k, "unknown").mt(5.0))
                .child(
                    text(note.clone())
                        .font(k.small())
                        .color(k.ui.subtle)
                        .wrap()
                        .grow(1.0),
                ),
        );
    }
    c
}

pub(super) fn hunt(s: &State, k: K) -> El {
    let Some(cat) = s.hunt.as_deref().and_then(|id| s.category(id)) else {
        return el();
    };
    let tone = k.tone(s.layer(&cat.layer).map_or("bone", |l| l.tone.as_str()));
    let total = cat.total.unwrap_or(cat.count).get() as usize;
    let found = s.found_in(&cat.id);
    let collectible = cat.collectible;
    let mut open: Vec<&PlaceHit> = s
        .hunt_hits
        .iter()
        .filter(|h| !s.is_found(&h.place.id))
        .collect();
    if let Some(me) = s.me {
        open.sort_by(|a, b| {
            distance_from(Some(me), place_xy(a))
                .unwrap_or(0.0)
                .total_cmp(&distance_from(Some(me), place_xy(b)).unwrap_or(0.0))
        });
    }
    let done: Vec<&PlaceHit> = s
        .hunt_hits
        .iter()
        .filter(|h| s.is_found(&h.place.id))
        .collect();
    let head = row()
        .w_full()
        .px(16.0)
        .gap(12.0)
        .items_start()
        .child(big_glyph(k, &cat.id, &cat.layer, tone))
        .child(
            col()
                .grow(1.0)
                .gap(6.0)
                .child(
                    text(cat.name.clone())
                        .font(k.title())
                        .color(k.ui.text_strong)
                        .role("heading"),
                )
                .child(
                    text(if collectible {
                        format!("{found} of {total} found · {}%", found * 100 / total.max(1))
                    } else {
                        format!(
                            "{} on the map, nearest first",
                            format::thousands(s.hunt_hits.len() as f64)
                        )
                    })
                    .font(k.label().features("'tnum' 1"))
                    .color(k.ui.muted),
                )
                .child(if collectible {
                    progress(k, found, total, tone)
                } else {
                    el()
                }),
        )
        .child(
            icon_button(k, "hunt/close", &icons::CLOSE, "Stop hunting").on_press(
                |s: &mut State| {
                    s.home();
                },
            ),
        );
    let mut c = col().w_full().gap(16.0).child(head);
    if let Some(first) = open.first() {
        let label = match s.me {
            Some(me) => format!(
                "Nearest: {}, {}",
                first.place.name,
                format::distance(distance_from(Some(me), place_xy(first)).unwrap_or(0.0))
            ),
            None => "Route to the nearest".to_owned(),
        };
        c = c.child(
            el().w_full().px(16.0).child(
                button(k, "hunt/nearest", &label, true)
                    .w_full()
                    .on_press(|s: &mut State| s.hunt_nearest()),
            ),
        );
    }
    let mut list = col().w_full().px(4.0);
    for h in open.iter().take(80) {
        list = list.child(if collectible {
            hunt_row(s, k, h)
        } else {
            hit_row(s, k, h, 0)
        });
    }
    c = c.child(list);
    if !done.is_empty() {
        let mut list = col().w_full().px(4.0).opacity(0.6);
        for h in done {
            list = list.child(hunt_row(s, k, h));
        }
        c = c.child(
            col()
                .w_full()
                .child(section_head(k, "Found", Some(format!("{}", found))))
                .child(list),
        );
    }
    c
}

pub(super) fn hunt_row(s: &State, k: K, h: &PlaceHit) -> El {
    let found = s.is_found(&h.place.id);
    let (id, cat, name) = (
        h.place.id.clone(),
        h.place.category.clone(),
        h.place.name.clone(),
    );
    let check = el()
        .key(format!("check/{id}"))
        .size(28.0, 28.0)
        .center()
        .radius(14.0)
        .fill(if found { k.ui.found } else { k.ui.raised })
        .border(1.5, if found { k.ui.found } else { k.ui.control })
        .role("checkbox")
        .checked(found)
        .label(if found {
            format!("{name}: found")
        } else {
            format!("Mark {name} found")
        })
        .focusable(true)
        .on_press(move |s: &mut State| s.toggle_found(&id, &cat))
        .child(if found {
            glyph(&icons::CHECK, 16.0, k.ui.on_found)
        } else {
            el()
        });
    row()
        .w_full()
        .items_center()
        .child(hit_row(s, k, h, 0).grow(1.0).shrink())
        .child(check.mr(10.0))
}

/// The route's summary over the panel's content.
pub fn route_panel(k: K, route: &atlas_core::queries::route::Route) -> El {
    let mut steps = col().gap(4.0).pt(8.0);
    for step in route.steps.iter().take(6) {
        steps = steps.child(text(step.clone()).font(k.small()).color(k.ui.text3).wrap());
    }
    col()
        .mx(12.0)
        .padding(14.0)
        .radius(k.radii().panel)
        .fill(k.ui.raised)
        .border(1.0, k.ui.rule)
        .child(
            row()
                .w_full()
                .items_center()
                .gap(10.0)
                .child(glyph(&icons::ROUTE, 18.0, k.ui.signal))
                .child(
                    text(format!(
                        "{}, ~{}",
                        format::distance(route.distance as f64),
                        format::duration(route.seconds as f64)
                    ))
                    .font(k.strong().features("'tnum' 1"))
                    .color(k.ui.signal_text)
                    .grow(1.0),
                )
                .child(
                    button(k, "route/end", "End", false)
                        .h(32.0)
                        .px(12.0)
                        .on_press(|s: &mut State| s.end_route()),
                ),
        )
        .child(steps)
}
