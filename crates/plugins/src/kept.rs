use std::collections::HashMap;
use std::time::{Duration, Instant};

use ureq::http::HeaderMap;

const LONGEST: Duration = Duration::from_secs(60 * 60);
const MOST: usize = 16 << 20;

#[derive(Default)]
pub(crate) struct Kept {
    pages: HashMap<(String, String), Page>,
}

struct Page {
    text: String,
    until: Instant,
}

impl Kept {
    pub fn find(&self, url: &str, lang: &str, now: Instant) -> Option<String> {
        self.pages.get(&(url.to_string(), lang.to_string())).filter(|p| now < p.until).map(|p| p.text.clone())
    }

    pub fn keep(&mut self, url: &str, lang: &str, text: &str, time: Duration, now: Instant) {
        if text.len() > MOST {
            return;
        }
        self.pages.remove(&(url.to_string(), lang.to_string()));
        self.pages.retain(|_, p| now < p.until);
        while self.pages.values().map(|p| p.text.len()).sum::<usize>() + text.len() > MOST {
            let Some(soonest) = self.pages.iter().min_by_key(|(_, p)| p.until).map(|(k, _)| k.clone()) else { break };
            self.pages.remove(&soonest);
        }
        self.pages.insert((url.to_string(), lang.to_string()), Page { text: text.to_string(), until: now + time });
    }
}

pub(crate) fn time(headers: &HeaderMap) -> Option<Duration> {
    let said: Vec<String> = headers.get_all("cache-control").iter().filter_map(|v| v.to_str().ok()).flat_map(|v| v.split(',')).map(|d| d.trim().to_ascii_lowercase()).collect();
    if said.iter().any(|d| d.starts_with("no-store") || d.starts_with("no-cache")) {
        return None;
    }
    let most: u64 = said.iter().find_map(|d| d.strip_prefix("max-age="))?.trim_matches('"').parse().ok()?;
    let age: u64 = headers.get("age").and_then(|v| v.to_str().ok()).and_then(|v| v.trim().parse().ok()).unwrap_or(0);
    let left = Duration::from_secs(most.saturating_sub(age)).min(LONGEST);
    (!left.is_zero()).then_some(left)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINUTE: Duration = Duration::from_secs(60);

    #[test]
    fn as_long_as_its_site_says() {
        let of = |list: &[(&'static str, &str)]| {
            let mut headers = HeaderMap::new();
            for (k, v) in list {
                headers.append(*k, v.parse().unwrap());
            }
            time(&headers).map(|t| t.as_secs())
        };
        assert_eq!(of(&[("cache-control", "max-age=300")]), Some(300));
        assert_eq!(of(&[("cache-control", "Public, Max-Age=300"), ("age", "100")]), Some(200));
        assert_eq!(of(&[("cache-control", "public"), ("cache-control", "max-age=300")]), Some(300));
        assert_eq!(of(&[("cache-control", "max-age=604800")]), Some(LONGEST.as_secs()), "a week is too long");
        for not in ["", "public", "max-age=0", "max-age=soon", "max-age=-1", "no-store", "no-cache, max-age=300", "max-age=300, no-store"] {
            assert_eq!(of(&[("cache-control", not)]), None, "{not}");
        }
        assert_eq!(of(&[("cache-control", "max-age=300"), ("age", "300")]), None);
        assert_eq!(of(&[]), None);
    }

    #[test]
    fn a_page_is_found_until_its_time_is_over() {
        let (mut kept, now) = (Kept::default(), Instant::now());
        kept.keep("https://example.org/a", "en", "one", MINUTE, now);
        let find = |kept: &Kept, url: &str, lang: &str, after: Duration| kept.find(url, lang, now + after);
        assert_eq!(find(&kept, "https://example.org/a", "en", MINUTE / 2).as_deref(), Some("one"));
        assert_eq!(find(&kept, "https://example.org/a", "en", MINUTE), None);
        assert_eq!(find(&kept, "https://example.org/a", "es", Duration::ZERO), None, "in another language");
        assert_eq!(find(&kept, "https://example.org/a?b", "en", Duration::ZERO), None);
        kept.keep("https://example.org/a", "en", "two", MINUTE * 2, now);
        assert_eq!(find(&kept, "https://example.org/a", "en", MINUTE).as_deref(), Some("two"));
        assert_eq!(kept.pages.len(), 1);
    }

    #[test]
    fn those_nearest_their_end_leave_room() {
        let (mut kept, now) = (Kept::default(), Instant::now());
        let third = "x".repeat(MOST / 3);
        for (url, minutes) in [("a", 3), ("b", 1), ("c", 2), ("d", 4)] {
            kept.keep(url, "en", &third, MINUTE * minutes, now);
        }
        let there = |kept: &Kept| ["a", "b", "c", "d"].map(|url| kept.find(url, "en", now).is_some());
        assert_eq!(there(&kept), [true, false, true, true]);
        kept.keep("e", "en", &"x".repeat(MOST + 1), MINUTE, now);
        assert_eq!(there(&kept), [true, false, true, true], "one too large changes nothing");
    }
}
