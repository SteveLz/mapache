use crate::props::PanelCx;
use eframe::egui::{self, Color32, Pos2, Rect, RichText, Sense, Shape, Stroke, Vec2};
use mapache_core::{geodesy::Flat, DataSet, NodeIdx, WayIdx};
use mapache_editor::module::{ConnArm, ConnectivityPanel};
use mapache_editor::ActionCall;
use mapache_mod_lanes::connectivity::{self, format, parse, LaneId, Links};
use mapache_mod_lanes::junction;
use serde_json::json;

use crate::i18n::{tr, trf};
use crate::lanes_ui::{centre_shift, laid, turn_icon, turned, Strip};
use crate::ui::diagram;
use crate::{icons, theme};

mod layout;
use layout::{button_out, clockwise, lay_out, right_of, Layout, Middle, Road};

#[derive(Clone, Debug, PartialEq)]
pub struct Pick {
    pub way: String,
    pub lane: Option<LaneId>,
}

fn pick_key(node: &str) -> egui::Id {
    egui::Id::unique(("lane_connections", node))
}

pub fn picked(ctx: &egui::Context, node: &str) -> Option<Pick> {
    ctx.data(|d| d.get_temp(pick_key(node)))
}

pub fn set_picked(ctx: &egui::Context, node: &str, pick: Pick) {
    ctx.data_mut(|d| d.insert_temp(pick_key(node), pick));
}

#[derive(Clone, Copy, PartialEq)]
enum Does {
    Pick,
    ComeIn,
    Connect,
}

struct Button {
    at: Pos2,
    arm: usize,
    lane: LaneId,
    does: Does,
}

fn buttons(arms: &[ConnArm], from: usize, at: impl Fn(usize, f32) -> Pos2) -> Vec<Button> {
    let numbered = |xs: &[f32]| xs.iter().enumerate().map(|(k, &x)| (LaneId::N(k as u32 + 1), x)).collect::<Vec<_>>();
    let mut out = Vec::new();
    for (arm, a) in arms.iter().enumerate() {
        let mut add = |lanes: Vec<(LaneId, f32)>, does: Does| out.extend(lanes.into_iter().map(|(lane, x)| Button { at: at(arm, x), arm, lane, does }));
        let centre = || a.x_bw.map(|x| (LaneId::Bw, x)).into_iter().collect::<Vec<_>>();
        if arm == from {
            add([numbered(&a.x_in), centre()].concat(), Does::Pick);
        } else {
            add(numbered(&a.x_in), Does::ComeIn);
            add([numbered(&a.x_out), centre()].concat(), Does::Connect);
        }
    }
    out
}

fn button_at(buttons: &[Button], p: Pos2, reach: f32) -> Option<&Button> {
    buttons.iter().filter(|b| b.at.distance(p) <= reach).min_by(|a, b| a.at.distance_sq(p).total_cmp(&b.at.distance_sq(p)))
}

fn click_connection(value: Option<&str>, from: LaneId, to: LaneId) -> Option<String> {
    let mut links: Links = value.and_then(|v| parse(v).ok()).unwrap_or_default();
    let at = links.iter().position(|(f, _)| *f == from).unwrap_or_else(|| {
        links.push((from, Vec::new()));
        links.len() - 1
    });
    let tos = &mut links[at].1;
    let now = tos.iter().find(|(t, _)| *t == to).map(|x| x.1);
    tos.retain(|(t, _)| *t != to);
    match now {
        None => tos.push((to, false)),
        Some(false) => tos.push((to, true)),
        Some(true) => {}
    }
    Some(format(&links)).filter(|v| !v.is_empty())
}

fn letter(k: usize) -> String {
    char::from_u32('A' as u32 + k as u32 % 26).unwrap_or('?').to_string()
}

const LETTER_PT: f32 = 15.0;

fn draw_letter(p: &egui::Painter, ui: &egui::Ui, at: Rect, text: &str, on: bool) {
    let (fill, ink) = if on { (diagram::focus_on_dark(), Color32::BLACK) } else { (diagram::asphalt_edge(ui), Color32::WHITE) };
    p.rect_filled(at, 3.0, fill);
    p.text(at.center(), egui::Align2::CENTER_CENTER, text, egui::FontId::new(theme::size::SMALL, egui::FontFamily::Name(theme::SEMIBOLD.into())), ink);
}

fn letter_label(ui: &mut egui::Ui, text: &str, on: bool) -> egui::Response {
    let (at, r) = ui.allocate_exact_size(Vec2::splat(LETTER_PT), Sense::hover());
    draw_letter(ui.painter(), ui, at, text, on);
    r
}

fn full_name(a: &ConnArm) -> String {
    a.road_ref.as_ref().map_or_else(|| a.label.clone(), |r| format!("{r} · {}", a.label))
}

fn part(boxes: &mut [Rect], area: Rect) {
    const TRIES: usize = 100;
    let inside = |r: Rect| r.translate((area.min - r.min).max(Vec2::ZERO) + (area.max - r.max).min(Vec2::ZERO));
    for r in boxes.iter_mut() {
        *r = inside(*r);
    }
    let mut order: Vec<usize> = (0..boxes.len()).collect();
    order.sort_by(|&a, &b| boxes[a].center().x.total_cmp(&boxes[b].center().x));
    for k in 0..2 * TRIES {
        let mut moved = false;
        for (at, &i) in order.iter().enumerate() {
            for &j in &order[at + 1..] {
                let over = boxes[i].expand(2.0).intersect(boxes[j].expand(2.0));
                if !over.is_positive() {
                    continue;
                }
                moved = true;
                let push = if k < TRIES && over.height() > 8.0 {
                    Vec2::new((boxes[i].right() + 4.5 - boxes[j].left()) / 2.0, 0.0)
                } else {
                    Vec2::new(0.0, (over.height() / 2.0 + 0.25).copysign(boxes[j].center().y - boxes[i].center().y))
                };
                boxes[i] = inside(boxes[i].translate(-push));
                boxes[j] = inside(boxes[j].translate(push));
            }
        }
        if !moved {
            break;
        }
    }
}

pub fn show(ui: &mut egui::Ui, c: &ConnectivityPanel, cx: &mut PanelCx) {
    if c.through > 0 {
        ui.label(theme::hint(tr("A road goes through the junction. Split it here to connect its lanes.")));
        if ui.button(icons::with("scissors", tr("Split the roads here"))).clicked() {
            cx.out.push(ActionCall::new("tool.lanes_split_junction", json!({ "node": c.node })));
        }
    }
    let screen = |d: [f32; 2]| Vec2::new(d[0], -d[1]).normalized();
    let road = |a: &ConnArm| Road { dir: screen(a.dir), away: screen(a.away), width: a.width, lanes: a.x_in.iter().chain(&a.x_out).copied().chain(a.x_bw).collect() };
    let arms: Vec<ConnArm> = clockwise(&c.arms.iter().map(road).collect::<Vec<_>>()).into_iter().map(|i| c.arms[i].clone()).collect();
    let comes_in = |a: &ConnArm| a.lanes_in > 0;
    let said = |a: &ConnArm| comes_in(a) && c.links.iter().any(|(f, ..)| *f == a.way);
    let Some(first) = arms.iter().position(said).or_else(|| arms.iter().position(comes_in)) else {
        crate::ui::empty_state(ui, tr("No lanes come into this junction."));
        return;
    };
    let pick = picked(ui.ctx(), &c.node);
    let known = pick.as_ref().and_then(|p| arms.iter().position(|a| a.way == p.way && comes_in(a)));
    let from = known.unwrap_or(first);
    let lane = pick.filter(|_| known.is_some()).and_then(|p| p.lane);
    let mut next = Pick { way: arms[from].way.clone(), lane };
    ui.label(theme::hint(tr("Click the road you come in on, one of its lanes, then the lanes it goes on to.")));

    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, w.min(300.0)), Sense::click());
    let roads: Vec<Road> = arms.iter().map(road).collect();
    let l = lay_out(&roads, rect.size());
    let mid = rect.center();
    let buttons = buttons(&arms, from, |arm, x| mid + l.places[arm].at(button_out(l.lane), x * l.lane));
    let value_to = |to: usize| c.links.iter().find(|(f, t, _)| *f == arms[from].way && *t == arms[to].way).map(|x| x.2.as_str());
    let names = names(ui, &arms, &l, rect);
    let road_at = |p: Pos2| (0..arms.len()).find(|&i| names[i].0.contains(p) || l.places[i].holds(p - mid, arms[i].width * l.lane / 2.0));
    let pointed = |p: Pos2| button_at(&buttons, p, l.button + 3.0).map_or_else(|| (None, road_at(p)), |b| (Some(b), Some(b.arm)));
    let (on_button, mut on_road) = resp.hover_pos().map_or((None, None), pointed);
    if on_button.is_some() || on_road.is_some_and(|i| comes_in(&arms[i])) {
        ui.set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    let p = ui.painter_at(rect);
    draw_middle(&p, &l, mid, diagram::asphalt(ui));
    for (i, a) in arms.iter().enumerate() {
        let aside = i != from && a.lanes_out == 0 && a.x_bw.is_none();
        draw_road(&p, a, &l, i, mid, if aside { 0.45 } else { 1.0 }, diagram::asphalt(ui));
    }
    draw_connections(&p, &arms, &l, mid, from, lane, value_to);
    for (i, (at, galley)) in names.iter().enumerate() {
        p.rect_filled(at.expand(2.0), 3.0, ui.visuals().extreme_bg_color.gamma_multiply(0.85));
        draw_letter(&p, ui, Rect::from_min_size(at.min, Vec2::splat(LETTER_PT)), &letter(i), i == from);
        p.galley(at.min + Vec2::new(LETTER_PT + theme::space::XS, 0.0), galley.clone(), ui.visuals().text_color());
    }
    let is_picked = |b: &Button| b.does == Does::Pick && lane == Some(b.lane);
    for b in buttons.iter().filter(|b| !is_picked(b)).chain(buttons.iter().filter(|b| is_picked(b))) {
        let linked = b.does == Does::Connect && lane.is_some_and(|f| value_to(b.arm).and_then(|v| parse(v).ok()).is_some_and(|links| links.iter().any(|(x, tos)| *x == f && tos.iter().any(|(t, _)| *t == b.lane))));
        let hovered = on_button.is_some_and(|x| std::ptr::eq(x, b));
        draw_button(&p, b, l.button, is_picked(b), linked, hovered);
    }

    if let Some(at) = resp.clicked().then(|| resp.interact_pointer_pos()).flatten() {
        match pointed(at) {
            (Some(b), _) => match b.does {
                Does::Pick => next.lane = (lane != Some(b.lane)).then_some(b.lane),
                Does::ComeIn => next = Pick { way: arms[b.arm].way.clone(), lane: Some(b.lane) },
                Does::Connect => {
                    if let Some(f) = lane {
                        let value = click_connection(value_to(b.arm), f, b.lane);
                        cx.out.push(ActionCall::new(&c.action, json!({ "node": c.node, "from": arms[from].way, "to": arms[b.arm].way, "value": value })));
                    }
                }
            },
            (None, Some(i)) if i != from && comes_in(&arms[i]) => next = Pick { way: arms[i].way.clone(), lane: None },
            _ => {}
        }
    }

    ui.horizontal(|ui| {
        letter_label(ui, &letter(from), true);
        ui.add(egui::Label::new(RichText::new(trf("Coming in on {road}", &[("road", &full_name(&arms[from]))])).strong()).truncate());
    });
    match lane {
        Some(LaneId::N(k)) => ui.label(trf("Lane {n} picked. Click the lanes it goes on to.", &[("n", &k)])),
        Some(LaneId::Bw) => ui.label(tr("The center lane is picked. Click the lanes it goes on to.")),
        None => ui.label(theme::hint(tr("Click one of its lanes to connect it."))),
    };
    let mut any = false;
    for (i, b) in arms.iter().enumerate().filter(|(i, _)| *i != from) {
        let Some(v) = value_to(i) else { continue };
        any = true;
        let row = ui.allocate_ui_with_layout(Vec2::new(ui.available_width(), theme::ROW), egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if theme::icon_button(ui, "x").on_hover_text(tr("As usual (no relation)")).clicked() {
                cx.out.push(ActionCall::new(&c.action, json!({ "node": c.node, "from": arms[from].way, "to": b.way, "value": null })));
            }
            ui.label(RichText::new(v).monospace().weak());
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                letter_label(ui, &letter(i), false);
                ui.add(egui::Label::new(trf("To {road}", &[("road", &full_name(b))])).truncate());
            });
        });
        if ui.rect_contains_pointer(row.response.rect) {
            on_road = Some(i);
        }
    }
    if !any {
        ui.label(theme::hint(tr("Its lanes connect as usual.")));
    }
    if let Some(i) = on_road {
        *cx.hover = arms[i].prims.clone();
    }
    set_picked(ui.ctx(), &c.node, next);
}

fn names(ui: &egui::Ui, arms: &[ConnArm], l: &Layout, rect: Rect) -> Vec<(Rect, std::sync::Arc<egui::Galley>)> {
    let font = egui::FontId::proportional(theme::size::SMALL);
    let mut boxes = Vec::new();
    let mut galleys = Vec::new();
    for (a, place) in arms.iter().zip(&l.places) {
        let mut job = egui::text::LayoutJob::default();
        if let Some(r) = &a.road_ref {
            job.append(&format!("{r} "), 0.0, egui::TextFormat::simple(font.clone(), ui.visuals().weak_text_color()));
        }
        job.append(&a.label, 0.0, egui::TextFormat::simple(font.clone(), ui.visuals().text_color()));
        job.wrap = egui::text::TextWrapping { max_width: rect.width() / 3.0 - LETTER_PT - 3.0 * theme::space::XS, max_rows: 2, ..Default::default() };
        let galley = ui.painter().layout_job(job);
        let size = Vec2::new(LETTER_PT + theme::space::XS + galley.size().x, galley.size().y.max(LETTER_PT));
        let (d, end) = (place.end_dir(), rect.center() + place.line[place.line.len() - 1]);
        let middle = if d.x.abs() > 0.7 {
            let off = |side: f32| end - Vec2::new(d.x * size.x / 2.0, side * ((a.width * l.lane + size.y) / 2.0 + 4.0));
            let covers = |side: f32| {
                let at = Rect::from_center_size(off(side), size);
                let points = (0..=8).flat_map(|k| [at.top(), at.center().y, at.bottom()].map(|y| Pos2::new(egui::lerp(at.x_range(), k as f32 / 8.0), y)));
                points.filter(|&q| arms.iter().zip(&l.places).any(|(b, p)| p.holds(q - rect.center(), b.width * l.lane / 2.0 + l.button))).count()
            };
            off(if covers(-1.0) < covers(1.0) { -1.0 } else { 1.0 })
        } else {
            end + d * ((d.x * size.x / 2.0).abs() + (d.y * size.y / 2.0).abs() + 3.0)
        };
        boxes.push(Rect::from_center_size(middle, size));
        galleys.push(galley);
    }
    part(&mut boxes, rect.shrink(2.0));
    boxes.into_iter().zip(galleys).collect()
}

fn draw_middle(p: &egui::Painter, l: &Layout, mid: Pos2, asphalt: Color32) {
    match &l.middle {
        Middle::Round(r) => {
            p.circle_filled(mid, *r, asphalt);
        }
        Middle::Shape(points) => {
            p.add(Shape::convex_polygon(points.iter().map(|&q| mid + q).collect(), asphalt, Stroke::NONE));
        }
    }
}

fn draw_road(p: &egui::Painter, a: &ConnArm, l: &Layout, i: usize, mid: Pos2, strength: f32, asphalt: Color32) {
    let (place, lw) = (&l.places[i], l.lane);
    let line = |x: f32| place.beside(x * lw).into_iter().map(|q| mid + q).collect::<Vec<Pos2>>();
    let (white, yellow) = (diagram::marking_white().gamma_multiply(strength), diagram::marking_yellow().gamma_multiply(strength));
    let half = a.width / 2.0;
    let (left, right) = (line(-half), line(half));
    let surface = asphalt.gamma_multiply(if strength < 1.0 { 0.75 } else { 1.0 });
    let mut mesh = egui::Mesh::default();
    for (k, (&q, &r)) in left.iter().zip(&right).enumerate() {
        mesh.colored_vertex(q, surface);
        mesh.colored_vertex(r, surface);
        if k > 0 {
            let v = 2 * k as u32;
            mesh.add_triangle(v - 2, v - 1, v);
            mesh.add_triangle(v - 1, v, v + 1);
        }
    }
    if let (Middle::Round(_), Some(&q), Some(&r)) = (&l.middle, left.first(), right.first()) {
        let across = right_of(place.dir()) * half * lw;
        p.add(Shape::convex_polygon(vec![mid - across, q, r, mid + across], surface, Stroke::NONE));
    }
    p.add(mesh);
    for edge in [left, right] {
        p.line(edge, Stroke::new(1.0, white));
    }
    let mut lanes: Vec<(f32, bool)> = a.x_in.iter().map(|&x| (x, true)).chain(a.x_out.iter().map(|&x| (x, false))).collect();
    lanes.sort_by(|x, y| x.0.total_cmp(&y.0));
    for pair in lanes.windows(2) {
        let x = (pair[0].0 + pair[1].0) / 2.0;
        if pair[0].1 == pair[1].1 && (pair[1].0 - pair[0].0 - 1.0).abs() < 0.01 {
            p.extend(Shape::dashed_line(&line(x), Stroke::new(1.0, white), 5.0, 4.0));
        } else {
            p.line(line(x), Stroke::new(1.5, yellow));
        }
    }
    let d = place.dir();
    for (&x, turns) in a.x_in.iter().zip(&a.turns_in) {
        let at = mid + place.at(lw * 2.4, x * lw);
        let size = (lw * 0.9 / turns.len().max(1) as f32).max(7.0);
        for (j, turn) in turns.iter().enumerate() {
            let across = (j as f32 + 0.5 - turns.len() as f32 / 2.0) * size;
            p.add(turned(p, icons::icon(turn_icon(turn)), at - right_of(d) * across, -d, size, white.gamma_multiply(0.85)));
        }
    }
}

fn draw_connections<'a>(p: &egui::Painter, arms: &[ConnArm], l: &Layout, mid: Pos2, from: usize, lane: Option<LaneId>, value_to: impl Fn(usize) -> Option<&'a str>) {
    let blue = Color32::from_rgb(0x4a, 0x90, 0xd9);
    let x_of = |a: &ConnArm, xs: &[f32], id: LaneId| match id {
        LaneId::Bw => a.x_bw,
        LaneId::N(k) => xs.get(k as usize - 1).copied(),
    };
    let mouth = |arm: usize, x: f32| mid + l.places[arm].at(button_out(l.lane), x * l.lane);
    let (a, da) = (&arms[from], l.places[from].dir());
    for (i, b) in arms.iter().enumerate().filter(|(i, _)| *i != from) {
        let db = l.places[i].dir();
        for (f, tos) in value_to(i).and_then(|v| parse(v).ok()).unwrap_or_default() {
            let Some(xf) = x_of(a, &a.x_in, f) else { continue };
            for (t, optional) in tos {
                let Some(xt) = x_of(b, &b.x_out, t) else { continue };
                let pts = curve(mouth(from, xf), -da, mouth(i, xt), db);
                let on = lane.is_none() || lane == Some(f);
                let stroke = Stroke::new(if on { 2.5 } else { 1.5 }, blue.gamma_multiply(if on { 1.0 } else { 0.35 }));
                if optional {
                    p.extend(Shape::dashed_line(&pts, stroke, 5.0, 4.0));
                } else {
                    p.line(pts, stroke);
                }
            }
        }
    }
}

fn curve(a: Pos2, into: Vec2, b: Pos2, out: Vec2) -> Vec<Pos2> {
    let k = a.distance(b) * 0.45;
    let curve = egui::epaint::CubicBezierShape::from_points_stroke([a, a + into * k, b - out * k, b], false, Color32::TRANSPARENT, Stroke::NONE);
    (0..=24).map(|i| curve.sample(i as f32 / 24.0)).collect()
}

fn draw_button(p: &egui::Painter, b: &Button, radius: f32, picked: bool, linked: bool, hovered: bool) {
    let white = diagram::marking_white();
    let dark = Color32::from_gray(30);
    let text = match b.lane {
        LaneId::Bw => "↕".to_string(),
        LaneId::N(k) => k.to_string(),
    };
    let r = if picked { radius * 1.1 } else { radius };
    let (fill, ink, ring) = match b.does {
        Does::Pick if picked => (diagram::focus_on_dark(), Color32::BLACK, white),
        Does::Pick => (white, Color32::BLACK, dark),
        Does::Connect if linked => (Color32::from_rgb(0x4a, 0x90, 0xd9), Color32::WHITE, white),
        Does::Connect => (Color32::from_gray(40), white, white),
        Does::ComeIn => (Color32::from_gray(48), Color32::from_gray(150), Color32::from_gray(105)),
    };
    if picked {
        p.circle(b.at, r + 2.0, dark, Stroke::new(1.5, diagram::focus_on_dark()));
    }
    let ring = if hovered && !picked { diagram::focus_on_dark() } else { ring };
    p.circle(b.at, r, fill, Stroke::new(if hovered { 2.0 } else { 1.0 }, ring));
    p.text(b.at, egui::Align2::CENTER_CENTER, text, egui::FontId::proportional((r * 1.35).min(if picked { 17.0 } else { 13.0 })), ink);
}

const LINE_M: f64 = 9.0;
const EDGE_M: (f64, f64) = (5.0, 15.0);
const KERB_M: f64 = 3.0;

pub struct Line {
    pub from: WayIdx,
    pub lane: LaneId,
    pub optional: bool,
    pub into: Vec<[f64; 2]>,
    pub out: Vec<[f64; 2]>,
}

pub fn lines(ds: &DataSet, n: NodeIdx) -> Vec<Line> {
    let links = connectivity::at(ds, n);
    let flat = Flat::new(ds.coord(n));
    let roads: Vec<(WayIdx, junction::Arm)> = connectivity::arms(ds, n).0.into_iter().filter_map(|a| Some((a.way, junction_arm(ds, &flat, n, a.way)?))).collect();
    let cuts = junction::shape_with_radius(&roads.iter().map(|r| r.1.clone()).collect::<Vec<_>>(), KERB_M).cuts;
    let edge = |w: WayIdx| roads.iter().position(|r| r.0 == w).and_then(|i| cuts.get(i)).map_or(EDGE_M.0, |c| c.clamp(EDGE_M.0, EDGE_M.1));
    let mut out = Vec::new();
    for (from, to, value) in links {
        for (f, tos) in parse(&value).unwrap_or_default() {
            let Some(mut into) = lane_line(ds, &flat, n, from, f, true, edge(from)) else { continue };
            into.reverse();
            out.extend(tos.into_iter().filter_map(|(t, optional)| Some(Line { from, lane: f, optional, into: into.clone(), out: lane_line(ds, &flat, n, to, t, false, edge(to))? })));
        }
    }
    out
}

fn junction_arm(ds: &DataSet, flat: &Flat, n: NodeIdx, w: WayIdx) -> Option<junction::Arm> {
    let line = connectivity::out_of(ds, flat, w, n)?;
    let lanes = mapache_mod_lanes::tags::read(ds, w);
    let default_m = mapache_mod_lanes::lane_width_for(ds, w, &lanes);
    let (edges, shift) = (laid(&lanes, default_m).1, centre_shift(&lanes, default_m));
    let (left, right) = (f64::from(-edges.first()? - shift), f64::from(edges.last()? + shift));
    let (left, right) = if ds.way(w).nodes.last() == Some(&n) { (right, left) } else { (left, right) };
    Some(junction::Arm { line, left: left.max(0.1), right: right.max(0.1) })
}

fn lane_line(ds: &DataSet, flat: &Flat, n: NodeIdx, w: WayIdx, id: LaneId, toward: bool, edge: f64) -> Option<Vec<[f64; 2]>> {
    const STEP_M: f64 = 1.5;
    let line = connectivity::out_of(ds, flat, w, n)?;
    let ends_here = ds.way(w).nodes.last() == Some(&n);
    let lanes = mapache_mod_lanes::tags::read(ds, w);
    let default_m = mapache_mod_lanes::lane_width_for(ds, w, &lanes);
    let (strips, edges) = laid(&lanes, default_m);
    let strip = match id {
        LaneId::Bw => strips.iter().position(|s| matches!(s, Strip::Lane("both_ways", _))),
        LaneId::N(k) => {
            let dir = if ends_here == toward { "forward" } else { "backward" };
            strips.iter().position(|s| *s == Strip::Lane(dir, k as usize - 1))
        }
    }?;
    let x = f64::from((edges[strip] + edges[strip + 1]) / 2.0 + centre_shift(&lanes, default_m)) * if ends_here { -1.0 } else { 1.0 };
    let length = junction::length(&line);
    let start = edge.min(length / 2.0);
    let end = (start + LINE_M).min(length);
    let steps = ((end - start) / STEP_M).ceil().max(1.0) as usize;
    Some(
        (0..=steps)
            .map(|k| {
                let s = start + (end - start) * k as f64 / steps as f64;
                let (a, b) = (junction::along(&line, (s - STEP_M).max(0.0)).0, junction::along(&line, (s + STEP_M).min(length)).0);
                let (p, d) = (junction::along(&line, s).0, [b[0] - a[0], b[1] - a[1]]);
                let len = d[0].hypot(d[1]).max(1e-9);
                let (lat, lon) = flat.to_deg([p[0] + d[1] / len * x, p[1] - d[0] / len * x]);
                [lat, lon]
            })
            .collect(),
    )
}

pub fn map_shapes(ds: &DataSet, n: NodeIdx, pick: Option<&Pick>, at: impl Fn([f64; 2]) -> Pos2) -> Vec<Shape> {
    let shown = |l: &Line| pick.is_none_or(|p| p.way == ds.osm_id(mapache_core::Prim::Way(l.from)).to_string() && p.lane.is_none_or(|x| x == l.lane));
    let stroke = Stroke::new(if pick.is_some_and(|p| p.lane.is_some()) { 3.0 } else { 2.5 }, Color32::from_rgb(0x5a, 0xa8, 0xff));
    let mut shapes = Vec::new();
    for l in lines(ds, n).into_iter().filter(shown) {
        let into: Vec<Pos2> = l.into.iter().map(|&p| at(p)).collect();
        let out: Vec<Pos2> = l.out.iter().map(|&p| at(p)).collect();
        let (&[.., i0, i1], &[o0, o1, ..], &[.., e0, e1]) = (&into[..], &out[..], &out[..]) else { continue };
        let across = curve(i1, (i1 - i0).normalized(), o0, (o1 - o0).normalized());
        let line = [into, across, out].concat();
        if l.optional {
            shapes.extend(Shape::dashed_line(&line, stroke, 6.0, 5.0));
        } else {
            shapes.push(Shape::line(line, stroke));
        }
        let d = (e1 - e0).normalized();
        shapes.push(crate::map::chevron(e1 + d * 2.0, d, 7.0, 4.5, stroke));
    }
    shapes
}

#[cfg(test)]
mod tests {
    use super::*;
    use mapache_core::{Member, Meta, Prim};

    fn arm(way: &str, x_in: &[f32], x_out: &[f32]) -> ConnArm {
        let (lanes_in, lanes_out) = (x_in.len(), x_out.len());
        ConnArm {
            way: way.into(),
            label: way.into(),
            road_ref: None,
            prims: vec![],
            lanes_in,
            lanes_out,
            bw: false,
            turns_in: vec![vec![]; lanes_in],
            dir: [0.0, 1.0],
            away: [0.0, 1.0],
            width: (lanes_in + lanes_out) as f32,
            x_in: x_in.to_vec(),
            x_out: x_out.to_vec(),
            x_bw: None,
        }
    }

    #[test]
    fn a_click_reaches_the_lane_seen_there() {
        let screen = |b: f32| Vec2::angled((b - 90.0).to_radians());
        let arms = [arm("w1", &[1.5, 0.5, -0.5, -1.5], &[]), arm("w2", &[0.5, -0.5], &[]), arm("w3", &[1.0, 0.0, -1.0], &[]), arm("w4", &[], &[-1.0, 0.0, 1.0]), arm("w5", &[], &[-1.0, 0.0, 1.0])];
        let bearings = [2.0, 3.0, 6.0, 181.0, 185.0];
        let roads: Vec<Road> = arms.iter().zip(bearings).map(|(a, b)| Road { dir: screen(b), away: screen(b), width: a.width, lanes: [a.x_in.clone(), a.x_out.clone()].concat() }).collect();
        let l = lay_out(&roads, Vec2::new(350.0, 300.0));
        let all = buttons(&arms, 0, |arm, x| Pos2::ZERO + l.places[arm].at(button_out(l.lane), x * l.lane));
        assert_eq!(all.len(), 15);
        for b in &all {
            for off in [Vec2::ZERO, Vec2::new(5.0, 0.0), Vec2::new(0.0, -5.0)] {
                assert!(button_at(&all, b.at + off, l.button + 3.0).is_some_and(|x| std::ptr::eq(x, b)), "road {} lane {}", b.arm, b.lane);
            }
            assert!(b.does == [Does::Pick, Does::ComeIn, Does::ComeIn, Does::Connect, Does::Connect][b.arm]);
        }
        assert!(button_at(&all, Pos2::ZERO, l.button + 3.0).is_none());
    }

    fn use_panel(ctx: &egui::Context, c: &ConnectivityPanel, at: Pos2, click: bool) -> (Vec<ActionCall>, Vec<Prim>) {
        let (mut out, mut hover, mut preview) = (vec![], vec![], None);
        let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        let frames = if click { vec![vec![egui::Event::PointerMoved(at)], vec![button(true)], vec![button(false)]] } else { vec![vec![egui::Event::PointerMoved(at)], vec![]] };
        for events in frames {
            hover.clear();
            let input = egui::RawInput { events, screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(350.0, 900.0))), ..Default::default() };
            ctx.run_ui(input, |ui| {
                let scope = ui.scope_id();
                show(ui, c, &mut PanelCx { out: &mut out, hover: &mut hover, preview: &mut preview, scope, issues: &mut Default::default() });
            })
            .textures_delta
            .clear();
        }
        (out, hover)
    }

    #[test]
    fn a_road_and_lane_picked_then_connected_with_the_mouse() {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let south = |mut a: ConnArm, dir: [f32; 2], way: u32| {
            (a.dir, a.away, a.prims) = (dir, dir, vec![Prim::Way(WayIdx(way))]);
            a
        };
        let arms = vec![south(arm("w1", &[0.5, -0.5], &[]), [0.0, 1.0], 1), south(arm("w2", &[0.5, -0.5], &[]), [0.05, 1.0], 2), south(arm("w3", &[], &[-0.5, 0.5]), [0.0, -1.0], 3)];
        let c = ConnectivityPanel { node: "n1".into(), arms, through: 0, links: vec![("w2".into(), "w3".into(), "1:1".into())], action: "connect".into() };
        let all: Vec<(Pos2, Vec<Prim>)> = (0..60).flat_map(|y| (0..58).map(move |x| Pos2::new(x as f32 * 6.0, y as f32 * 6.0))).map(|p| (p, use_panel(&ctx, &c, p, false).1)).collect();
        let places = |way: u32| -> Vec<Pos2> { all.iter().filter(|x| x.1 == [Prim::Way(WayIdx(way))]).map(|x| x.0).collect() };
        let (first, second, exit) = (places(1), places(2), places(3));
        assert!([&first, &second, &exit].iter().all(|v| v.len() > 10), "{} {} {}", first.len(), second.len(), exit.len());
        for p in second.iter().step_by(7).chain(first.iter().step_by(7)).chain(second.iter().step_by(11)) {
            let (out, _) = use_panel(&ctx, &c, *p, true);
            let way = if first.contains(p) { "w1" } else { "w2" };
            assert!(out.is_empty() && picked(&ctx, "n1").is_some_and(|x| x.way == way), "{p:?}");
        }
        set_picked(&ctx, "n1", Pick { way: "w2".into(), lane: Some(LaneId::N(2)) });
        let calls: std::collections::BTreeSet<String> = exit.iter().flat_map(|&p| use_panel(&ctx, &c, p, true).0).map(|a| a.params.to_string()).collect();
        let call = |v: &str| json!({ "node": "n1", "from": "w2", "to": "w3", "value": v }).to_string();
        assert!(calls.contains(&call("1:1|2:1")) && calls.contains(&call("1:1|2:2")), "{calls:?}");
        assert!(calls.iter().all(|x| x.contains("\"from\":\"w2\"")), "{calls:?}");
    }

    #[test]
    fn clicks_connect_then_by_changing_lanes_then_not() {
        let (one, two) = (LaneId::N(1), LaneId::N(2));
        let click = |v: &Option<String>| click_connection(v.as_deref(), one, two);
        let connected = click(&Some("2:2".into()));
        assert_eq!(connected.as_deref(), Some("1:2|2:2"));
        let changing = click(&connected);
        assert_eq!(changing.as_deref(), Some("1:(2)|2:2"));
        assert_eq!(click(&changing).as_deref(), Some("2:2"));
        assert_eq!(click(&Some("1:(2)".into())), None);
    }

    #[test]
    fn names_part_inside_the_drawing() {
        let area = Rect::from_min_size(Pos2::ZERO, Vec2::new(350.0, 300.0));
        let mut boxes: Vec<Rect> = [150.0, 170.0, 200.0].map(|x| Rect::from_center_size(Pos2::new(x, 10.0), Vec2::new(105.0, 28.0))).to_vec();
        part(&mut boxes, area);
        for (i, a) in boxes.iter().enumerate() {
            assert!(area.contains_rect(*a));
            assert!(boxes[i + 1..].iter().all(|b| !a.intersect(*b).is_positive()), "{boxes:?}");
        }
        assert!(boxes[0].left() < boxes[1].left() && boxes[1].left() < boxes[2].left());
    }

    #[test]
    fn a_line_runs_along_its_lanes_as_drawn() {
        let mut ds = DataSet::new();
        let flat = Flat::at(0.0, 0.0);
        let mut node = |id: i64, x: f64, y: f64| {
            let (lat, lon) = flat.to_deg([x, y]);
            ds.load_node(Meta { id, version: 1, ..Default::default() }, Default::default(), mapache_core::LatLon::from_degrees(lat, lon))
        };
        let (a, b, n, c) = (node(1, -8.0, -60.0), node(2, -8.0, 0.0), node(3, 0.0, 0.0), node(4, 60.0, 0.0));
        let mut way = |id: i64, tags: &[(&str, &str)], nodes: Vec<NodeIdx>| {
            let t = ds.make_tags(tags.iter().copied());
            ds.load_way(Meta { id, version: 1, ..Default::default() }, t, nodes)
        };
        let from = way(10, &[("highway", "primary"), ("oneway", "yes"), ("lanes", "2")], vec![a, b, n]);
        let to = way(11, &[("highway", "primary"), ("oneway", "yes"), ("lanes", "2"), ("placement", "left_of:1")], vec![n, c]);
        let member = |ds: &mut DataSet, prim, role: &str| Member { prim, role: ds.intern(role) };
        let members = vec![member(&mut ds, Prim::Way(from), "from"), member(&mut ds, Prim::Node(n), "via"), member(&mut ds, Prim::Way(to), "to")];
        let t = ds.make_tags([("type", "connectivity"), ("connectivity", "1:1|2:(2)")]);
        ds.load_relation(Meta { id: 20, version: 1, ..Default::default() }, t, members);
        ds.finish_load();
        let found = lines(&ds, n);
        assert_eq!(found.iter().map(|l| (l.from, l.lane, l.optional)).collect::<Vec<_>>(), [(from, LaneId::N(1), false), (from, LaneId::N(2), true)]);
        let xy = |p: &[f64; 2]| flat.to_xy_deg((p[0], p[1]));
        let w = f64::from(mapache_mod_lanes::lane_width_for(&ds, from, &mapache_mod_lanes::tags::read(&ds, from)));
        let drawn = |way: &str, lane: Option<LaneId>| map_shapes(&ds, n, Some(&Pick { way: way.into(), lane }), |p| Pos2::new(xy(&p)[0] as f32 * 10.0, -xy(&p)[1] as f32 * 10.0)).len();
        assert_eq!((drawn("w11", None), drawn("w10", Some(LaneId::N(1)))), (0, 2), "a line and its arrowhead");
        assert_eq!(drawn("w10", None), 2 + drawn("w10", Some(LaneId::N(2))));
        let [x, y] = xy(&found[0].into[0]);
        assert!((x - (-8.0 - w / 2.0)).abs() < 0.1 && y < -3.0, "{x} {y}");
        for (l, lane) in found.iter().zip([0.5, 1.5]) {
            assert!(l.out.iter().all(|p| (xy(p)[1] + lane * w).abs() < 0.05), "{:?}", l.out);
        }
    }
}
