use std::collections::BTreeMap;

pub fn default_value(key: &str, waterway: bool) -> &'static str {
    match key {
        "bridge" if waterway => "aqueduct",
        "tunnel" if waterway => "culvert",
        _ => "yes",
    }
}

pub fn layer_of(key: &str, value: &str) -> Option<&'static str> {
    match (key, value) {
        (_, "no") | ("tunnel", "building_passage") => None,
        ("bridge", _) => Some("1"),
        ("tunnel", _) => Some("-1"),
        _ => None,
    }
}

pub fn changes(keys: &[String], pick: Option<(&str, &str)>, now: impl Fn(&str) -> Option<Option<String>>) -> BTreeMap<String, Option<String>> {
    let mut out: BTreeMap<String, Option<String>> = keys.iter().filter(|k| pick.is_none_or(|(p, _)| p != k.as_str()) && now(k).is_some()).map(|k| (k.clone(), None)).collect();
    if let Some((k, v)) = pick {
        out.insert(k.to_string(), Some(v.to_string()));
    }
    let had = keys.iter().find_map(|k| layer_of(k, &now(k)??));
    let goes = pick.and_then(|(k, v)| layer_of(k, v));
    let ours = match now("layer") {
        None => true,
        Some(l) => had.is_some() && l.as_deref() == had,
    };
    if ours && goes != had && (goes.is_some() || now("layer").is_some()) {
        out.insert("layer".into(), goes.map(str::to_string));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn after(tags: &[(&str, &str)], pick: Option<(&str, &str)>) -> Vec<(String, String)> {
        let keys = ["bridge", "tunnel", "embankment"].map(str::to_string);
        let now = |k: &str| tags.iter().find(|(t, _)| *t == k).map(|(_, v)| (*v != "~").then(|| v.to_string()));
        changes(&keys, pick, now).into_iter().map(|(k, v)| (k, v.unwrap_or_else(|| "-".into()))).collect()
    }

    fn pairs(p: &[(&str, &str)]) -> Vec<(String, String)> {
        p.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    #[test]
    fn a_structure_brings_its_layer() {
        assert_eq!(after(&[], Some(("bridge", "yes"))), pairs(&[("bridge", "yes"), ("layer", "1")]));
        assert_eq!(after(&[], Some(("tunnel", "culvert"))), pairs(&[("layer", "-1"), ("tunnel", "culvert")]));
        assert_eq!(after(&[], Some(("embankment", "yes"))), pairs(&[("embankment", "yes")]));
        assert_eq!(after(&[], Some(("tunnel", "building_passage"))), pairs(&[("tunnel", "building_passage")]));
        assert_eq!(after(&[("bridge", "yes"), ("layer", "1")], Some(("tunnel", "yes"))), pairs(&[("bridge", "-"), ("layer", "-1"), ("tunnel", "yes")]));
        assert_eq!(after(&[("bridge", "yes"), ("layer", "1")], None), pairs(&[("bridge", "-"), ("layer", "-")]));
        assert_eq!(after(&[("tunnel", "yes"), ("layer", "-1")], Some(("tunnel", "building_passage"))), pairs(&[("layer", "-"), ("tunnel", "building_passage")]));
        assert_eq!(after(&[("bridge", "yes")], Some(("bridge", "viaduct"))), pairs(&[("bridge", "viaduct")]));
        assert_eq!(after(&[("bridge", "yes")], None), pairs(&[("bridge", "-")]));
        assert_eq!(after(&[("bridge", "yes"), ("layer", "1")], Some(("bridge", "viaduct"))), pairs(&[("bridge", "viaduct")]));
    }

    #[test]
    fn the_mapper_s_layer_stays() {
        assert_eq!(after(&[("layer", "2")], Some(("bridge", "yes"))), pairs(&[("bridge", "yes")]));
        assert_eq!(after(&[("bridge", "yes"), ("layer", "2")], None), pairs(&[("bridge", "-")]));
        assert_eq!(after(&[("bridge", "yes"), ("layer", "2")], Some(("tunnel", "yes"))), pairs(&[("bridge", "-"), ("tunnel", "yes")]));
        assert_eq!(after(&[("layer", "1")], None), pairs(&[]));
        assert_eq!(after(&[("layer", "1")], Some(("tunnel", "yes"))), pairs(&[("tunnel", "yes")]));
        assert_eq!(after(&[("layer", "~")], Some(("bridge", "yes"))), pairs(&[("bridge", "yes")]));
        assert_eq!(after(&[("bridge", "~"), ("layer", "~")], None), pairs(&[("bridge", "-")]));
    }

    #[test]
    fn a_waterway_s_own() {
        assert_eq!((default_value("bridge", true), default_value("tunnel", true)), ("aqueduct", "culvert"));
        assert_eq!((default_value("bridge", false), default_value("tunnel", false), default_value("ford", true)), ("yes", "yes", "yes"));
    }
}
