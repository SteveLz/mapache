pub(crate) fn is_odd(c: char) -> bool {
    c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{2028}' | '\u{2029}')
}

pub(crate) fn clean(text: &str, most: usize) -> String {
    text.chars().take(most).map(|c| if is_odd(c) { ' ' } else { c }).collect()
}

pub(crate) fn clean_lines(text: &str, most: usize) -> String {
    text.chars().take(most).map(|c| if is_odd(c) && c != '\n' { ' ' } else { c }).collect()
}

pub fn slow_search(plugin: &str) -> String {
    format!("A search of the plugin {plugin} took too long, so it was stopped")
}

pub fn no_preview() -> String {
    "No preview: this tool takes a while. Click it to run it".into()
}

pub fn too_much() -> String {
    "There is too much here to compare with your data. Zoom in and ask again".into()
}

pub fn too_long(plugin: &str, seconds: u64) -> String {
    format!("The plugin {plugin} took longer than {seconds} s, so it was stopped")
}

pub fn failed(plugin: &str, why: &str) -> String {
    format!("The plugin {plugin} failed ({why})")
}

pub fn off(plugin: &str) -> String {
    format!("The plugin {plugin} failed at this several times in a row, so it doesn't do it any more. Turn it on again in Settings → Plugins")
}

pub fn cant_be_made(plugin: &str, why: &str) -> String {
    format!("The plugin {plugin} proposed an edit that can't be made ({why})")
}

pub fn changed() -> String {
    "Its files changed since you added it, so it isn't run. Add it again if the change is yours".into()
}

pub fn no_code(file: &str) -> String {
    format!("Its file {file} isn't there. A plugin that has to be built needs that first: ask its author for it built")
}

pub fn no_address() -> String {
    "That isn't the address of a plugin. Paste that of its plugin.json, or its page on GitHub".into()
}

pub fn not_https() -> String {
    "Only addresses that start with https:// can be used".into()
}

pub fn not_there() -> String {
    "There is no plugin.json at that address".into()
}

pub fn not_a_plugin() -> String {
    "What is at that address isn't a plugin.json".into()
}

pub fn too_large(megabytes: u64) -> String {
    format!("What is at that address is too large for a plugin (over {megabytes} MB)")
}

pub fn no_answer(site: &str, why: &str) -> String {
    format!("{site} didn't answer ({why})")
}

pub fn refused(site: &str, status: u16) -> String {
    format!("{site} refused the request (error {status})")
}

pub fn more_sites(sites: &str) -> String {
    format!("It now asks to connect to {sites}. Add it again if you agree")
}

pub fn being_tried() -> String {
    "Another copy of it is being tried, from the folder in MAPACHE_PLUGIN".into()
}

pub fn other_plugin(id: &str) -> String {
    format!("Its folder now has another plugin ({id})")
}

pub fn another_there(id: &str) -> String {
    format!("There is another plugin at its address now ({id})")
}

pub fn list_unreadable(why: &str) -> String {
    format!("The list of your plugins can't be read, so none is run. Add them again ({why})")
}
