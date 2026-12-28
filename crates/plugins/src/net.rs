use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::{Arc, LazyLock, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use ureq::config::Config;
use ureq::http::Uri;
use ureq::unversioned::resolver::{DefaultResolver, ResolvedSocketAddrs, Resolver};
use ureq::unversioned::transport::{DefaultConnector, NextTimeout};

use crate::kept::{self, Kept};
use crate::messages;

const WAIT: Duration = Duration::from_secs(60);
const MOST_REQUESTS: u32 = 20;
const MOST_REDIRECTS: usize = 3;
const MOST_BODY: u64 = 4 << 20;

pub(crate) type Answers = HashMap<String, String>;

pub(crate) struct Net {
    pub hosts: Vec<String>,
    pub lang: String,
    pub answers: Option<Arc<Answers>>,
    pub asked: u32,
    pub waited: Duration,
}

impl Net {
    pub fn fetch(&mut self, url: &str) -> Result<String, String> {
        let host = permitted(url, &self.hosts)?;
        if self.asked == MOST_REQUESTS {
            return Err(format!("no more than {MOST_REQUESTS} requests each time"));
        }
        self.asked += 1;
        if let Some(answers) = &self.answers {
            return answers.get(url).cloned().ok_or_else(|| format!("the test has no answer for {url}"));
        }
        let left = WAIT.saturating_sub(self.waited);
        if left.is_zero() {
            return Err(messages::no_answer(&host, "it takes too long"));
        }
        let began = Instant::now();
        let answer = follow(url, &|url| permitted(url, &self.hosts).map(drop), &|url| once(&KEPT, url, &self.lang, &|| get(url, &self.lang, left.saturating_sub(began.elapsed()))));
        self.waited += began.elapsed();
        answer.map(|(text, _)| text)
    }
}

pub(crate) fn permitted(url: &str, hosts: &[String]) -> Result<String, String> {
    let host = site(url)?;
    if hosts.contains(&host) { Ok(host) } else { Err(format!("{url} can't be asked for: {host} isn't one of the sites in plugin.json")) }
}

pub(crate) fn public(url: &str) -> Result<(), String> {
    check_host(&site(url)?)
}

fn site(url: &str) -> Result<String, String> {
    let bad = |why: &str| format!("{url} can't be asked for: {why}");
    let uri: Uri = url.parse().map_err(|e| bad(&format!("{e}")))?;
    if uri.scheme_str() != Some("https") {
        return Err(bad("only https:// addresses can"));
    }
    let authority = uri.authority().ok_or_else(|| bad("it names no site"))?;
    if authority.as_str().contains('@') || authority.port_u16().is_some_and(|p| p != 443) {
        return Err(bad("it has a user name or a port"));
    }
    Ok(authority.host().to_ascii_lowercase())
}

pub(crate) fn check_host(host: &str) -> Result<(), String> {
    let label = |l: &str| !l.is_empty() && l.len() <= 63 && !l.starts_with('-') && !l.ends_with('-') && l.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-');
    let labels: Vec<&str> = host.split('.').collect();
    let last = labels.last().copied().unwrap_or_default();
    let fine = host.len() <= 253 && labels.len() > 1 && labels.iter().all(|l| label(l)) && last.starts_with(|c: char| c.is_ascii_lowercase()) && !matches!(last, "local" | "localhost" | "internal" | "lan" | "home" | "arpa");
    if fine { Ok(()) } else { Err(format!("\"{host}\" isn't a site's name, such as \"example.org\" (in lower case, without https://)")) }
}

static KEPT: LazyLock<Mutex<Kept>> = LazyLock::new(Default::default);

fn once(kept: &Mutex<Kept>, url: &str, lang: &str, ask: &dyn Fn() -> Result<Answer<Page>, String>) -> Result<Answer<Page>, String> {
    let kept = || kept.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(text) = kept().find(url, lang, Instant::now()) {
        return Ok(Answer::Body((text, None)));
    }
    let answer = ask()?;
    if let Answer::Body((text, Some(time))) = &answer {
        kept().keep(url, lang, text, *time, Instant::now());
    }
    Ok(answer)
}

type Page = (String, Option<Duration>);

enum Answer<T> {
    Body(T),
    Elsewhere(String),
}

fn follow<T>(url: &str, allowed: &dyn Fn(&str) -> Result<(), String>, ask: &dyn Fn(&str) -> Result<Answer<T>, String>) -> Result<T, String> {
    let mut url = url.to_string();
    for _ in 0..=MOST_REDIRECTS {
        allowed(&url)?;
        match ask(&url)? {
            Answer::Body(b) => return Ok(b),
            Answer::Elsewhere(to) => url = url::Url::parse(&url).and_then(|u| u.join(&to)).map_err(|e| format!("{to} can't be asked for: {e}"))?.into(),
        }
    }
    Err(format!("{url}: too many redirects"))
}

pub(crate) fn download(url: &str, most: u64) -> Result<Option<Vec<u8>>, String> {
    let began = Instant::now();
    follow(url, &public, &|url| {
        let host = mapache_io::http::host(url);
        let mut answer = match ask(url, "en", WAIT.saturating_sub(began.elapsed()))? {
            Ok(answer) => answer,
            Err(to) => return Ok(Answer::Elsewhere(to)),
        };
        match answer.status().as_u16() {
            404 | 410 => Ok(Answer::Body(None)),
            200..=299 => match answer.body_mut().with_config().limit(most).read_to_vec() {
                Ok(bytes) => Ok(Answer::Body(Some(bytes))),
                Err(ureq::Error::BodyExceedsLimit(_)) => Err(messages::too_large(most.div_ceil(1 << 20))),
                Err(e) => Err(messages::no_answer(host, &e.to_string())),
            },
            status => Err(messages::refused(host, status)),
        }
    })
}

fn get(url: &str, lang: &str, left: Duration) -> Result<Answer<Page>, String> {
    let host = mapache_io::http::host(url);
    let mut answer = match ask(url, lang, left)? {
        Ok(answer) => answer,
        Err(to) => return Ok(Answer::Elsewhere(to)),
    };
    if !answer.status().is_success() {
        return Err(messages::refused(host, answer.status().as_u16()));
    }
    let time = kept::time(answer.headers());
    answer.body_mut().with_config().limit(MOST_BODY).read_to_string().map(|text| Answer::Body((text, time))).map_err(|e| messages::no_answer(host, &e.to_string()))
}

fn ask(url: &str, lang: &str, left: Duration) -> Result<Result<ureq::http::Response<ureq::Body>, String>, String> {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    let agent = AGENT.get_or_init(|| {
        let config = mapache_io::http::config(WAIT).https_only(true).max_redirects(0).http_status_as_error(false).build();
        ureq::Agent::with_parts(config, DefaultConnector::default(), Public(DefaultResolver::default()))
    });
    let host = mapache_io::http::host(url);
    let answered = agent.get(url).header("Accept-Language", format!("{lang}, en;q=0.5")).config().timeout_global(Some(left.max(Duration::from_millis(1)))).build().call();
    let answer = answered.map_err(|e| messages::no_answer(host, &e.to_string()))?;
    if answer.status().is_redirection()
        && let Some(to) = answer.headers().get("location").and_then(|v| v.to_str().ok())
    {
        return Ok(Err(to.to_string()));
    }
    Ok(Ok(answer))
}

#[derive(Debug)]
struct Public(DefaultResolver);

impl Resolver for Public {
    fn resolve(&self, uri: &Uri, config: &Config, timeout: NextTimeout) -> Result<ResolvedSocketAddrs, ureq::Error> {
        let found = self.0.resolve(uri, config, timeout)?;
        if config.proxy().is_some_and(|p| p.uri() == uri) {
            return Ok(found);
        }
        let mut public = self.empty();
        for a in found.iter().filter(|a| is_public(a.ip())) {
            public.push(*a);
        }
        if public.is_empty() { Err(ureq::Error::HostNotFound) } else { Ok(public) }
    }
}

fn is_public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => is_public_v4(ip),
        IpAddr::V6(ip) => is_public_v6(ip),
    }
}

fn is_public_v4(ip: Ipv4Addr) -> bool {
    let [a, b, c, _] = ip.octets();
    let shared = a == 100 && (64..128).contains(&b);
    let special = a == 0 || a >= 240 || (a == 192 && b == 0 && c == 0) || (a == 198 && (b == 18 || b == 19));
    !(shared || special || ip.is_private() || ip.is_loopback() || ip.is_link_local() || ip.is_multicast() || ip.is_documentation())
}

fn is_public_v6(ip: Ipv6Addr) -> bool {
    let s = ip.segments();
    let v4 = |hi: u16, lo: u16| is_public_v4(Ipv4Addr::from((u32::from(hi) << 16) | u32::from(lo)));
    match s {
        [0, 0, 0, 0, 0, 0xffff, hi, lo] | [0x64, 0xff9b, 0, 0, 0, 0, hi, lo] | [0x2002, hi, lo, ..] => v4(hi, lo),
        [0x2001, 0..0x200 | 0xdb8, ..] | [0x3fff, 0..0x1000, ..] => false,
        _ => s[0] & 0xe000 == 0x2000,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hosts() -> Vec<String> {
        vec!["example.org".into(), "data.example.org".into()]
    }

    #[test]
    fn only_the_sites_it_names() {
        for fine in ["https://example.org/a?b=c", "https://EXAMPLE.org", "https://example.org:443/", "https://data.example.org/x"] {
            assert!(permitted(fine, &hosts()).is_ok(), "{fine}");
        }
        for bad in [
            "http://example.org/",
            "https://example.com/",
            "https://other.example.org/",
            "https://example.org.evil.com/",
            "https://example.org@evil.com/",
            "https://user@example.org/",
            "https://example.org:8443/",
            "file:///etc/hosts",
            "/a",
            "https://",
            "",
        ] {
            assert!(permitted(bad, &hosts()).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_site_is_a_public_name() {
        for fine in ["example.org", "osmose.openstreetmap.fr", "a-b.example.co.uk", "xn--bcher-kva.example"] {
            assert!(check_host(fine).is_ok(), "{fine}");
        }
        for bad in ["", "localhost", "example", "127.0.0.1", "[::1]", "printer.local", "a.internal", "*.example.org", "https://example.org", "example.org/", "example.org:80", "Example.org", ".org", "a..b"] {
            assert!(check_host(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn never_this_computer_nor_a_private_network() {
        for bad in ["127.0.0.1", "10.1.2.3", "172.16.0.1", "192.168.1.1", "169.254.169.254", "100.64.0.1", "0.0.0.0", "224.0.0.1", "255.255.255.255", "198.18.0.1", "::1", "::", "fe80::1", "fd00::1", "ff02::1", "::ffff:127.0.0.1", "::ffff:192.168.1.1", "64:ff9b::a00:1", "2002:7f00:1::", "2001:db8::1", "2001:0:1::1", "2001:2::1", "3fff:1::1"] {
            assert!(!is_public(bad.parse().unwrap()), "{bad}");
        }
        for fine in ["8.8.8.8", "100.128.0.1", "172.32.0.1", "2a01:4f8::1", "2001:4860:4860::8888", "::ffff:8.8.8.8"] {
            assert!(is_public(fine.parse().unwrap()), "{fine}");
        }
        let agent = ureq::Agent::with_parts(Config::builder().proxy(None).build(), DefaultConnector::default(), Public(DefaultResolver::default()));
        assert!(matches!(agent.get("https://localhost/").call(), Err(ureq::Error::HostNotFound)));
    }

    #[test]
    fn a_redirect_is_looked_at_too() {
        let to = |place: &'static str| move |url: &str| Ok(if url.ends_with("/start") { Answer::Elsewhere(place.into()) } else { Answer::Body(url.to_string()) });
        let go = |place| follow("https://example.org/start", &|url| permitted(url, &hosts()).map(drop), &to(place));
        assert_eq!(go("/there").unwrap(), "https://example.org/there");
        assert_eq!(go("there").unwrap(), "https://example.org/there");
        assert_eq!(go("?page=2").unwrap(), "https://example.org/start?page=2");
        assert_eq!(go("https://data.example.org/x").unwrap(), "https://data.example.org/x");
        for bad in ["https://evil.com/", "//evil.com/", "\\\\evil.com/", "file:///etc/hosts", "http://example.org/", "https://127.0.0.1/"] {
            assert!(go(bad).is_err(), "{bad}");
        }
        assert!(go("/start").unwrap_err().contains("too many"));
    }

    #[test]
    fn a_page_its_site_lets_keep_is_asked_for_once() {
        let (kept, asked) = (Mutex::default(), std::cell::Cell::new(0));
        let ask = |url: &str, lang: &str, time: Option<Duration>| {
            let answer = once(&kept, url, lang, &|| {
                asked.set(asked.get() + 1);
                Ok(Answer::Body((format!("{url} {lang}"), time)))
            });
            assert!(matches!(answer, Ok(Answer::Body((text, _))) if text == format!("{url} {lang}")));
            asked.get()
        };
        let minute = Some(Duration::from_secs(60));
        assert_eq!([ask("a", "en", minute), ask("a", "en", minute)], [1, 1]);
        assert_eq!(ask("a", "es", minute), 2, "in another language");
        assert_eq!([ask("b", "en", None), ask("b", "en", None)], [3, 4], "it doesn't let it");
        assert!(once(&kept, "c", "en", &|| Err("no".into())).is_err());
        assert_eq!(ask("c", "en", minute), 5);
    }

    #[test]
    fn a_call_asks_only_so_often() {
        let answers = Answers::from([("https://example.org/a".to_string(), "yes".to_string())]);
        let mut net = Net { hosts: hosts(), lang: "en".into(), answers: Some(Arc::new(answers)), asked: 0, waited: Duration::ZERO };
        assert_eq!(net.fetch("https://example.org/a").unwrap(), "yes");
        assert!(net.fetch("https://example.org/b").unwrap_err().contains("no answer for"));
        for _ in 2..MOST_REQUESTS {
            let _ = net.fetch("https://example.org/a");
        }
        assert!(net.fetch("https://example.org/a").unwrap_err().contains("no more than"));
    }
}
