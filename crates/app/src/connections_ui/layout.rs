use eframe::egui::Vec2;

const GAP: f32 = 10.0;
const LANE_MOST: f32 = 18.0;
const LANE_LEAST: f32 = 6.0;
const NEAREST: f32 = 40.0;
const FARTHEST: f32 = 130.0;
const MARGIN: Vec2 = Vec2::new(8.0, 34.0);
const BEND: f32 = 35.0 * std::f32::consts::PI / 180.0;

#[derive(Clone, Debug)]
pub struct Road {
    pub dir: Vec2,
    pub away: Vec2,
    pub width: f32,
    pub lanes: Vec<f32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub line: Vec<Vec2>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Middle {
    Round(f32),
    Shape(Vec<Vec2>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    pub lane: f32,
    pub button: f32,
    pub middle: Middle,
    pub places: Vec<Place>,
}

impl Place {
    pub fn dir(&self) -> Vec2 {
        (self.line[1] - self.line[0]).normalized()
    }

    pub fn end_dir(&self) -> Vec2 {
        (self.line[self.line.len() - 1] - self.line[self.line.len() - 2]).normalized()
    }

    pub fn at(&self, out: f32, x: f32) -> Vec2 {
        self.line[0] + self.dir() * out + right_of(self.dir()) * x
    }

    pub fn beside(&self, x: f32) -> Vec<Vec2> {
        let n = self.line.len();
        (0..n)
            .map(|i| {
                let d = (self.line[(i + 1).min(n - 1)] - self.line[i.saturating_sub(1)]).normalized();
                self.line[i] + right_of(d) * x
            })
            .collect()
    }

    pub fn holds(&self, p: Vec2, half: f32) -> bool {
        self.line.windows(2).any(|s| {
            let d = (s[1] - s[0]).normalized();
            let (along, across) = ((p - s[0]).dot(d), (p - s[0]).dot(right_of(d)));
            along >= 0.0 && along <= (s[1] - s[0]).length() && across.abs() <= half
        })
    }
}

pub fn button_out(lane: f32) -> f32 {
    lane * 0.7
}

pub fn right_of(d: Vec2) -> Vec2 {
    Vec2::new(-d.y, d.x)
}

fn turn_from_west(d: Vec2) -> f32 {
    (d.x.atan2(-d.y).to_degrees() + 90.0).rem_euclid(360.0)
}

pub fn clockwise(roads: &[Road]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..roads.len()).collect();
    order.sort_by(|&a, &b| {
        let key = |r: &Road| turn_from_west(r.dir + r.away * 0.25);
        key(&roads[a]).total_cmp(&key(&roads[b]))
    });
    order
}

pub fn lay_out(roads: &[Road], size: Vec2) -> Layout {
    let widest = roads.iter().map(|r| r.width).fold(1.0, f32::max);
    let out = (size.x.min(size.y) / 2.0 - 20.0).max(60.0);
    let lane = (out / (widest + 4.0)).clamp(9.0, 16.0);
    let most = out * 0.6;
    let radius = (widest * lane / 2.0 + 6.0).min(most);
    let mut r = radius;
    while r <= most {
        if touching(roads, r, lane).is_empty() {
            return Layout { lane, button: (lane * 0.45).max(6.0), middle: Middle::Round(r), places: roads.iter().map(|x| Place { line: vec![x.dir * r, x.dir * out] }).collect() };
        }
        r += 2.0;
    }
    side_by_side(roads, &groups(roads, &touching(roads, most, lane)), size)
}

fn touching(roads: &[Road], r: f32, lane: f32) -> Vec<(usize, usize)> {
    let button = |a: &Road, x: f32| a.dir * (r + button_out(lane)) + right_of(a.dir) * x * lane;
    let mut out = Vec::new();
    for (i, a) in roads.iter().enumerate() {
        for (j, b) in roads.iter().enumerate().skip(i + 1) {
            if a.lanes.iter().any(|&x| b.lanes.iter().any(|&y| (button(a, x) - button(b, y)).length() < lane)) {
                out.push((i, j));
            }
        }
    }
    out
}

fn groups(roads: &[Road], touching: &[(usize, usize)]) -> Vec<Vec<usize>> {
    let order = clockwise(roads);
    let n = order.len();
    let place = |i: usize| order.iter().position(|&k| k == i).unwrap_or(0);
    let angle = |k: usize| turn_from_west(roads[order[k % n]].dir);
    let mut joined = vec![false; n];
    for &(i, j) in touching {
        let (a, b) = (place(i), place(j));
        let (from, to) = if (angle(b) - angle(a)).rem_euclid(360.0) <= 180.0 { (a, b) } else { (b, a) };
        let mut k = from;
        while k != to {
            joined[k] = true;
            k = (k + 1) % n;
        }
    }
    if joined.iter().all(|&j| j) {
        let gap = |k: usize| (angle(k + 1) - angle(k)).rem_euclid(360.0);
        if let Some(widest) = (0..n).max_by(|&a, &b| gap(a).total_cmp(&gap(b))) {
            joined[widest] = false;
        }
    }
    let first = (0..n).find(|&k| !joined[(k + n - 1) % n]).unwrap_or(0);
    let mut out: Vec<Vec<usize>> = Vec::new();
    for k in (0..n).map(|k| (first + k) % n) {
        match out.last_mut() {
            Some(g) if joined[(k + n - 1) % n] => g.push(order[k]),
            _ => out.push(vec![order[k]]),
        }
    }
    out
}

struct Group {
    roads: Vec<usize>,
    dir: Vec2,
    half: f32,
    from: f32,
    to: f32,
}

impl Group {
    fn new(roads: &[Road], of: &[usize], lane: f32, size: Vec2) -> Group {
        let sum = of.iter().fold(Vec2::ZERO, |s, &i| s + roads[i].dir);
        let dir = if sum.length() > 0.1 { sum.normalized() } else { roads[of[0]].dir };
        let half = (of.iter().map(|&i| roads[i].width * lane).sum::<f32>() + GAP * (of.len() - 1) as f32) / 2.0;
        let room = size / 2.0 - MARGIN;
        let reach = |along: f32, room: f32| (room - along.mul_add(-along, 1.0).max(0.0).sqrt() * half) / along.abs().max(1e-3);
        Group { roads: of.to_vec(), dir, half, from: NEAREST, to: reach(dir.x, room.x).min(reach(dir.y, room.y)).min(FARTHEST) }
    }

    fn corners(&self) -> [Vec2; 4] {
        let (out, across) = (self.dir, right_of(self.dir) * self.half);
        [out * self.from - across, out * self.from + across, out * self.to + across, out * self.to - across]
    }

    fn meets(&self, other: &Group) -> bool {
        let (a, b) = (self.corners(), other.corners());
        let range = |c: &[Vec2; 4], axis: Vec2| c.iter().map(|p| p.dot(axis)).fold((f32::MAX, f32::MIN), |(lo, hi), x| (lo.min(x), hi.max(x)));
        [self.dir, right_of(self.dir), other.dir, right_of(other.dir)].into_iter().all(|axis| {
            let ((a0, a1), (b0, b1)) = (range(&a, axis), range(&b, axis));
            a0 < b1 + GAP / 2.0 && b0 < a1 + GAP / 2.0
        })
    }
}

fn side_by_side(roads: &[Road], groups: &[Vec<usize>], size: Vec2) -> Layout {
    let mut lane = LANE_MOST;
    let placed = loop {
        let (placed, fits) = spread(roads, groups, lane, size);
        if fits || lane <= LANE_LEAST {
            break placed;
        }
        lane -= 1.0;
    };
    let mut places = vec![Place { line: vec![] }; roads.len()];
    for g in &placed {
        let mut x = -g.half;
        let bends = bends(roads, g, lane);
        for (&i, bend) in g.roads.iter().zip(bends) {
            let half = roads[i].width * lane / 2.0;
            places[i] = Place { line: bent(g.dir * g.from + right_of(g.dir) * (x + half), g.dir, straight(lane), g.to - g.from, bend) };
            x += 2.0 * half + GAP;
        }
    }
    let ends: Vec<Vec2> = placed.iter().flat_map(|g| g.corners().into_iter().take(2)).chain((0..8).map(|k| Vec2::angled(k as f32 * std::f32::consts::FRAC_PI_4) * NEAREST / 2.0)).collect();
    Layout { lane, button: lane * 0.42, middle: Middle::Shape(hull(ends)), places }
}

fn straight(lane: f32) -> f32 {
    lane * 3.0
}

fn spread(roads: &[Road], groups: &[Vec<usize>], lane: f32, size: Vec2) -> (Vec<Group>, bool) {
    let mut placed: Vec<Group> = groups.iter().map(|g| Group::new(roads, g, lane, size)).collect();
    let room = |g: &Group| g.to - g.from >= straight(lane) + 2.0;
    while placed.iter().all(room) {
        let met = (0..placed.len()).flat_map(|i| (i + 1..placed.len()).map(move |j| (i, j))).find(|&(i, j)| placed[i].meets(&placed[j]));
        let Some((i, j)) = met else { return (placed, true) };
        let (narrow, wide) = if placed[i].half <= placed[j].half { (i, j) } else { (j, i) };
        let k = if placed[narrow].to - placed[narrow].from > straight(lane) + 4.0 { narrow } else { wide };
        placed[k].from += 2.0;
    }
    (placed, false)
}

fn bends(roads: &[Road], g: &Group, lane: f32) -> Vec<f32> {
    if g.roads.len() < 2 {
        return vec![0.0; g.roads.len()];
    }
    let toward = |i: usize| {
        let away = roads[i].away;
        g.dir.x.mul_add(away.y, -(g.dir.y * away.x)).atan2(g.dir.dot(away))
    };
    let rest = g.to - g.from - straight(lane);
    let most = g.roads.iter().map(|&i| rest / (roads[i].width * lane * 0.6)).fold(BEND, f32::min);
    let wanted: Vec<f32> = g.roads.iter().map(|&i| toward(i).clamp(-most, most)).collect();
    (0..wanted.len())
        .map(|k| {
            let before = wanted[..=k].iter().copied().fold(f32::MIN, f32::max);
            let after = wanted[k..].iter().copied().fold(f32::MAX, f32::min);
            (before + after) / 2.0
        })
        .collect()
}

fn bent(at: Vec2, dir: Vec2, straight: f32, length: f32, bend: f32) -> Vec<Vec2> {
    const STEPS: usize = 8;
    let mut line = vec![at, at + dir * straight.min(length)];
    let step = ((length - straight) / STEPS as f32).max(0.0);
    if step > 0.0 {
        for k in 0..STEPS {
            let turned = eframe::egui::emath::Rot2::from_angle(bend * (k as f32 + 0.5) / STEPS as f32) * dir;
            line.push(line[line.len() - 1] + turned * step);
        }
    }
    line
}

fn hull(mut points: Vec<Vec2>) -> Vec<Vec2> {
    points.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    let half = |points: &mut dyn Iterator<Item = Vec2>| {
        let mut out: Vec<Vec2> = Vec::new();
        for p in points {
            while let [.., a, b] = out[..]
                && (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x) <= 0.0
            {
                out.pop();
            }
            out.push(p);
        }
        out.pop();
        out
    };
    let mut out = half(&mut points.iter().copied());
    out.extend(half(&mut points.iter().rev().copied()));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: Vec2 = Vec2::new(350.0, 300.0);

    fn toward(bearing: f32) -> Vec2 {
        let b = bearing.to_radians();
        Vec2::new(b.sin(), -b.cos())
    }

    fn road(bearing: f32, away: f32, n: usize) -> Road {
        Road { dir: toward(bearing), away: toward(away), width: n as f32, lanes: (0..n).map(|i| i as f32 + 0.5 - n as f32 / 2.0).collect() }
    }

    fn bratianu() -> Vec<Road> {
        vec![road(2.0, 348.0, 4), road(181.0, 150.0, 3), road(3.0, 3.0, 2), road(185.0, 185.0, 3), road(6.0, 37.0, 3)]
    }

    fn buttons(roads: &[Road], l: &Layout) -> Vec<(usize, Vec2)> {
        roads.iter().zip(&l.places).enumerate().flat_map(|(i, (r, p))| r.lanes.iter().map(move |&x| (i, p.at(button_out(l.lane), x * l.lane)))).collect()
    }

    fn check(roads: &[Road], size: Vec2) -> Layout {
        let l = lay_out(roads, size);
        let all = buttons(roads, &l);
        for (k, (i, p)) in all.iter().enumerate() {
            assert!(p.x.abs() <= size.x / 2.0 - l.button && p.y.abs() <= size.y / 2.0 - l.button, "road {i} at {p:?} of {size:?}");
            for (j, q) in &all[k + 1..] {
                assert!(i == j || (*p - *q).length() >= l.lane - 0.01, "roads {i} and {j}, {} apart, lanes {}", (*p - *q).length(), l.lane);
            }
        }
        l
    }

    #[test]
    fn roads_leaving_together_start_side_by_side_in_their_order() {
        let roads = bratianu();
        let l = check(&roads, SIZE);
        assert!(l.lane >= 16.0 && matches!(l.middle, Middle::Shape(_)), "{l:?}");
        let x = |i: usize| l.places[i].line[0].x;
        assert!(x(0) < x(2) && x(2) < x(4) && x(3) < x(1), "{l:?}");
        let end = |i: usize| l.places[i].end_dir();
        assert!(end(0).x < -0.1 && end(4).x > 0.4 && end(1).x > 0.4 && end(3).x.abs() < 0.15, "{l:?}");
        assert_eq!(clockwise(&roads), [0, 2, 4, 1, 3]);
    }

    #[test]
    fn roads_with_room_leave_as_they_really_do() {
        for roads in [
            vec![road(0.0, 0.0, 2), road(90.0, 90.0, 2), road(180.0, 180.0, 2), road(270.0, 270.0, 2)],
            vec![road(10.0, 60.0, 4), road(100.0, 100.0, 1), road(190.0, 190.0, 5)],
        ] {
            let l = check(&roads, SIZE);
            let widest = roads.iter().map(|r| r.width).fold(1.0, f32::max);
            assert_eq!(l.middle, Middle::Round((widest * l.lane / 2.0 + 6.0).min(78.0)));
            for (r, p) in roads.iter().zip(&l.places) {
                assert!((p.dir() - r.dir).length() < 1e-4 && p.line.len() == 2);
            }
        }
        let fork = [road(0.0, 0.0, 1), road(25.0, 25.0, 1), road(180.0, 180.0, 2)];
        let l = check(&fork, SIZE);
        assert!(matches!(l.middle, Middle::Round(r) if r > 22.0) && (l.places[1].dir() - fork[1].dir).length() < 1e-4, "{l:?}");
    }

    #[test]
    fn a_crowded_side_leaves_the_other_roads_as_they_are() {
        let roads = [road(358.0, 340.0, 3), road(4.0, 30.0, 3), road(90.0, 90.0, 2), road(180.0, 180.0, 4), road(270.0, 270.0, 2)];
        let l = check(&roads, SIZE);
        for i in [2, 3, 4] {
            assert!((l.places[i].dir() - roads[i].dir).length() < 1e-4, "road {i}: {l:?}");
        }
    }

    #[test]
    fn lanes_never_overlap_however_the_roads_leave() {
        for apart in (0..=90).step_by(3) {
            for (a, b) in [(1, 1), (2, 2), (4, 3), (6, 6), (8, 2)] {
                let (x, y) = (apart as f32, apart as f32 / 2.0);
                for turn in [0.0, 40.0, 90.0, 215.0] {
                    let pair = [road(turn, turn, a), road(turn + x, turn + x + y, b)];
                    for size in [SIZE, Vec2::new(280.0, 280.0), Vec2::new(520.0, 300.0)] {
                        check(&pair, size);
                        check(&[pair.to_vec(), vec![road(turn + 180.0, turn + 180.0, 4)]].concat(), size);
                        check(&[pair.to_vec(), vec![road(turn + 178.0, turn, 3), road(turn + 183.0, turn, 3), road(turn + 270.0, turn, 2)]].concat(), size);
                    }
                }
            }
        }
        check(&(0..8).map(|k| road(k as f32 * 45.0, 0.0, 3)).collect::<Vec<_>>(), SIZE);
        check(&(0..5).map(|k| road(k as f32 * 4.0, 0.0, 5)).chain([road(180.0, 180.0, 12)]).collect::<Vec<_>>(), SIZE);
    }
}
