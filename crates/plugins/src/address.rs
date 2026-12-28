use serde::{Deserialize, Serialize};
use url::Url;

use crate::manifest::{FILE, MOST_CODE, MOST_MANIFEST};
use crate::{messages, net};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Address(Url);

impl TryFrom<String> for Address {
    type Error = String;

    fn try_from(text: String) -> Result<Address, String> {
        let url = Url::parse(&text).map_err(|e| e.to_string())?;
        net::public(&text)?;
        if url.path_segments().and_then(|mut s| s.next_back()) == Some(FILE) { Ok(Address(url)) } else { Err(messages::no_address()) }
    }
}

impl From<Address> for String {
    fn from(a: Address) -> String {
        a.0.into()
    }
}

impl std::fmt::Display for Address {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

impl Address {
    pub fn parse(text: &str) -> Result<Address, String> {
        let text = text.trim();
        let whole = if text.contains("://") { text.to_string() } else { format!("https://{text}") };
        let mut url = Url::parse(&whole).map_err(|_| messages::no_address())?;
        if url.scheme() != "https" {
            return Err(messages::not_https());
        }
        url.set_fragment(None);
        Address::try_from(String::from(on_github(&url).unwrap_or(url)))
    }

    pub fn site(&self) -> &str {
        self.0.host_str().unwrap_or_default()
    }

    fn beside(&self, file: &str) -> Url {
        let mut url = self.0.clone();
        if let Ok(mut path) = url.path_segments_mut() {
            path.pop().extend(file.split('/'));
        }
        url
    }

    pub(crate) fn manifest(&self, get: Get) -> Result<String, String> {
        let bytes = get(self.0.as_str(), MOST_MANIFEST)?.ok_or_else(messages::not_there)?;
        let text = String::from_utf8(bytes).map_err(|_| messages::not_a_plugin())?;
        if text.trim_start().starts_with('{') { Ok(text) } else { Err(messages::not_a_plugin()) }
    }

    pub(crate) fn code(&self, file: &str, get: Get) -> Result<Vec<u8>, String> {
        get(self.beside(file).as_str(), MOST_CODE)?.ok_or_else(|| messages::no_code(file))
    }
}

pub(crate) type Get<'a> = &'a dyn Fn(&str, u64) -> Result<Option<Vec<u8>>, String>;

fn on_github(url: &Url) -> Option<Url> {
    if !matches!(url.host_str(), Some("github.com" | "www.github.com")) {
        return None;
    }
    let path: Vec<&str> = url.path_segments()?.filter(|s| !s.is_empty()).collect();
    let (owner, repository) = (path.first()?, path.get(1)?.trim_end_matches(".git"));
    let raw = |rest: &[&str]| format!("https://raw.githubusercontent.com/{owner}/{repository}/{}/{FILE}", rest.join("/"));
    let release = |which: &str| format!("https://github.com/{owner}/{repository}/releases/{which}/{FILE}");
    let to = match &path[2..] {
        [] => raw(&["HEAD"]),
        ["tree", place @ ..] if !place.is_empty() => raw(place),
        ["blob" | "raw", place @ .., FILE] if !place.is_empty() => raw(place),
        ["releases"] | ["releases", "latest"] => release("latest/download"),
        ["releases", "tag", tag] => release(&format!("download/{tag}")),
        _ => return None,
    };
    Url::parse(&to).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_user_pastes() {
        let raw = "https://raw.githubusercontent.com/ana/trees";
        for (pasted, address) in [
            ("https://example.org/trees/plugin.json", "https://example.org/trees/plugin.json".to_string()),
            ("  example.org/trees/plugin.json\n", "https://example.org/trees/plugin.json".into()),
            ("https://example.org/plugin.json?v=2#top", "https://example.org/plugin.json?v=2".into()),
            ("https://github.com/ana/trees", format!("{raw}/HEAD/plugin.json")),
            ("github.com/ana/trees/", format!("{raw}/HEAD/plugin.json")),
            ("https://github.com/ana/trees.git", format!("{raw}/HEAD/plugin.json")),
            ("https://github.com/ana/trees/tree/main", format!("{raw}/main/plugin.json")),
            ("https://github.com/ana/trees/tree/main/plugins/row", format!("{raw}/main/plugins/row/plugin.json")),
            ("https://github.com/ana/trees/blob/main/row/plugin.json", format!("{raw}/main/row/plugin.json")),
            ("https://github.com/ana/trees/releases", "https://github.com/ana/trees/releases/latest/download/plugin.json".into()),
            ("https://github.com/ana/trees/releases/tag/v1.2", "https://github.com/ana/trees/releases/download/v1.2/plugin.json".into()),
            ("https://github.com/ana/trees/releases/download/v1.2/plugin.json", "https://github.com/ana/trees/releases/download/v1.2/plugin.json".into()),
        ] {
            let read = Address::parse(pasted).unwrap_or_else(|e| panic!("{pasted}: {e}"));
            assert_eq!(read.to_string(), address, "{pasted}");
            assert_eq!(serde_json::from_str::<Address>(&serde_json::to_string(&read).unwrap()).unwrap(), read);
        }
        for bad in ["", "trees", "http://example.org/plugin.json", "ftp://example.org/plugin.json", "file:///tmp/plugin.json", "https://example.org/", "https://example.org/plugin.js", "https://github.com/ana", "https://github.com/ana/trees/blob/main/README.md", "https://localhost/plugin.json", "https://127.0.0.1/plugin.json", "https://[::1]/plugin.json", "https://printer.local/plugin.json", "https://example.org:8443/plugin.json", "https://me@example.org/plugin.json"] {
            assert!(Address::parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn its_code_is_beside_it() {
        let a = Address::parse("https://example.org/a/plugin.json?v=2").unwrap();
        assert_eq!(a.beside("plugin.js").path(), "/a/plugin.js");
        assert_eq!(a.beside("out/the code.wasm").path(), "/a/out/the%20code.wasm");
        assert_eq!(a.beside("what?#.js").path(), "/a/what%3F%23.js");
    }
}
