use crate::{Field, FieldKind};

pub type TagChange = (String, Option<String>);

impl Field {
    pub fn side_keys(&self) -> Option<[String; 4]> {
        let [left, right] = &self.keys[..] else { return None };
        if self.kind != FieldKind::Sides || !left.contains(":left") || !right.contains(":right") {
            return None;
        }
        Some([left.clone(), right.clone(), left.replacen(":left", ":both", 1), left.replacen(":left", "", 1)])
    }

    pub fn sides<'a>(&self, tag: impl Fn(&str) -> Option<&'a str>) -> [Option<&'a str>; 2] {
        let Some([left, right, both, plain]) = self.side_keys() else { return [None; 2] };
        let plain = match tag(&plain) {
            Some("both") => [Some("yes"); 2],
            Some("left") => [Some("yes"), Some("no")],
            Some("right") => [Some("no"), Some("yes")],
            Some("none") => [Some("no"); 2],
            other => [other; 2],
        };
        let both = tag(&both);
        [tag(&left).or(both).or(plain[0]), tag(&right).or(both).or(plain[1])]
    }

    pub fn set_side<'a>(&self, tag: impl Fn(&str) -> Option<&'a str>, side: usize, value: Option<&'a str>) -> Vec<TagChange> {
        let Some([left, right, both, plain]) = self.side_keys() else { return Vec::new() };
        let mut now = self.sides(&tag);
        now[side] = value;
        let alike = now[0] == now[1];
        let own = |i: usize| now[i].filter(|_| !alike);
        [(left, own(0)), (right, own(1)), (both, now[0].filter(|_| alike)), (plain, None)]
            .into_iter()
            .filter(|(k, v)| tag(k) != *v)
            .map(|(k, v)| (k, v.map(str::to_string)))
            .collect()
    }

    pub fn check_values(&self) -> Vec<&str> {
        let mut own: Vec<&str> = self.options.iter().map(String::as_str).filter(|o| *o != "undefined").collect();
        if own.is_empty() {
            return vec!["no", "yes"];
        }
        own.sort_by_key(|o| match *o {
            "no" => 0,
            "yes" => 1,
            _ => 2,
        });
        own
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn field(id: &str) -> Field {
        crate::PresetIndex::builtin().packs().find_map(|(p, _)| p.fields.get(id).cloned()).unwrap()
    }

    type Tags = BTreeMap<String, String>;

    fn tags(l: &[(&str, &str)]) -> Tags {
        l.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    #[test]
    fn each_side_is_read_however_it_is_tagged() {
        let read = |f: &str, l: &[(&str, &str)]| {
            let t = tags(l);
            field(f).sides(|k| t.get(k).map(String::as_str)).map(|v| v.map(str::to_string))
        };
        let is = |l: &str, r: &str| [l, r].map(|v| (!v.is_empty()).then(|| v.to_string()));
        assert_eq!(read("sidewalk", &[]), is("", ""));
        assert_eq!(read("sidewalk", &[("sidewalk", "both")]), is("yes", "yes"));
        assert_eq!(read("sidewalk", &[("sidewalk", "left")]), is("yes", "no"));
        assert_eq!(read("sidewalk", &[("sidewalk", "right")]), is("no", "yes"));
        assert_eq!(read("sidewalk", &[("sidewalk", "none")]), is("no", "no"));
        assert_eq!(read("sidewalk", &[("sidewalk", "separate")]), is("separate", "separate"));
        assert_eq!(read("sidewalk", &[("sidewalk:both", "yes"), ("sidewalk:right", "no"), ("sidewalk", "left")]), is("yes", "no"));
        assert_eq!(read("cycleway", &[("cycleway:left", "lane")]), is("lane", ""));
        assert_eq!(read("cycleway", &[("cycleway", "track")]), is("track", "track"));
        assert_eq!(read("parking/side/orientation", &[("parking:both:orientation", "parallel"), ("parking:left:orientation", "diagonal")]), is("diagonal", "parallel"));
    }

    #[test]
    fn a_side_changed_leaves_the_other() {
        let set = |f: &str, l: &[(&str, &str)], side: usize, value: Option<&str>| {
            let mut t = tags(l);
            let old = t.clone();
            for (k, v) in field(f).set_side(|k| old.get(k).map(String::as_str), side, value) {
                match v {
                    Some(v) => t.insert(k, v),
                    None => t.remove(&k),
                };
            }
            t
        };
        assert_eq!(set("cycleway", &[], 1, Some("lane")), tags(&[("cycleway:right", "lane")]));
        assert_eq!(set("cycleway", &[("cycleway:right", "lane")], 0, Some("lane")), tags(&[("cycleway:both", "lane")]));
        assert_eq!(set("cycleway", &[("cycleway:both", "lane")], 0, Some("no")), tags(&[("cycleway:left", "no"), ("cycleway:right", "lane")]));
        assert_eq!(set("sidewalk", &[("sidewalk", "left")], 1, Some("separate")), tags(&[("sidewalk:left", "yes"), ("sidewalk:right", "separate")]));
        assert_eq!(set("sidewalk", &[("sidewalk", "both")], 1, None), tags(&[("sidewalk:left", "yes")]));
        assert_eq!(set("sidewalk", &[("sidewalk:left", "yes")], 0, None), tags(&[]));
        let t = [("parking:both", "lane"), ("parking:both:orientation", "parallel")];
        assert_eq!(set("parking/side/parking", &t, 0, Some("no")), tags(&[("parking:both:orientation", "parallel"), ("parking:left", "no"), ("parking:right", "lane")]));
        assert_eq!(set("parking/side/orientation", &t, 0, Some("diagonal")), tags(&[("parking:both", "lane"), ("parking:left:orientation", "diagonal"), ("parking:right:orientation", "parallel")]));
    }

    #[test]
    fn a_yes_or_no_field_has_its_own_values() {
        assert_eq!(field("crossing_raised").check_values(), ["table"]);
        assert_eq!(field("barrier_planter").check_values(), ["planter"]);
        assert_eq!(field("horse_riding").check_values(), ["horse_riding"]);
        assert_eq!(field("irrigation_pivot").check_values(), ["pivot"]);
        assert_eq!(field("bicycle_road").check_values(), ["yes"]);
        assert_eq!(field("oneway").check_values(), ["no", "yes", "reversible", "alternating"]);
        assert_eq!(field("atm").check_values(), ["no", "yes"]);
    }

    #[test]
    fn a_field_of_sides_is_in_use_by_any_of_its_keys() {
        let f = field("sidewalk");
        for k in ["sidewalk", "sidewalk:both", "sidewalk:left", "sidewalk:right"] {
            assert!(f.in_use([k].into_iter()), "{k}");
        }
        assert!(!f.in_use(["sidewalk:left:surface", "cycleway"].into_iter()));
    }
}
