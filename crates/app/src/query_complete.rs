use mapache_editor::query::{last_word, written, Key, Term};
use mapache_presets::fold;

const MAX: usize = 5;

const WORDS: &[(&str, &str)] = &[
    ("untagged", "No tags at all"),
    ("new", "Created here, not uploaded yet"),
    ("modified", "Edited here (new, changed, or a way whose nodes moved)"),
    ("closed", "A closed way"),
    ("type:way", "Object type (node, way, relation)"),
    ("type:node", "Object type (node, way, relation)"),
    ("type:relation", "Object type (node, way, relation)"),
    ("in:way", "A node of a way"),
    ("in:relation", "A member of a relation"),
];

#[derive(Clone, Debug, PartialEq)]
pub struct Completion {
    pub query: String,
    pub word: String,
    pub about: About,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum About {
    Used(usize),
    Says(&'static str),
}

pub fn complete(query: &str, keys: impl Iterator<Item = (String, usize)>, values: impl FnOnce(&str) -> Vec<(String, usize)>) -> Vec<Completion> {
    let Some(word) = last_word(query) else { return Vec::new() };
    let before = &query[..query.len() - word.len()];
    let (minus, rest) = word.strip_prefix('-').map_or(("", word), |r| ("-", r));
    let (within, term) = rest.strip_prefix("in:").map_or(("", rest), |r| ("in:", r));
    let head = format!("{minus}{within}");
    let offer = |word: String, about: About| Completion { query: format!("{before}{word}"), word, about };
    if term.contains(['<', '>', '~']) || term.starts_with('|') || ["user:", "changeset:", "version:", "timestamp:", "nodes:", "ways:", "only:"].iter().any(|p| term.starts_with(p)) {
        return Vec::new();
    }
    if let Some((key, written_so_far)) = term.split_once('=') {
        if !minus.is_empty() {
            return Vec::new();
        }
        let (key, op) = key.strip_suffix('!').map_or((key, "="), |k| (k, "!="));
        let (others, typed) = match written_so_far.strip_prefix('"') {
            Some(open) if !open.contains('"') => ("", open),
            Some(_) => return Vec::new(),
            None => written_so_far.rfind('|').map_or(("", written_so_far), |i| written_so_far.split_at(i + 1)),
        };
        let name = key.trim_matches('"');
        let about = |n| if op == "=" { About::Used(n) } else { About::Says("Another value, or no value") };
        return ranked(values(name).into_iter(), typed)
            .filter_map(|(v, n)| {
                let value = written(&v);
                let term = format!("{key}{op}{others}{value}");
                let reads = match Term::parse(&term) {
                    Ok(Term::Eq(Key::Exact(k), vs) | Term::Ne(Key::Exact(k), vs)) => k == name && vs.last() == Some(&v),
                    _ => false,
                };
                reads.then(|| offer(format!("{head}{term}"), about(n)))
            })
            .take(MAX)
            .collect();
    }
    if term.is_empty() && within.is_empty() || term.contains(['"', '*', '|', '!']) {
        return Vec::new();
    }
    let words = WORDS.iter().filter(|(w, _)| w.starts_with(rest) && *w != rest && (minus.is_empty() || w.starts_with("in:"))).map(|(w, about)| offer(format!("{minus}{w}"), About::Says(if minus.is_empty() { about } else { "Not so (also -in:relation…)" })));
    let about = |n| if minus.is_empty() || !within.is_empty() { About::Used(n) } else { About::Says("Lacks the key") };
    let keys = ranked(keys, term).filter_map(|(k, n)| {
        let key = written(&k);
        let reads = matches!(Term::parse(&key), Ok(Term::Has(Key::Exact(x))) if x == k);
        reads.then(|| offer(format!("{head}{key}"), about(n)))
    });
    let keys = keys.filter(|_| !term.is_empty());
    words.chain(keys).take(MAX).collect()
}

fn ranked(all: impl Iterator<Item = (String, usize)>, typed: &str) -> impl Iterator<Item = (String, usize)> {
    let folded = fold(typed);
    let mut found: Vec<(bool, (String, usize))> = all
        .filter(|(s, _)| s != typed)
        .filter_map(|(s, n)| {
            let f = fold(&s);
            f.contains(&folded).then(|| (!f.starts_with(&folded), (s, n)))
        })
        .collect();
    found.sort_by(|(a, (s, n)), (b, (t, m))| (a, m, s).cmp(&(b, n, t)));
    found.into_iter().map(|(_, x)| x)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn offered(q: &str) -> Vec<Completion> {
        let counts = |v: &[(&str, usize)]| v.iter().map(|(s, n)| (s.to_string(), *n)).collect::<Vec<_>>();
        let keys = counts(&[("name", 90), ("highway", 50), ("lanes", 20), ("turn:lanes", 30), ("change:lanes", 5), ("new", 4), ("a key", 3), ("addr:street", 2)]);
        complete(q, keys.into_iter(), |k| match k {
            "highway" => counts(&[("residential", 30), ("service", 12), ("primary", 5), ("tertiary", 2), ("track", 1), ("path", 1)]),
            "name" => counts(&[("Calle Mayor", 3), ("José", 2), ("a|b", 1), ("the \"inn\"", 1)]),
            "a key" => counts(&[("yes", 1)]),
            _ => Vec::new(),
        })
    }

    fn words(q: &str) -> Vec<String> {
        offered(q).into_iter().map(|c| c.word).collect()
    }

    #[test]
    fn the_last_word_goes_on_as_a_key_or_a_word() {
        assert_eq!(words("unt"), ["untagged"]);
        assert_eq!(words("high"), ["highway"]);
        assert_eq!(offered("high")[0].about, About::Used(50));
        assert_eq!(words("HIGH"), ["highway"]);
        assert_eq!(words("lanes"), ["turn:lanes", "change:lanes"], "not the one written");
        assert_eq!(words("la"), ["lanes", "turn:lanes", "change:lanes"], "those that start so first");
        assert_eq!(words("n"), ["new", "name", "turn:lanes", "lanes", "change:lanes"], "then the most used");
        assert_eq!(words("type:"), ["type:way", "type:node", "type:relation"]);
        assert_eq!(words("a unt"), ["untagged"], "the last word alone");
        assert_eq!(words("key"), ["\"a key\""], "quoted where it has to be");
        let c = &offered("highway=residential  -na")[0];
        assert_eq!((c.query.as_str(), c.word.as_str(), c.about), ("highway=residential  -name", "-name", About::Says("Lacks the key")));
        assert_eq!(offered("shop | high")[0].query, "shop | highway");
        assert_eq!(words("-unt"), Vec::<String>::new(), "-untagged is a key");
        assert_eq!(words("-in:"), ["-in:way", "-in:relation"]);
        assert_eq!(words("in:high"), ["in:highway"]);
    }

    #[test]
    fn values_of_the_key_written() {
        assert_eq!(words("highway=res"), ["highway=residential"]);
        assert_eq!(offered("highway=res")[0].about, About::Used(30));
        assert_eq!(words("highway="), ["highway=residential", "highway=service", "highway=primary", "highway=tertiary", "highway=path"], "the most used");
        assert_eq!(words("highway!=res"), ["highway!=residential"]);
        assert_eq!(words("highway=primary|ter"), ["highway=primary|tertiary"]);
        assert_eq!(words("in:highway=res"), ["in:highway=residential"]);
        assert_eq!(words("name=cal"), ["name=\"Calle Mayor\""]);
        assert_eq!(words("name=\"calle m"), ["name=\"Calle Mayor\""]);
        assert_eq!(words("name=jose"), ["name=José"]);
        assert_eq!(words("name=a|"), ["name=a|José"], "none that needs quotes among others");
        assert_eq!(words("\"a key\"=y"), ["\"a key\"=yes"]);
        assert!(!words("name=inn").iter().any(|w| w.contains("inn")), "it can't be written");
    }

    #[test]
    fn nothing_where_it_is_something_else() {
        for q in ["", "high ", "lanes>2", "lanes>", "name~ma", "name~/^na", "user:na", "version:", "nodes:>5", "only:na", "-", "|", "na*", "-highway=res", "name=\"José\""] {
            assert_eq!(words(q), Vec::<String>::new(), "{q:?}");
        }
    }

    #[test]
    fn what_is_offered_can_be_run() {
        for q in ["n", "a", "highway=", "highway!=", "highway=path|", "name=", "name!=", "-a", "in:", "in:n", "\"a key\"=", "shop | n", "t"] {
            for c in offered(q) {
                assert!(mapache_editor::query::Query::parse(&c.query).is_ok(), "{q:?} -> {:?}", c.query);
                assert!(c.query.ends_with(&c.word));
            }
        }
    }
}
