use std::collections::BTreeSet;

use mapache_editor::config::Settings;
use mapache_editor::{ActionCall, Editor};
use mapache_validator::{issue_id, Scope, CHOOSE_TYPE};
use serde_json::json;

const TOWN: &str = r#"<osm version="0.6">
<bounds minlat="-1" minlon="-1" maxlat="1" maxlon="1"/>
<!-- Two roads that cross, one with an old tag and another way to park. -->
<node id="1" version="1" lat="0.0000" lon="-0.0010"/><node id="2" version="1" lat="0.0000" lon="0.0010"/>
<node id="3" version="1" lat="-0.0010" lon="0.0000"/><node id="4" version="1" lat="0.0010" lon="0.0000"/>
<way id="1" version="1"><nd ref="1"/><nd ref="2"/><tag k="highway" v="residential"/><tag k="parking:lane:right" v="parallel"/></way>
<way id="2" version="1"><nd ref="3"/><nd ref="4"/><tag k="highway" v="residential"/></way>
<node id="5" version="1" lat="0.0050" lon="0.0050"><tag k="tourism" v="artwork"/><tag k="artwork" v="statue"/></node>
<!-- Two lines that end at the same place, apart; one that ends just before another. -->
<node id="11" version="1" lat="0.0100" lon="0.0000"/><node id="12" version="1" lat="0.0100" lon="0.0010"/>
<node id="13" version="1" lat="0.0100" lon="0.0010"/><node id="14" version="1" lat="0.0110" lon="0.0020"/>
<way id="11" version="1"><nd ref="11"/><nd ref="12"/><tag k="highway" v="service"/></way>
<way id="12" version="1"><nd ref="13"/><nd ref="14"/><tag k="highway" v="service"/></way>
<node id="15" version="1" lat="0.0150" lon="0.0000"/><node id="16" version="1" lat="0.0150" lon="0.0020"/>
<node id="17" version="1" lat="0.01501" lon="0.0010"/><node id="18" version="1" lat="0.0160" lon="0.0010"/>
<way id="13" version="1"><nd ref="15"/><nd ref="16"/><tag k="highway" v="residential"/></way>
<way id="14" version="1" action="modify"><nd ref="17"/><nd ref="18"/><tag k="highway" v="residential"/></way>
<!-- A line with a deleted point, and one that is only a point. -->
<node id="21" version="1" lat="0.0200" lon="0.0000"/><node id="22" version="1" action="delete" lat="0.0200" lon="0.0010"/><node id="23" version="1" lat="0.0200" lon="0.0020"/>
<way id="21" version="1"><nd ref="21"/><nd ref="22"/><nd ref="23"/><tag k="highway" v="path"/></way>
<way id="22" version="1"><nd ref="21"/><tag k="highway" v="path"/></way>
<!-- A street that says its sidewalks are drawn apart, one that has it twice, and a crossing that ends just before the sidewalk. -->
<node id="31" version="1" lat="0.0300" lon="0.0000"/><node id="32" version="1" lat="0.0300" lon="0.0020"/>
<way id="31" version="1"><nd ref="31"/><nd ref="32"/><tag k="highway" v="residential"/><tag k="sidewalk:left" v="separate"/><tag k="sidewalk:right" v="no"/></way>
<node id="33" version="1" lat="0.0350" lon="0.0000"/><node id="34" version="1" lat="0.0350" lon="0.0010"/><node id="35" version="1" lat="0.0350" lon="0.0020"/>
<way id="33" version="1"><nd ref="33"/><nd ref="34"/><nd ref="35"/><tag k="highway" v="residential"/><tag k="sidewalk" v="both"/></way>
<node id="36" version="1" lat="0.03506" lon="0.0000"/><node id="37" version="1" lat="0.03506" lon="0.0020"/>
<way id="34" version="1"><nd ref="36"/><nd ref="37"/><tag k="highway" v="footway"/><tag k="footway" v="sidewalk"/></way>
<node id="38" version="1" lat="0.03505" lon="0.0010"/><node id="39" version="1" lat="0.0349" lon="0.0010"/>
<way id="35" version="1"><nd ref="38"/><nd ref="34"/><nd ref="39"/><tag k="highway" v="footway"/><tag k="footway" v="crossing"/></way>
<!-- A street whose sidewalk apart is a plain footway. -->
<node id="61" version="1" lat="0.0600" lon="0.0000"/><node id="62" version="1" lat="0.0600" lon="0.0020"/>
<way id="61" version="1"><nd ref="61"/><nd ref="62"/><tag k="highway" v="residential"/><tag k="sidewalk:left" v="separate"/><tag k="sidewalk:right" v="no"/></way>
<node id="63" version="1" lat="0.06005" lon="0.0001"/><node id="64" version="1" lat="0.06005" lon="0.0019"/>
<way id="62" version="1"><nd ref="63"/><nd ref="64"/><tag k="highway" v="footway"/></way>
<!-- A building with a part that leaves some of it out. -->
<node id="41" version="1" lat="0.0400" lon="0.0000"/><node id="42" version="1" lat="0.0400" lon="0.0002"/><node id="43" version="1" lat="0.0402" lon="0.0002"/><node id="44" version="1" lat="0.0402" lon="0.0000"/>
<node id="45" version="1" lat="0.0400" lon="0.0001"/><node id="46" version="1" lat="0.0402" lon="0.0001"/>
<way id="41" version="1"><nd ref="41"/><nd ref="45"/><nd ref="42"/><nd ref="43"/><nd ref="46"/><nd ref="44"/><nd ref="41"/><tag k="building" v="yes"/></way>
<way id="42" version="1"><nd ref="41"/><nd ref="45"/><nd ref="46"/><nd ref="44"/><nd ref="41"/><tag k="building:part" v="yes"/><tag k="building:levels" v="2"/></way>
<!-- A bus over three streets, in another order and with a wrong role; another with a hole; and a stop area with a stop twice. -->
<node id="51" version="1" lat="0.0500" lon="0.0000"/><node id="52" version="1" lat="0.0500" lon="0.0010"/><node id="53" version="1" lat="0.0500" lon="0.0020"/><node id="54" version="1" lat="0.0500" lon="0.0030"/>
<node id="55" version="1" lat="0.0500" lon="0.0005"><tag k="public_transport" v="stop_position"/><tag k="bus" v="yes"/><tag k="name" v="A"/></node>
<way id="51" version="1"><nd ref="51"/><nd ref="55"/><nd ref="52"/><tag k="highway" v="residential"/></way>
<way id="52" version="1"><nd ref="52"/><nd ref="53"/><tag k="highway" v="residential"/></way>
<way id="53" version="1"><nd ref="53"/><nd ref="54"/><tag k="highway" v="residential"/></way>
<relation id="51" version="1"><member type="way" ref="51" role=""/><member type="way" ref="53" role=""/><member type="way" ref="52" role=""/><member type="node" ref="55" role="platform"/><tag k="type" v="route"/><tag k="route" v="bus"/><tag k="ref" v="1"/><tag k="name" v="1"/><tag k="from" v="A"/><tag k="to" v="B"/></relation>
<relation id="52" version="1"><member type="node" ref="55" role="stop"/><member type="way" ref="51" role=""/><member type="way" ref="53" role=""/><tag k="type" v="route"/><tag k="route" v="bus"/><tag k="ref" v="2"/><tag k="name" v="2"/><tag k="public_transport:version" v="2"/></relation>
<relation id="53" version="1"><member type="node" ref="55" role="stop"/><member type="node" ref="55" role="stop"/><tag k="type" v="public_transport"/><tag k="public_transport" v="stop_area"/><tag k="name" v="A"/></relation>
</osm>"#;

fn town() -> Editor {
    let file = std::env::temp_dir().join(format!("mapache-fixes-{}.osm", std::process::id()));
    std::fs::write(&file, TOWN).unwrap();
    let mut e = Editor::new();
    mapache_modules::register(&mut e, &Settings::default(), |_| true);
    e.run_id("file.open", json!({ "path": file })).unwrap();
    e.run_id("selection.set", json!({ "ids": ["n5"] })).unwrap();
    e.validate(Scope::All);
    e
}

fn dump(e: &Editor) -> String {
    let mut out = Vec::new();
    mapache_io::osm_xml::write(&e.layer().unwrap().ds, &mut out).unwrap();
    String::from_utf8(out).unwrap()
}

#[test]
fn what_a_fix_shows_is_what_it_does() {
    let first = town();
    let as_it_was = dump(&first);
    let mut seen = BTreeSet::new();
    for issue in first.issues() {
        let Some(fix) = issue.fix.as_ref().filter(|f| f.action != CHOOSE_TYPE) else { continue };
        let what = format!("{} ({}) {}", issue.message, issue.detail, fix.action);
        let mut shown = town();
        let selected = shown.selection().to_vec();
        let (command, changes) = shown.preview_fix(&ActionCall::new(&*fix.action, fix.params.clone()), &issue.prims).expect(&what).expect(&what);
        assert_eq!((dump(&shown), shown.selection()), (as_it_was.clone(), &selected[..]), "{what}: only shown");
        assert!(!changes.is_empty(), "{what}: it says what");
        shown.commit(command, None);

        let mut made = town();
        let id = issue_id(&first.layer().unwrap().ds, issue);
        made.run_id("issue.fix", json!({ "id": id })).expect(&what);
        assert_eq!(dump(&made), dump(&shown), "{what}");
        assert_ne!(dump(&made), as_it_was, "{what}: it did something");
        seen.insert(fix.action.clone());
    }
    let kinds = ["edit.connect_node", "edit.set_tags", "relation.remove_members", "tool.building_fill_parts", "tool.connect_ends", "tool.delete", "tool.drop_deleted", "tool.join_crossings", "tool.lanes_set", "tool.merge_nodes", "tool.pt_create_master", "tool.pt_fill_gaps", "tool.pt_fix_roles", "tool.pt_sort_route", "tool.sidewalk_draw", "tool.sidewalk_set"];
    assert!(first.issues().iter().any(|i| i.fix.as_ref().is_some_and(|f| f.label == "Tag it as a sidewalk")), "a plain footway beside a street");
    let missing: Vec<&str> = kinds.into_iter().filter(|k| !seen.contains(*k)).collect();
    assert!(missing.is_empty(), "nothing in the town for {missing:?}, of {seen:?}");
}
