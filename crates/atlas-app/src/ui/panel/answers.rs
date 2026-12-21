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
    if r.intent == Intent::BestCar {
        return best_car(s, k, r);
    }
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
                v.spawns.map(spawns_text),
                v.chapter.map(|c| format!("Ch {c}")),
            ]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(", ");
            let id = v.id.clone();
            let mut row_el = press_row(k, format!("rank/{id}"), format!("{}. {}", i + 1, v.name))
                .on_press(move |s: &mut State| s.open_entity(&id))
                .child(rank_numeral(k, i))
                .child(two_lines(k, &v.name, Some(meta)));
            if let Some(speed) = v.speed {
                row_el = row_el.child(rating_figure(k, speed));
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
        c = c.child(footnote(k, format!("Ranked by {what}. {} of {} {noun} have one on record; the rest are unknown, not zero.", cov.known, cov.known + cov.unknown)));
    }
    c
}

fn spawns_text(n: f64) -> String {
    if n == 1.0 {
        "1 spawn".to_owned()
    } else {
        format!("{n} spawns")
    }
}

/// A ranking's small numeral, in the quiet tier.
fn rank_numeral(k: K, i: usize) -> El {
    text(format!("{}", i + 1))
        .font(k.small().features("'tnum' 1"))
        .color(k.ui.muted)
        .w(22.0)
}

/// A 0-10 rating at a row's end: the figure over a thin monochrome bar (lists are monochrome).
fn rating_figure(k: K, rating: f64) -> El {
    col()
        .w(64.0)
        .gap(5.0)
        .items_end()
        .label(format!("Speed rating {rating:.1} of 10"))
        .child(
            text(format!("{rating:.1}"))
                .font(k.strong().features("'tnum' 1"))
                .color(k.ui.text_strong),
        )
        .child(kit::bar(k, (rating / 10.0) as f32, k.ui.text3, 2.0))
}

/// A quiet note under an answer.
fn footnote(k: K, note: String) -> El {
    text(note)
        .font(k.small())
        .color(k.ui.subtle)
        .wrap()
        .px(16.0)
}

/// The chapter picker: five 44 px plates; the chosen one is a bleach plate with night text
/// (an "on" state, not the signal).
fn chapter_plates(s: &State, k: K) -> El {
    let mut plates = row().gap(6.0).role("radiogroup").label("Your chapter");
    for n in 1..=5u8 {
        let on = n == s.chapter;
        let plate = el()
            .key(format!("chapter/{n}"))
            .size(44.0, 44.0)
            .center()
            .radius(k.radii().plate)
            .fill(if on { k.ui.text } else { k.ui.raised })
            .hover_fill(if on { k.ui.text } else { k.ui.raised_hover })
            .focus_ring(2.0, 2.0, k.ui.rule_focus)
            .role("radio")
            .checked(on)
            .label(format!("Chapter {n}"))
            .focusable(true)
            .on_press(move |s: &mut State| s.pick_chapter(n))
            .child(
                text(n.to_string())
                    .font(k.style(1, Weight::Emphasis).features("'tnum' 1"))
                    .color(if on { k.ui.page } else { k.ui.text2 }),
            );
        plates = plates.child(if on {
            plate
        } else {
            plate.border(1.0, k.ui.rule)
        });
    }
    row()
        .px(16.0)
        .gap(14.0)
        .items_center()
        .child(text("Chapter").font(k.label()).color(k.ui.muted))
        .child(plates.on_key(scrub_chapter))
}

/// Left and Right step through the chapters; the map redraws with each.
fn scrub_chapter(s: &mut State, e: &rune::KeyEvent, _: &mut rune::Tx) -> bool {
    let next = match e.key {
        rune::Key::Left => s.chapter.saturating_sub(1),
        rune::Key::Right => s.chapter + 1,
        _ => return false,
    };
    s.pick_chapter(next.clamp(1, 5));
    true
}

/// What the map shows for the chapter: the located records a source dates by it.
fn unlocked_line(s: &State, k: K) -> El {
    let Some(atlas) = &s.atlas else { return el() };
    let tallies = crate::unlocks::tally(atlas, s.chapter);
    if tallies.is_empty() {
        return text(format!(
            "No mapped robbery, property or business is dated to chapter {} or before.",
            s.chapter
        ))
        .font(k.small())
        .color(k.ui.muted)
        .wrap()
        .px(16.0);
    }
    let parts: Vec<String> = tallies.iter().map(crate::unlocks::tally_text).collect();
    text(format!(
        "On the map by chapter {}: {}. Names mark what this chapter opens.",
        s.chapter,
        parts.join(", ")
    ))
    .font(k.small())
    .color(k.ui.muted)
    .wrap()
    .px(16.0)
}

pub(super) fn planner(s: &State, k: K, plan: &atlas_core::planner::PlannerResult) -> El {
    let mut c = col()
        .w_full()
        .gap(22.0)
        .child(answer_head(
            k,
            Intent::Plan,
            "What a chapter opens up, ranked",
            s.current_route().to_url(),
        ))
        .child(
            col().w_full().gap(10.0).child(chapter_plates(s, k)).child(unlocked_line(s, k)).child(footnote(
                k,
                format!(
                    "Records a source puts after chapter {} are left out. Most have no sourced chapter; they stay in, unconfirmed.",
                    s.chapter
                ),
            )),
        );
    for section in plan.sections.iter().filter(|s| !s.candidates.is_empty()) {
        c = c.child(plan_section(k, section));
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

fn plan_section(k: K, section: &atlas_core::planner::Section) -> El {
    let aside =
        (section.total > section.candidates.len() as u64).then(|| section.total.to_string());
    let mut list = col().w_full().px(4.0);
    for cand in &section.candidates {
        list = list.child(plan_row(k, &section.kind, cand));
    }
    col()
        .w_full()
        .gap(4.0)
        .child(section_head(k, format::plan_section(&section.kind), aside))
        .child(
            text(section.note.clone())
                .font(k.small())
                .color(k.ui.subtle)
                .wrap()
                .px(16.0)
                .pb(4.0),
        )
        .child(list)
}

fn fact_num(cand: &atlas_core::planner::Candidate, key: &str) -> Option<f64> {
    cand.facts
        .iter()
        .find(|f| f.key == key && f.status != "unknown")
        .and_then(|f| f.value.as_num())
}

/// A candidate's quiet line: for cars, the chapter a source gives; for trucks, their seats.
fn plan_sub(kind: &str, cand: &atlas_core::planner::Candidate) -> Option<String> {
    if kind != "hypercar" && kind != "truck" {
        return None;
    }
    let chapter = fact_num(cand, "availableFromChapter").map(|c| format!("From chapter {c}"));
    let seats = fact_num(cand, "seats")
        .filter(|_| kind == "truck")
        .map(|n| format!("{n} seats"));
    let parts: Vec<String> = [chapter, seats].into_iter().flatten().collect();
    (!parts.is_empty()).then(|| parts.join(", "))
}

/// The value at a candidate's end. Trucks rank by cargo; where no source gives it, that says so
/// (they then rank by seats, which are not cargo).
fn plan_value(k: K, kind: &str, cand: &atlas_core::planner::Candidate) -> El {
    if kind == "truck" {
        return match fact_num(cand, "cargoCapacity") {
            Some(n) => text(format!("Cargo {n}"))
                .font(k.strong().features("'tnum' 1"))
                .color(k.ui.text_strong),
            None => text("Cargo unknown").font(k.small()).color(k.ui.faint),
        };
    }
    match format::candidate_value(kind, &cand.facts) {
        Some(v) => text(v)
            .font(k.strong().features("'tnum' 1"))
            .color(k.ui.text_strong),
        None => el(),
    }
}

fn plan_row(k: K, kind: &str, cand: &atlas_core::planner::Candidate) -> El {
    let id = cand.id.clone();
    press_row(k, format!("plan/{kind}/{id}"), cand.name.clone())
        .on_press(move |s: &mut State| s.open_entity(&id))
        .child(two_lines(k, &cand.name, plan_sub(kind, cand)))
        .child(plan_value(k, kind, cand))
}

// ---------------------------------------------------------------- best car

/// Only what sets a car apart: a sourced chapter, or that no spawn is mapped. Undated is the
/// rule, said once under the list.
fn reach_text(a: &crate::best::Assessment) -> Option<String> {
    use crate::best::Reach;
    match a.reach {
        Reach::Dated => a.chapter.map(|c| format!("From chapter {c}")),
        Reach::Spawns => None,
        Reach::Unknown => Some("No spawn mapped".to_owned()),
    }
}

fn best_meta(a: &crate::best::Assessment) -> String {
    [
        reach_text(a),
        (a.spawns > 0).then(|| spawns_text(a.spawns as f64)),
        a.tracker.as_ref().map(|t| match t.as_str() {
            "None" => "No tracker".to_owned(),
            t => format!("{t} tracker"),
        }),
        a.price.map(format::money),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(", ")
}

fn best_car(s: &State, k: K, r: &Ranking) -> El {
    let mut c = col()
        .w_full()
        .gap(18.0)
        .child(answer_head(
            k,
            r.intent,
            "The fastest car you can get by your chapter",
            s.current_route().to_url(),
        ))
        .child(chapter_plates(s, k));
    if let Some(pick) = r.leaders.iter().find(|d| !places_of(d).is_empty()) {
        let label = match s.best_car_spawn() {
            Some((_, at)) => format!(
                "Route to the nearest {}, {}",
                pick.entity.name,
                format::distance(distance_from(s.me, at).unwrap_or(0.0))
            ),
            None => format!("Route to the nearest {}", pick.entity.name),
        };
        c = c.child(
            el().w_full().px(16.0).child(
                button(k, "best/route", &label, true)
                    .w_full()
                    .on_press(|s: &mut State| s.route_best_car()),
            ),
        );
    }
    let mut list = col().w_full().px(4.0);
    for (i, e) in r.page.items.iter().enumerate() {
        let Some(a) = crate::best::assess(e, s.chapter) else {
            continue;
        };
        let id = e.id.clone();
        let mut row_el = press_row(k, format!("best/{id}"), format!("{}. {}", i + 1, e.name))
            .on_press(move |s: &mut State| s.open_entity(&id))
            .child(rank_numeral(k, i))
            .child(two_lines(k, &e.name, Some(best_meta(&a))));
        row_el = row_el.child(match a.speed {
            Some(speed) => rating_figure(k, speed),
            None => text("Unknown").font(k.small()).color(k.ui.faint),
        });
        list = list.child(row_el);
    }
    c.child(list).child(footnote(
        k,
        format!(
            "Ranked by speed rating out of 10, then acceleration and the lighter tracker. Cars a source dates at or before chapter {} come first; most cars have no sourced chapter, so they follow, unconfirmed, not ruled out. Unknown ratings rank last.",
            s.chapter
        ),
    ))
}

// ---------------------------------------------------------------- the hunt

pub(super) fn hunt(s: &State, k: K) -> El {
    let Some(cat) = s.hunt.as_deref().and_then(|id| s.category(id)) else {
        return el();
    };
    let tone = k.tone(s.layer(&cat.layer).map_or("bone", |l| l.tone.as_str()));
    let total = cat.total.unwrap_or(cat.count).get() as usize;
    let found = s.found_in(&cat.id);
    let collectible = cat.collectible;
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
    let c = col().w_full().gap(16.0).child(head).child(hunt_next(s, k));
    if !collectible {
        let mut list = col().w_full().px(4.0);
        for h in s.hunt_hits.iter().take(80) {
            list = list.child(hit_row(s, k, h, 0));
        }
        return c.child(list);
    }
    let mut groups = col().w_full().gap(18.0);
    for g in s.hunt_groups() {
        groups = groups.child(hunt_group(s, k, &g, tone));
    }
    c.child(groups)
}

/// The hunt's one primary action: "Next" routes to the nearest place still missing; while it
/// routes, "Mark found" marks it and routes on.
fn hunt_next(s: &State, k: K) -> El {
    if let Some(target) = s.hunt_target_hit() {
        let (id, cat) = (target.place.id.clone(), target.place.category.clone());
        let label = format!("Mark {} found", crate::hunt::row_name(target));
        return el().w_full().px(16.0).child(
            button(k, "hunt/found", &label, true)
                .w_full()
                .on_press(move |s: &mut State| s.toggle_found(&id, &cat)),
        );
    }
    let label = match s.hunt_next() {
        Some(h) => format!(
            "Next: {}, {}",
            crate::hunt::row_name(h),
            format::distance(distance_from(s.me, place_xy(h)).unwrap_or(0.0))
        ),
        None if s.me.is_some() => return el(),
        None => "Next".to_owned(),
    };
    el().w_full().px(16.0).child(
        button(k, "hunt/next", &label, true)
            .w_full()
            .on_press(|s: &mut State| s.hunt_nearest()),
    )
}

/// A 2 px progress rule in the set's tone.
fn district_rule(k: K, found: usize, total: usize, tone: rune::Color) -> El {
    let share = if total == 0 {
        0.0
    } else {
        (found as f32 / total as f32).min(1.0)
    };
    el().w_full()
        .h(2.0)
        .radius(1.0)
        .fill(k.ui.track)
        .role("progressbar")
        .label(format!("{found} of {total} found"))
        .child(el().w_frac(share).h_full().radius(1.0).fill(tone))
}

fn hunt_group(s: &State, k: K, g: &crate::hunt::HuntGroup, tone: rune::Color) -> El {
    let head = col()
        .w_full()
        .px(16.0)
        .gap(8.0)
        .child(
            row()
                .w_full()
                .items_center()
                .gap(8.0)
                .child(
                    text(g.name.clone())
                        .font(k.style(0, Weight::Emphasis))
                        .color(k.ui.text3)
                        .role("heading")
                        .grow(1.0)
                        .truncate(),
                )
                .child(trailing(k, format!("{} of {}", g.found, g.total()))),
        )
        .child(district_rule(k, g.found, g.total(), tone));
    let mut rows = col().w_full().px(4.0).pt(4.0);
    for &i in &g.rows {
        rows = rows.child(hunt_row(s, k, &s.hunt_hits[i]));
    }
    col().w_full().child(head).child(rows)
}

pub(super) fn hunt_row(s: &State, k: K, h: &PlaceHit) -> El {
    let found = s.is_found(&h.place.id);
    let (id, cat) = (h.place.id.clone(), h.place.category.clone());
    let name = crate::hunt::row_name(h);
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
    let open = h.place.id.clone();
    let sub = distance_from(s.me, place_xy(h)).map(format::distance);
    let routed = s.hunt_target.as_deref() == Some(h.place.id.as_str());
    let mut r = press_row(k, format!("hunt/{open}"), name.clone())
        .on_press(move |s: &mut State| s.open_place(&open))
        .child(two_lines(k, &name, sub));
    if routed {
        // The place being routed to: the route's own colour.
        r = r.child(glyph(&icons::ROUTE, 18.0, k.ui.signal).label("Routing here"));
    }
    r = r.child(check);
    if found {
        r = r.opacity(0.55);
    }
    r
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
