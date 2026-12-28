use std::collections::HashMap;

use eframe::egui::{self, Rect, TextureHandle};
use mapache_core::query::Query;
use mapache_core::{DataSet, NodeIdx, Prim};
use rustc_hash::FxHashMap;

const ATLAS: &[u8] = include_bytes!("../assets/poi/poi-icons.png");
const INDEX: &str = include_str!("../assets/poi/poi-icons.txt");
const CELL: f32 = 32.0;
const COLS: usize = 32;

pub const GROUPS: &[(&str, &str, &str)] = &[
    ("food", "Food and drink", "utensils"),
    ("shop", "Shops", "shopping-cart"),
    ("transport", "Transport", "bus"),
    ("leisure", "Leisure and tourism", "trees"),
    ("services", "Services and health", "briefcase"),
    ("other", "Other", "circle-dot"),
];

pub fn group_of(ds: &DataSet, p: Prim) -> u8 {
    let t = |k| ds.tag(p, k);
    let food = matches!(t("amenity"), Some("restaurant" | "cafe" | "fast_food" | "bar" | "pub" | "ice_cream" | "food_court" | "biergarten"));
    let transport = t("public_transport").is_some()
        || t("railway").is_some()
        || t("aeroway").is_some()
        || matches!(t("highway"), Some("bus_stop" | "traffic_signals" | "crossing" | "stop" | "give_way" | "street_lamp" | "speed_camera"))
        || matches!(t("amenity"), Some("parking" | "parking_entrance" | "fuel" | "bicycle_parking" | "bicycle_rental" | "charging_station" | "bus_station" | "taxi" | "ferry_terminal" | "car_rental" | "motorcycle_parking"));

    if food {
        0
    } else if t("shop").is_some() {
        1
    } else if transport {
        2
    } else if t("tourism").is_some() || t("leisure").is_some() || t("historic").is_some() || t("sport").is_some() {
        3
    } else if t("amenity").is_some() || t("healthcare").is_some() || t("office").is_some() || t("craft").is_some() || t("emergency").is_some() {
        4
    } else {
        5
    }
}

pub fn atlas(ctx: &egui::Context) -> &'static Atlas {
    static ATLAS_ONCE: std::sync::OnceLock<Atlas> = std::sync::OnceLock::new();
    ATLAS_ONCE.get_or_init(|| Atlas::load(ctx))
}

pub struct Atlas {
    pub tex: TextureHandle,
    index: HashMap<String, u16>,
    size: egui::Vec2,
}

impl Atlas {
    pub fn load(ctx: &egui::Context) -> Atlas {
        let img = image::load_from_memory(ATLAS).map(|i| i.to_rgba8()).unwrap_or_default();
        let size = egui::vec2(img.width() as f32, img.height() as f32);
        let color = crate::pictures::color_image(&img);
        let tex = ctx.load_texture("poi-icons", color, egui::TextureOptions::LINEAR);
        let index = INDEX.lines().filter(|l| !l.starts_with('#') && !l.is_empty()).enumerate().map(|(i, n)| (n.to_string(), i as u16)).collect();
        Atlas { tex, index, size }
    }

    pub fn find(&self, name: &str) -> Option<u16> {
        self.index.get(name).copied()
    }

    pub fn uv(&self, i: u16) -> Rect {
        let (c, r) = (i as usize % COLS, i as usize / COLS);
        let min = egui::pos2(c as f32 * CELL / self.size.x, r as f32 * CELL / self.size.y);
        Rect::from_min_size(min, egui::vec2(CELL / self.size.x, CELL / self.size.y))
    }

    pub fn image(&self, name: &str, side: f32, ink: egui::Color32) -> Option<egui::Image<'static>> {
        let i = self.find(name)?;
        Some(egui::Image::new((self.tex.id(), egui::Vec2::splat(side))).uv(self.uv(i)).tint(ink))
    }

    pub fn names(&self) -> Vec<&str> {
        let mut v: Vec<(&str, u16)> = self.index.iter().map(|(k, v)| (k.as_str(), *v)).collect();
        v.sort_by_key(|x| x.1);
        v.into_iter().map(|x| x.0).collect()
    }
}

#[derive(Clone, Default)]
pub struct PoiView {
    pub on: bool,
    pub hidden: Vec<String>,
    pub rules: Vec<(Query, String)>,
    pub version: u64,
}

pub type PoiLook = ((Option<u16>, bool), u8);

#[derive(Default)]
pub struct PoiCache {
    key: (u64, u64, u64),
    map: FxHashMap<NodeIdx, PoiLook>,
}

impl PoiCache {
    pub fn get(&mut self, key: (u64, u64, u64), n: NodeIdx, f: impl FnOnce() -> PoiLook) -> PoiLook {
        if self.key != key {
            self.key = key;
            self.map.clear();
        }
        *self.map.entry(n).or_insert_with(f)
    }
}

pub fn icon_for(ds: &DataSet, p: Prim, view: &PoiView, presets: &mapache_presets::PresetIndex, atlas: &Atlas) -> (Option<u16>, bool) {
    for (q, icon) in &view.rules {
        if q.matches(ds, p) {
            return (atlas.find(icon), true);
        }
    }
    let icon = presets.match_prim(ds, p).and_then(|r| presets.get(r).icon.as_deref().and_then(|i| atlas.find(i)));
    (icon, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOT_IN_ONE_COLOUR: [&str; 3] = ["iD-boundary", "iD-multipolygon", "iD-route-detour"];

    #[test]
    fn the_atlas_has_the_icons_that_are_named() {
        let names: Vec<&str> = INDEX.lines().filter(|l| !l.starts_with('#') && !l.is_empty()).collect();
        let rows = image::load_from_memory(ATLAS).unwrap().height() as usize / CELL as usize;
        assert!(names.len() <= rows * COLS && names.len() > (rows - 1) * COLS, "{} names in {rows} rows", names.len());
        let packs = mapache_packs::manage::bundled_presets("en");
        let pack = packs.iter().find(|p| p.fields.contains_key("design_power_tower")).unwrap();
        let of_presets = pack.presets.iter().filter_map(|p| p.icon.as_deref()).filter(|i| !NOT_IN_ONE_COLOUR.contains(i));
        let of_options: Vec<&str> = pack.fields.values().flat_map(|f| f.option_icons.values()).map(String::as_str).collect();
        assert!(of_options.contains(&"roentgen-power_tower_delta") && of_options.contains(&"iD-crossing_markings-zebra"));
        let missing: Vec<&str> = of_presets.chain(of_options).filter(|i| !names.contains(i)).collect();
        assert!(missing.is_empty(), "{missing:?}");
    }
}
