use std::sync::Arc;

use eframe::egui;
use egui::{Pos2, Rect, Shape, Stroke, Vec2};
use mapache_core::LatLon;
use mapache_validator::Severity;
use rustc_hash::FxHashMap;

use crate::icons;

pub type RowId = (usize, usize);

pub struct Mark {
    pub row: RowId,
    pub at: LatLon,
    pub severity: Severity,
    pub title: Arc<str>,
}

const HEAD: f32 = 18.0;
const LIFT: f32 = 18.0;

const NEAR: f32 = HEAD;

pub struct Spot {
    pub at: Pos2,
    pub marks: Vec<usize>,
}

impl Spot {
    pub fn is_on(&self, p: Pos2) -> bool {
        self.head(1.0).contains(p)
    }

    fn head(&self, grown: f32) -> Rect {
        let wide = if self.marks.len() > 99 { 1.5 } else { 1.0 };
        Rect::from_center_size(self.at - Vec2::new(0.0, LIFT * grown), Vec2::new(HEAD * wide, HEAD) * grown)
    }

    pub fn next(&self, is_current: impl Fn(usize) -> bool) -> Option<usize> {
        let after = self.marks.iter().position(|&i| is_current(i)).map_or(0, |k| k + 1);
        self.marks.get(after).or(self.marks.first()).copied()
    }
}

pub fn spots(places: impl Iterator<Item = Pos2>) -> Vec<Spot> {
    let mut out: Vec<Spot> = Vec::new();
    let mut cells: FxHashMap<(i32, i32), Vec<usize>> = FxHashMap::default();
    for (i, at) in places.enumerate() {
        let (x, y) = ((at.x / NEAR).floor() as i32, (at.y / NEAR).floor() as i32);
        let around = (-1..=1).flat_map(|dx| (-1..=1).map(move |dy| (x.saturating_add(dx), y.saturating_add(dy))));
        let near = around.filter_map(|c| cells.get(&c)).flatten().copied().filter(|&s| out[s].at.distance(at) < NEAR).min();
        match near {
            Some(s) => out[s].marks.push(i),
            None => {
                cells.entry((x, y)).or_default().push(out.len());
                out.push(Spot { at, marks: vec![i] });
            }
        }
    }
    out
}

pub fn worst(marks: &[&Mark]) -> Option<Severity> {
    marks.iter().map(|m| m.severity).min()
}

pub fn draw(ui: &egui::Ui, painter: &egui::Painter, spot: &Spot, severity: Severity, lit: bool) {
    let grown = if lit { 1.25 } else { 1.0 };
    let head = spot.head(grown);
    let (icon, color) = crate::theme::severity(ui, severity);
    let foot = head.center_bottom();
    let edge = if lit { Stroke::new(crate::theme::stroke::STRONG, crate::theme::color::accent_indicator(ui)) } else { Stroke::new(crate::theme::stroke::EMPHASIS, color) };
    painter.add(Shape::convex_polygon(vec![spot.at, foot - Vec2::new(4.0, 0.0), foot + Vec2::new(4.0, 0.0)], edge.color, Stroke::NONE));
    painter.rect(head, crate::theme::radius::M, crate::theme::color::surface_panel(ui), edge, egui::StrokeKind::Inside);
    let what = match spot.marks.len() {
        1 => icons::icon(icon).to_string(),
        n @ 2..=99 => n.to_string(),
        _ => "99+".to_string(),
    };
    painter.text(head.center(), egui::Align2::CENTER_CENTER, what, egui::FontId::proportional(crate::theme::size::SMALL * grown), color);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn those_near_each_other_are_one_mark_gone_through_by_clicks() {
        let at = |x: f32, y: f32| Pos2::new(x, y);
        let of = |places: &[Pos2]| spots(places.iter().copied()).into_iter().map(|s| s.marks).collect::<Vec<_>>();
        assert_eq!(of(&[at(17.0, 0.0), at(19.0, 0.0), at(36.0, 0.0), at(17.0, 0.0), at(-1.0, -1.0)]), [vec![0, 1, 3], vec![2], vec![4]]);
        let one = &spots([at(0.0, 0.0); 3].into_iter())[0];
        assert_eq!([None, Some(0), Some(1), Some(2)].map(|now| one.next(|i| Some(i) == now)), [Some(0), Some(1), Some(2), Some(0)]);
        assert!(one.is_on(at(0.0, -LIFT)) && !one.is_on(at(0.0, 0.0)));
    }

    #[test]
    fn one_mark_for_several_has_the_worst_of_their_severities() {
        use Severity::{Info, Warning};
        let mark = |severity| Mark { row: (0, 0), at: LatLon::from_degrees(0.0, 0.0), severity, title: "x".into() };
        let marks = [Info, Warning, Info].map(mark);
        assert_eq!(worst(&marks.iter().collect::<Vec<_>>()), Some(Warning));
        assert_eq!(worst(&[]), None);
    }
}
