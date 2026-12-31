use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, PartialEq)]
pub struct Marked {
    pub selection: u64,
    pub keys: BTreeSet<String>,
    from: String,
}

impl Marked {
    pub fn new(selection: u64) -> Self {
        Marked { selection, keys: BTreeSet::new(), from: String::new() }
    }

    pub fn click<V>(&mut self, key: &str, range: bool, tags: &BTreeMap<String, V>) {
        if range && tags.contains_key(&self.from) {
            let (a, b) = if self.from.as_str() <= key { (self.from.as_str(), key) } else { (key, self.from.as_str()) };
            self.keys = tags.keys().filter(|k| (a..=b).contains(&k.as_str())).cloned().collect();
            return;
        }
        if range || !self.keys.remove(key) {
            self.keys.insert(key.to_string());
        }
        self.from = key.to_string();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clicks_mark_rows() {
        let tags: BTreeMap<String, ()> = ["a", "b", "c", "d", "e"].map(|k| (k.to_string(), ())).into();
        let mut m = Marked::new(1);
        let mut click = |key: &str, range: bool| {
            m.click(key, range, &tags);
            m.keys.iter().cloned().collect::<String>()
        };
        assert_eq!(click("b", false), "b");
        assert_eq!(click("d", false), "bd", "apart");
        assert_eq!(click("b", false), "d", "again: not marked");
        assert_eq!(click("d", true), "bcd", "from the last one clicked");
        assert_eq!(click("a", true), "ab", "and up, from the same one");
        let mut m = Marked::new(1);
        m.click("c", true, &tags);
        assert_eq!(m.keys, BTreeSet::from(["c".to_string()]));
        m.from = "gone".into();
        m.click("d", true, &tags);
        assert_eq!(m.keys, BTreeSet::from(["c".to_string(), "d".to_string()]));
    }
}
