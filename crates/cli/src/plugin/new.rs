use std::path::Path;

use mapache_plugins::Manifest;

macro_rules! file {
    ($name:literal, $from:literal) => {
        ($name, include_str!(concat!("../../../../plugins/", $from)))
    };
}

const BOTH: [(&str, &str); 4] = [
    file!("plugin.json", "templates/plugin.json"),
    file!("tests/street.osm", "templates/tests/street.osm"),
    file!("tests/lamp.json", "templates/tests/lamp.json"),
    file!("tests/spaces.json", "templates/tests/spaces.json"),
];
const JAVASCRIPT: [(&str, &str); 3] = [
    file!("plugin.js", "templates/javascript/plugin.js"),
    file!("jsconfig.json", "templates/javascript/jsconfig.json"),
    file!("mapache.d.ts", "api/mapache.d.ts"),
];
const RUST: [(&str, &str); 7] = [
    file!("Cargo.toml", "templates/rust/Cargo.toml"),
    file!("src/lib.rs", "templates/rust/src/lib.rs"),
    file!(".gitignore", "templates/rust/gitignore"),
    file!("mapache/LICENSE", "LICENSE"),
    file!("mapache/api/plugin.wit", "api/plugin.wit"),
    file!("mapache/sdk/Cargo.toml", "sdk/Cargo.toml"),
    file!("mapache/sdk/src/lib.rs", "sdk/src/lib.rs"),
];

pub fn create(folder: &Path, rust: bool) -> Result<(), String> {
    let id = folder.file_name().and_then(|n| n.to_str()).ok_or("the folder needs a name: it is the plugin's id")?;
    let mut name = id.replace('-', " ");
    if let Some(first) = name.get_mut(..1) {
        first.make_ascii_uppercase();
    }
    let code = if rust { format!("target/wasm32-unknown-unknown/release/{}.wasm", id.replace('-', "_")) } else { "plugin.js".into() };
    let files: Vec<(&str, String)> = BOTH
        .iter()
        .chain(if rust { &RUST[..] } else { &JAVASCRIPT[..] })
        .map(|(path, text)| (*path, text.replace("{{id}}", id).replace("{{name}}", &name).replace("{{file}}", &code)))
        .collect();
    Manifest::parse(&files[0].1)?;
    if folder.read_dir().is_ok_and(|mut d| d.next().is_some()) {
        return Err(format!("{} has something in it already", folder.display()));
    }
    for (path, text) in files {
        let path = folder.join(path);
        let write = || {
            std::fs::create_dir_all(path.parent().unwrap_or(folder))?;
            std::fs::write(&path, text)
        };
        write().map_err(|e| format!("{}: {e}", path.display()))?;
    }
    println!("Made {}, with a tool, a check and a test of each. Next:", folder.display());
    if rust {
        println!("  cd \"{}\"", folder.display());
        println!("  cargo build --release --target wasm32-unknown-unknown");
    }
    println!("  mapache-cli plugin test \"{}\"", if rust { ".".into() } else { folder.display().to_string() });
    println!("Then put your name, what it does and its licence in plugin.json, and add the folder in Mapache: Settings > Plugins.");
    Ok(())
}
