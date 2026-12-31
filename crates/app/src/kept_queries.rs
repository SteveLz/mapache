use mapache_presets::fold;

const RECENT: &str = "find.recent";
const FAVORITES: &str = "find.favorites";
const MAX_RECENT: usize = 12;
const MAX_MATCHING: usize = 3;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct KeptQueries {
    recent: Vec<String>,
    favorites: Vec<String>,
}

impl KeptQueries {
    pub fn load() -> Self {
        KeptQueries { recent: crate::theme::pref(RECENT).unwrap_or_default(), favorites: crate::theme::pref(FAVORITES).unwrap_or_default() }
    }

    pub fn save(&self) {
        crate::theme::set_pref(RECENT, &self.recent);
        crate::theme::set_pref(FAVORITES, &self.favorites);
    }

    pub fn is_favorite(&self, query: &str) -> bool {
        self.favorites.iter().any(|q| q == query)
    }

    pub fn use_query(&mut self, query: &str) {
        let query = query.trim();
        if query.is_empty() {
            return;
        }
        self.recent.retain(|q| q != query);
        self.recent.insert(0, query.to_string());
        self.recent.truncate(MAX_RECENT);
    }

    pub fn toggle_favorite(&mut self, query: &str) {
        if self.is_favorite(query) {
            self.favorites.retain(|q| q != query);
        } else {
            self.favorites.push(query.to_string());
        }
    }

    pub fn list(&self) -> Vec<&str> {
        let last = self.recent.first();
        let recent = self.recent.iter().skip(1).filter(|q| !self.is_favorite(q));
        let favorites = self.favorites.iter().filter(|q| Some(*q) != last);
        last.into_iter().chain(recent).chain(favorites).map(String::as_str).collect()
    }

    pub fn matching(&self, typed: &str) -> Vec<&str> {
        let folded = fold(typed);
        self.list().into_iter().filter(|q| *q != typed && fold(q).contains(&folded)).take(MAX_MATCHING).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_one_used_is_first() {
        let mut k = KeptQueries::default();
        for q in ["building", "highway=residential -name", " building ", "", "untagged new type:way"] {
            k.use_query(q);
        }
        assert_eq!(k.list(), ["untagged new type:way", "building", "highway=residential -name"], "each once");
        k.toggle_favorite("building");
        k.toggle_favorite("untagged new type:way");
        assert_eq!(k.list(), ["untagged new type:way", "highway=residential -name", "building"]);
        k.use_query("shop");
        assert_eq!(k.list(), ["shop", "highway=residential -name", "building", "untagged new type:way"]);
        k.toggle_favorite("building");
        assert_eq!(k.list(), ["shop", "building", "highway=residential -name", "untagged new type:way"], "recent again");
        for i in 0..20 {
            k.use_query(&format!("lanes={i}"));
        }
        assert_eq!(k.list().len(), MAX_RECENT + 1);
        assert_eq!(k.list().last(), Some(&"untagged new type:way"));
    }

    #[test]
    fn what_is_typed_finds_them() {
        let mut k = KeptQueries::default();
        for q in ["name~José", "untagged new type:way", "untagged"] {
            k.use_query(q);
        }
        assert_eq!(k.matching("UNT"), ["untagged", "untagged new type:way"]);
        assert_eq!(k.matching("untagged"), ["untagged new type:way"], "not the one typed");
        assert_eq!(k.matching("jose"), ["name~José"]);
        for i in 0..9 {
            k.use_query(&format!("lanes={i}"));
        }
        assert_eq!(k.matching("lanes").len(), MAX_MATCHING);
    }
}
