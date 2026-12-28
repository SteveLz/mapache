use std::fmt::Write;
use std::path::{Path, PathBuf};

use wit_parser::{Docs, Function, InterfaceId, Resolve, Type, TypeDefKind, WorldItem};

pub(crate) const EDITS: [(&str, &[&str]); 8] = [
    ("set-tag", &["id", "key", "value"]),
    ("add-node", &["id", "place", "tags"]),
    ("add-way", &["id", "nodes", "tags"]),
    ("add-relation", &["id", "members", "tags"]),
    ("move-node", &["id", "place"]),
    ("set-nodes", &["id", "nodes"]),
    ("set-members", &["id", "members"]),
    ("delete", &["id"]),
];

fn api() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins/api")
}

pub(crate) fn camel(name: &str) -> String {
    let mut words = name.split('-');
    let first = words.next().unwrap_or_default().to_string();
    words.fold(first, |all, w| all + &pascal(w))
}

fn pascal(name: &str) -> String {
    name.split('-').map(|w| w[..1].to_uppercase() + &w[1..]).collect()
}

struct Made<'a> {
    from: &'a Resolve,
    out: String,
}

impl Made<'_> {
    fn docs(&mut self, docs: &Docs, indent: &str) {
        let Some(text) = &docs.contents else { return };
        let lines: Vec<&str> = text.trim().lines().map(str::trim).collect();
        match lines[..] {
            [one] => writeln!(self.out, "{indent}/** {one} */").unwrap(),
            _ => {
                writeln!(self.out, "{indent}/**").unwrap();
                for l in lines {
                    writeln!(self.out, "{indent} * {l}").unwrap();
                }
                writeln!(self.out, "{indent} */").unwrap();
            }
        }
    }

    fn name(&self, t: &Type) -> String {
        let id = match t {
            Type::Id(id) => *id,
            Type::String => return "string".into(),
            Type::Bool => return "boolean".into(),
            Type::F64 | Type::U32 => return "number".into(),
            other => panic!("{other:?} isn't in the interface yet"),
        };
        let def = &self.from.types[id];
        if let Some(name) = &def.name {
            return format!("mapache.{}", pascal(name));
        }
        match &def.kind {
            TypeDefKind::List(t) => {
                let of = self.name(t);
                if of.contains(' ') { format!("({of})[]") } else { format!("{of}[]") }
            }
            TypeDefKind::Option(t) => format!("{} | undefined", self.name(t)),
            TypeDefKind::Tuple(t) => format!("[{}]", t.types.iter().map(|t| self.given(t)).collect::<Vec<_>>().join(", ")),
            TypeDefKind::Result(r) => self.name(r.ok.as_ref().unwrap()),
            other => panic!("{} isn't in the interface yet", other.as_str()),
        }
    }

    fn given(&self, t: &Type) -> String {
        self.optional(t).map_or_else(|| self.name(t), |t| format!("{} | null | undefined", self.name(&t)))
    }

    fn optional(&self, t: &Type) -> Option<Type> {
        match t {
            Type::Id(id) => match &self.from.types[*id].kind {
                TypeDefKind::Option(t) => Some(*t),
                _ => None,
            },
            _ => None,
        }
    }

    fn types(&mut self, interface: InterfaceId) {
        for (name, &id) in &self.from.interfaces[interface].types {
            let def = &self.from.types[id];
            if matches!(def.kind, TypeDefKind::Type(Type::Id(_))) {
                continue;
            }
            self.docs(&def.docs, "  ");
            let name = pascal(name);
            match &def.kind {
                TypeDefKind::Type(t) => writeln!(self.out, "  type {name} = {};", self.name(t)).unwrap(),
                TypeDefKind::Enum(e) => writeln!(self.out, "  type {name} = {};", e.cases.iter().map(|c| format!("\"{}\"", c.name)).collect::<Vec<_>>().join(" | ")).unwrap(),
                TypeDefKind::Record(r) => {
                    writeln!(self.out, "  interface {name} {{").unwrap();
                    for f in &r.fields {
                        self.docs(&f.docs, "    ");
                        let (optional, ty) = self.optional(&f.ty).map_or_else(|| ("", self.name(&f.ty)), |t| ("?", self.name(&t) + " | null"));
                        writeln!(self.out, "    {}{optional}: {ty};", camel(&f.name)).unwrap();
                    }
                    writeln!(self.out, "  }}").unwrap();
                }
                TypeDefKind::Variant(v) => {
                    writeln!(self.out, "  type {name} =").unwrap();
                    for (i, c) in v.cases.iter().enumerate() {
                        self.docs(&c.docs, "    ");
                        let end = if i + 1 == v.cases.len() { ";" } else { "" };
                        writeln!(self.out, "    | {{ tag: \"{}\"; val: {} }}{end}", c.name, self.name(c.ty.as_ref().unwrap())).unwrap();
                    }
                }
                other => panic!("{} isn't in the interface yet", other.as_str()),
            }
        }
    }

    fn functions(&mut self, interface: &str, id: InterfaceId) {
        self.docs(&self.from.interfaces[id].docs, "");
        writeln!(self.out, "declare const {interface}: {{").unwrap();
        for f in self.from.interfaces[id].functions.values() {
            self.docs(&f.docs, "  ");
            writeln!(self.out, "  {}({}): {};", camel(&f.name), self.params(f), f.result.as_ref().map_or("void".into(), |t| self.name(t))).unwrap();
        }
        writeln!(self.out, "}};\n").unwrap();
    }

    fn params(&self, f: &Function) -> String {
        let one = |p: &wit_parser::Param| format!("{}: {}", camel(&p.name), if p.name == "params" { "any".into() } else { self.name(&p.ty) });
        f.params.iter().map(one).collect::<Vec<_>>().join(", ")
    }

    fn edits(&mut self, types: InterfaceId) {
        let TypeDefKind::Variant(v) = &self.from.types[self.from.interfaces[types].types["edit"]].kind else { panic!() };
        self.out += "/** Edits, written shorter: `edit.setTag(way.id, \"lit\", \"yes\")`. */\ndeclare const edit: {\n";
        for c in &v.cases {
            let (_, names) = EDITS.iter().find(|(name, _)| *name == c.name).unwrap_or_else(|| panic!("{} has no short form: EDITS here, and engine.js", c.name));
            let types = match c.ty.as_ref().unwrap() {
                Type::Id(id) if matches!(self.from.types[*id].kind, TypeDefKind::Tuple(_)) => match &self.from.types[*id].kind {
                    TypeDefKind::Tuple(t) => t.types.clone(),
                    _ => unreachable!(),
                },
                one => vec![*one],
            };
            assert_eq!(types.len(), names.len(), "{}", c.name);
            let params = names.iter().zip(&types).map(|(name, t)| match *name {
                "tags" => "tags?: mapache.Tags".to_string(),
                _ => format!("{name}: {}", self.optional(t).map_or_else(|| self.name(t), |t| self.name(&t) + " | null")),
            });
            let params = params.collect::<Vec<_>>().join(", ");
            self.docs(&c.docs, "  ");
            writeln!(self.out, "  {}({params}): mapache.Edit;", camel(&c.name)).unwrap();
        }
        self.out += "};\n\n";
    }
}

fn made() -> String {
    let mut from = Resolve::default();
    let (package, _) = from.push_dir(api()).unwrap();
    let version = from.packages[package].name.version.clone().unwrap();
    let interface = |name: &str| from.packages[package].interfaces[name];
    let mut made = Made { from: &from, out: String::new() };
    writeln!(
        made.out,
        "// What a plugin.js is given and answers, for your editor to say as you write:\n// put it beside plugin.js, with jsconfig.json. Made from plugin.wit {}.{}.\n\ndeclare namespace mapache {{",
        version.major, version.minor
    )
    .unwrap();
    for name in ["types", "host", "geometry"] {
        made.types(interface(name));
    }
    made.out += "  /** An object, `{ highway: \"service\" }`, or a list as an object of the map has it. */\n  type Tags = { [key: string]: string } | mapache.Tag[];\n";
    for (world, name) in [("tool-plugin", "run"), ("check-plugin", "check"), ("action-plugin", "act"), ("review-plugin", "review")] {
        let world = &from.worlds[from.packages[package].worlds[world]];
        let f = world.exports.values().find_map(|e| match e {
            WorldItem::Function(f) if f.name == name => Some(f),
            _ => None,
        });
        let f = f.unwrap();
        made.docs(&f.docs, "  ");
        let line = format!("  type {} = ({}) => {};", pascal(name), made.params(f), made.name(f.result.as_ref().unwrap()));
        writeln!(made.out, "{line}").unwrap();
    }
    made.out += "}\n\n";
    for name in ["host", "geometry", "net"] {
        made.functions(name, interface(name));
    }
    made.edits(interface("types"));
    made.out += "/** Its lines go to the plugin's log. */\ndeclare const console: { [level in \"log\" | \"info\" | \"debug\" | \"warn\" | \"error\"]: (...values: any[]) => void };\n";
    made.out
}

#[test]
fn an_editor_is_told_what_the_interface_says() {
    let (file, made) = (api().join("mapache.d.ts"), made());
    if std::env::var_os("MAPACHE_UPDATE_DTS").is_some() {
        std::fs::write(&file, made).unwrap();
        return;
    }
    let written = std::fs::read_to_string(&file).unwrap_or_default().replace("\r\n", "\n");
    assert!(written == made, "plugins/api/mapache.d.ts isn't what the interface says: MAPACHE_UPDATE_DTS=1 cargo test -p mapache-plugins dts");
}
