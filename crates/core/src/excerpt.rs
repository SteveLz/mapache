use rustc_hash::{FxHashMap, FxHashSet};

use crate::{BBox, DataSet, LatLon, Member, NodeIdx, Prim, RelIdx, WayIdx};

pub type Keep<'a> = &'a dyn Fn(&DataSet, Prim) -> bool;

pub fn copy_with_surroundings(ds: &DataSet, objects: &[Prim], places: &[LatLon], around: Option<(f64, Keep)>) -> DataSet {
    let mut wanted = with_members(ds, objects);
    if let Some((metres, keep)) = around {
        let mut asked: FxHashMap<Prim, bool> = FxHashMap::default();
        let mut keeps = |p: Prim| *asked.entry(p).or_insert_with(|| ds.is_live(p) && !ds.meta(p).is_incomplete() && keep(ds, p));
        let mut found: FxHashSet<Prim> = FxHashSet::default();
        for b in squares_around(ds, &wanted, places, metres) {
            for n in ds.points_in(&b) {
                if keeps(Prim::Node(n)) {
                    found.insert(Prim::Node(n));
                }
            }
            for w in ds.ways_in(&b) {
                let way = Prim::Way(w);
                let mut take = keeps(way);
                for &r in ds.relations_of(way) {
                    if keeps(Prim::Relation(r)) {
                        found.insert(Prim::Relation(r));
                        take = true;
                    }
                }
                if take {
                    found.insert(way);
                }
            }
        }
        wanted.extend(found);
    }
    copy(ds, wanted)
}

fn with_members(ds: &DataSet, objects: &[Prim]) -> FxHashSet<Prim> {
    let mut all: FxHashSet<Prim> = FxHashSet::default();
    let mut left: Vec<Prim> = objects.iter().copied().filter(|&p| ds.is_live(p)).collect();
    while let Some(p) = left.pop() {
        if all.insert(p)
            && let Prim::Relation(r) = p
        {
            left.extend(ds.relation(r).members.iter().map(|m| m.prim).filter(|&m| ds.is_live(m) && !ds.meta(m).is_incomplete()));
        }
    }
    all
}

fn squares_around(ds: &DataSet, objects: &FxHashSet<Prim>, places: &[LatLon], metres: f64) -> Vec<BBox> {
    const DEGREE: f64 = 110_000.0;
    let tall = metres / DEGREE;
    let wide = |row: i64| {
        let edge = ((row as f64).abs() + 2.0) * tall;
        tall / edge.min(89.0).to_radians().cos()
    };
    let mut seen: FxHashSet<(i64, i64)> = FxHashSet::default();
    let mut out = Vec::new();
    let mut add = |at: LatLon| {
        let row = (at.lat() / tall).floor() as i64;
        let column = (at.lon() / wide(row)).floor() as i64;
        if seen.insert((row, column)) {
            let (south, west) = (row as f64 * tall, column as f64 * wide(row));
            out.push(BBox::from_degrees(south - tall, west - wide(row), south + 2.0 * tall, west + 2.0 * wide(row)));
        }
    };
    places.iter().copied().for_each(&mut add);
    let known = |n: &NodeIdx| (!ds.meta(Prim::Node(*n)).is_incomplete()).then(|| ds.coord(*n));
    for &p in objects {
        match p {
            Prim::Node(n) => known(&n).into_iter().for_each(&mut add),
            Prim::Way(w) => ds.way(w).nodes.iter().filter_map(known).for_each(&mut add),
            Prim::Relation(_) => {}
        }
    }
    out
}

fn copy(ds: &DataSet, wanted: FxHashSet<Prim>) -> DataSet {
    let mut all: Vec<Prim> = wanted.into_iter().collect();
    let nodes: Vec<Prim> = all.iter().filter_map(|p| p.way()).flat_map(|w| ds.way(w).nodes.iter().map(|&n| Prim::Node(n))).collect();
    all.extend(nodes);
    all.sort_unstable();
    all.dedup();
    let mut sub = DataSet::new();
    let mut nodes: FxHashMap<NodeIdx, NodeIdx> = FxHashMap::default();
    for p in all {
        let (meta, tags) = (ds.meta(p), sub.make_tags(ds.tag_pairs(p)));
        match p {
            Prim::Node(n) => {
                nodes.insert(n, sub.load_node(meta, tags, ds.coord(n)));
            }
            Prim::Way(w) => {
                sub.load_way(meta, tags, ds.way(w).nodes.iter().map(|n| nodes[n]).collect());
            }
            Prim::Relation(r) => {
                let members = ds.relation(r).members.iter().map(|m| {
                    let id = ds.meta(m.prim).id;
                    let prim = match m.prim {
                        Prim::Node(_) => Prim::Node(sub.load_node_ref(id)),
                        Prim::Way(_) => Prim::Way(sub.load_way_ref(id)),
                        Prim::Relation(_) => Prim::Relation(sub.load_relation_ref(id)),
                    };
                    Member { prim, role: sub.intern(ds.str(m.role)) }
                });
                let members = members.collect();
                sub.load_relation(meta, tags, members);
            }
        }
    }
    sub.finish_load();
    sub.bounds = ds.bounds.clone();
    sub
}

pub struct Excerpt {
    pub ds: DataSet,
    back: FxHashMap<Prim, Prim>,
}

impl Excerpt {
    pub fn new(ds: &DataSet, bb: &BBox, keep: impl Fn(&DataSet, Prim) -> bool) -> Excerpt {
        let mut ways: Vec<WayIdx> = Vec::new();
        let mut rels: Vec<RelIdx> = Vec::new();
        let mut seen: rustc_hash::FxHashSet<RelIdx> = Default::default();
        let wanted_rel = |r: RelIdx| ds.is_live(Prim::Relation(r)) && keep(ds, Prim::Relation(r));
        for w in ds.ways_in(bb) {
            let p = Prim::Way(w);
            if !ds.is_live(p) {
                continue;
            }
            if keep(ds, p) {
                ways.push(w);
            }
            for &r in ds.relations_of(p) {
                if !seen.contains(&r) && wanted_rel(r) {
                    seen.insert(r);
                    rels.push(r);
                }
            }
        }
        for r in ds.relations_around(bb) {
            if !seen.contains(&r) && wanted_rel(r) {
                seen.insert(r);
                rels.push(r);
            }
        }
        let ends: Vec<WayIdx> = ways
            .iter()
            .flat_map(|&w| [ds.way(w).nodes.first().copied(), ds.way(w).nodes.last().copied()])
            .flatten()
            .flat_map(|n| ds.ways_of(n).collect::<Vec<_>>())
            .filter(|&o| ds.is_live(Prim::Way(o)) && keep(ds, Prim::Way(o)))
            .collect();
        ways.extend(ends);
        let mut i = 0;
        while i < rels.len() {
            for m in &ds.relation(rels[i]).members {
                match m.prim {
                    Prim::Way(w) if ds.is_live(m.prim) => ways.push(w),
                    Prim::Relation(r) if !seen.contains(&r) && wanted_rel(r) => {
                        seen.insert(r);
                        rels.push(r);
                    }
                    _ => {}
                }
            }
            i += 1;
        }
        ways.sort();
        ways.dedup();
        let mut nodes: Vec<_> = ways.iter().flat_map(|&w| ds.way(w).nodes.iter().copied()).collect();
        nodes.extend(ds.nodes_in(bb).into_iter().filter(|&n| ds.is_live(Prim::Node(n)) && keep(ds, Prim::Node(n))));
        nodes.sort();
        nodes.dedup();
        let mut sub = DataSet::new();
        let mut back = FxHashMap::default();
        let mut node_map = FxHashMap::default();
        for n in nodes {
            let tags = sub.make_tags(ds.tag_pairs(Prim::Node(n)));
            let nn = sub.load_node(ds.meta(Prim::Node(n)), tags, ds.coord(n));
            node_map.insert(n, nn);
            back.insert(Prim::Node(nn), Prim::Node(n));
        }
        let mut way_map = FxHashMap::default();
        for w in ways {
            let tags = sub.make_tags(ds.tag_pairs(Prim::Way(w)));
            let nw = sub.load_way(ds.meta(Prim::Way(w)), tags, ds.way(w).nodes.iter().map(|n| node_map[n]).collect());
            way_map.insert(w, nw);
            back.insert(Prim::Way(nw), Prim::Way(w));
        }
        rels.sort_by_key(|&r| ds.relation(r).members.iter().any(|m| matches!(m.prim, Prim::Relation(_))));
        let mut rel_map = FxHashMap::default();
        for r in rels {
            let members: Vec<(Prim, String)> = ds
                .relation(r)
                .members
                .iter()
                .filter_map(|m| {
                    let prim = match m.prim {
                        Prim::Way(w) => Prim::Way(*way_map.get(&w)?),
                        Prim::Relation(x) => Prim::Relation(*rel_map.get(&x)?),
                        Prim::Node(_) => return None,
                    };
                    Some((prim, ds.str(m.role).to_string()))
                })
                .collect();
            let members = members.into_iter().map(|(prim, role)| Member { prim, role: sub.intern(&role) }).collect();
            let tags = sub.make_tags(ds.tag_pairs(Prim::Relation(r)));
            let nr = sub.load_relation(ds.meta(Prim::Relation(r)), tags, members);
            rel_map.insert(r, nr);
            back.insert(Prim::Relation(nr), Prim::Relation(r));
        }
        sub.finish_load();
        Excerpt { ds: sub, back }
    }

    pub fn original(&self, p: Prim) -> Prim {
        self.back.get(&p).copied().unwrap_or(p)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{LatLon, Meta};

    #[test]
    fn a_big_area_around_the_box_and_the_next_stretch_of_a_way() {
        let mut ds = DataSet::new();
        let node = |ds: &mut DataSet, id: i64, lat: f64, lon: f64| ds.load_node(Meta { id, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(lat, lon));
        let c = [(1, -0.01, -0.01), (2, -0.01, 0.01), (3, 0.01, 0.01), (4, 0.01, -0.01)].map(|(id, a, b)| node(&mut ds, id, a, b));
        let role = ds.intern("outer");
        let sides: Vec<Member> = (0..4)
            .map(|k| {
                let t = crate::Tags::default();
                let w = ds.load_way(Meta { id: 100 + k as i64, version: 1, ..Default::default() }, t, vec![c[k], c[(k + 1) % 4]]);
                Member { prim: Prim::Way(w), role }
            })
            .collect();
        let t = ds.make_tags([("type", "multipolygon"), ("natural", "water")]);
        let lake = ds.load_relation(Meta { id: 1, version: 1, ..Default::default() }, t, sides);
        let (a, b, d) = (node(&mut ds, 5, 0.0, -0.0005), node(&mut ds, 6, 0.0, 0.0015), node(&mut ds, 7, 0.0, 0.004));
        let t = ds.make_tags([("highway", "primary"), ("bridge", "yes")]);
        let first = ds.load_way(Meta { id: 200, version: 1, ..Default::default() }, t, vec![a, b]);
        let t = ds.make_tags([("highway", "primary"), ("bridge", "yes")]);
        let next = ds.load_way(Meta { id: 201, version: 1, ..Default::default() }, t, vec![b, d]);
        ds.finish_load();
        let bb = BBox::from_degrees(-0.001, -0.001, 0.001, 0.001);
        let e = Excerpt::new(&ds, &bb, |ds, p| ds.tag(p, "natural").is_some() || ds.tag(p, "highway").is_some());
        let rels: Vec<Prim> = e.ds.relation_indices().map(|r| e.original(Prim::Relation(r))).collect();
        assert_eq!(rels, [Prim::Relation(lake)]);
        let ways: Vec<Prim> = e.ds.way_indices().map(|w| e.original(Prim::Way(w))).collect();
        assert!(ways.contains(&Prim::Way(first)) && ways.contains(&Prim::Way(next)));
    }

    #[test]
    fn objects_with_what_is_around_them() {
        let mut ds = DataSet::new();
        let m = |id| Meta { id, version: 1, ..Default::default() };
        let node = |ds: &mut DataSet, id: i64, lon: f64, tags: &[(&str, &str)]| {
            let t = ds.make_tags(tags.iter().copied());
            ds.load_node(m(id), t, LatLon::from_degrees(60.0, lon))
        };
        let house = node(&mut ds, 1, 0.0, &[("addr:street", "A")]);
        let way = |ds: &mut DataSet, id: i64, lon: f64, tags: &[(&str, &str)]| {
            let nodes = vec![node(ds, 10 * id, lon, &[]), node(ds, 10 * id + 1, lon + 0.0001, &[])];
            let t = ds.make_tags(tags.iter().copied());
            ds.load_way(m(id), t, nodes)
        };
        way(&mut ds, 10, 0.0030, &[("highway", "service"), ("name", "Near")]);
        way(&mut ds, 11, -0.0034, &[("highway", "service"), ("name", "West")]);
        way(&mut ds, 12, 0.02, &[("highway", "service"), ("name", "Far")]);
        way(&mut ds, 13, 0.001, &[("building", "yes")]);
        let side = way(&mut ds, 14, 0.001, &[]);
        let role = ds.intern("outer");
        let t = ds.make_tags([("place", "square"), ("name", "Square")]);
        let label = node(&mut ds, 2, 0.5, &[]);
        ds.load_relation(m(20), t, vec![Member { prim: Prim::Way(side), role }, Member { prim: Prim::Node(label), role }]);
        ds.finish_load();
        ds.bounds.push(BBox::from_degrees(59.0, -1.0, 61.0, 1.0));
        let named = |ds: &DataSet, p| ds.tag(p, "name").is_some();
        let sub = copy_with_surroundings(&ds, &[Prim::Node(house)], &[], Some((200.0, &named)));
        let found = |id: &str| id.parse().ok().and_then(|i| sub.find_live(i));
        for id in ["n1", "w10", "w11", "r20", "w14"] {
            assert!(found(id).is_some_and(|p| !sub.meta(p).is_incomplete()), "{id}");
        }
        assert!(found("w12").is_none() && found("w13").is_none(), "too far, not wanted");
        assert!(found("n2").is_none_or(|p| sub.meta(p).is_incomplete()), "a member far away: its id only");
        let r = found("r20").and_then(|p| p.relation()).unwrap();
        assert_eq!(sub.relation(r).members.len(), 2);
        assert_eq!(sub.str(sub.relation(r).members[0].role), "outer");
        assert_eq!(sub.bounds.len(), 1);
        assert_eq!(copy_with_surroundings(&ds, &[Prim::Node(house)], &[], None).live_counts(), (1, 0, 0));
        let there = copy_with_surroundings(&ds, &[], &[ds.coord(house)], Some((200.0, &named)));
        assert_eq!(there.way_indices().count(), sub.way_indices().count());
        let square = ds.find_live("r20".parse().unwrap()).unwrap();
        let alone = copy_with_surroundings(&ds, &[square], &[], None);
        assert_eq!(alone.live_counts(), (3, 1, 1), "its way, with its nodes, and its label");
        let sub = copy_with_surroundings(&ds, &[square], &[], Some((200.0, &named)));
        assert!(["w10", "w14", "n2"].iter().all(|id| sub.find_live(id.parse().unwrap()).is_some_and(|p| !sub.meta(p).is_incomplete())));
        assert!(sub.find_live("w12".parse().unwrap()).is_none());
    }

    #[test]
    fn copies_what_is_wanted_and_points_back() {
        let mut ds = DataSet::new();
        let node = |ds: &mut DataSet, id: i64, lat: f64, lon: f64, tags: &[(&str, &str)]| {
            let t = ds.make_tags(tags.iter().copied());
            ds.load_node(Meta { id, version: 1, ..Default::default() }, t, LatLon::from_degrees(lat, lon))
        };
        let a = node(&mut ds, 1, 0.0, 0.0, &[]);
        let b = node(&mut ds, 2, 0.0, 0.001, &[]);
        let c = node(&mut ds, 3, 0.001, 0.001, &[]);
        let tree = node(&mut ds, 4, 0.0005, 0.0005, &[("natural", "tree")]);
        let _far = node(&mut ds, 5, 1.0, 1.0, &[("natural", "tree")]);
        let _bench = node(&mut ds, 6, 0.0005, 0.0004, &[("amenity", "bench")]);
        let t = ds.make_tags([("highway", "residential")]);
        let road = ds.load_way(Meta { id: 10, version: 1, ..Default::default() }, t, vec![a, b, c]);
        let ring = crate::Tags::default();
        let outer = ds.load_way(Meta { id: 11, version: 1, ..Default::default() }, ring, vec![a, b, c, a]);
        let t = ds.make_tags([("type", "multipolygon"), ("landuse", "grass")]);
        let role = ds.intern("outer");
        let mp = ds.load_relation(Meta { id: 20, version: 1, ..Default::default() }, t, vec![Member { prim: Prim::Way(outer), role }]);
        ds.finish_load();
        let bb = BBox::from_degrees(-0.01, -0.01, 0.01, 0.01);
        let e = Excerpt::new(&ds, &bb, |ds, p| ds.tag(p, "highway").is_some() || ds.tag(p, "landuse").is_some() || ds.tag(p, "natural").is_some());
        let (n, w, r) = e.ds.live_counts();
        assert_eq!((n, w, r), (4, 2, 1));
        let originals: Vec<Prim> = e.ds.ways_in(&bb).into_iter().map(|w| e.original(Prim::Way(w))).collect();
        assert!(originals.contains(&Prim::Way(road)) && originals.contains(&Prim::Way(outer)));
        let trees: Vec<Prim> = e.ds.nodes_in(&bb).into_iter().filter(|&n| e.ds.tag(Prim::Node(n), "natural").is_some()).map(|n| e.original(Prim::Node(n))).collect();
        assert_eq!(trees, [Prim::Node(tree)]);
        let rels: Vec<Prim> = e.ds.relations_of(Prim::Way(e.ds.ways_in(&bb).into_iter().find(|&w| e.original(Prim::Way(w)) == Prim::Way(outer)).unwrap())).iter().map(|&r| e.original(Prim::Relation(r))).collect();
        assert_eq!(rels, [Prim::Relation(mp)]);
    }

    #[test]
    fn relations_around_follow_edits_and_trials() {
        let mut ds = DataSet::new();
        let m = |id| Meta { id, version: 1, ..Default::default() };
        let node = |ds: &mut DataSet, id: i64, lon: f64| ds.load_node(m(id), Default::default(), LatLon::from_degrees(0.0, lon));
        let (a, b, c) = (node(&mut ds, 1, 0.010), node(&mut ds, 2, 0.011), node(&mut ds, 3, 0.012));
        let role = ds.intern("outer");
        let w = ds.load_way(m(10), Default::default(), vec![a, b, c]);
        let t = ds.make_tags([("type", "multipolygon")]);
        let r = ds.load_relation(m(20), t, vec![Member { prim: Prim::Way(w), role }]);
        ds.finish_load();
        let here = BBox::from_degrees(-0.001, -0.001, 0.001, 0.001);
        assert!(ds.relations_around(&here).is_empty());
        ds.apply_all(vec![crate::Edit::Coord { node: a, coord: LatLon::from_degrees(0.0, -0.002) }]);
        assert_eq!(ds.relations_around(&here), [r]);
        let t = ds.trial_start();
        let undo = ds.apply_all(vec![crate::Edit::Coord { node: a, coord: LatLon::from_degrees(0.0, 0.010) }]);
        assert!(ds.relations_around(&here).is_empty());
        ds.apply_all(undo);
        ds.trial_end(t);
        ds.apply_all(vec![crate::Edit::Coord { node: c, coord: LatLon::from_degrees(0.0, 0.013) }]);
        assert_eq!(ds.relations_around(&here), [r]);
    }
}
