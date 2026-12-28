use mapache_plugin::geometry as g;
use mapache_plugin::{Area, Edit, Finding, Fix, Issue, Member, Object, Outcome, Place, Plugin, Reviewed, Severity, Tag, host, net, read_params};

#[derive(serde::Deserialize)]
struct Params {
    metres: f64,
    many: Option<u32>,
    lit: bool,
    called: String,
    side: String,
}

struct All;
mapache_plugin::plugin!(All);

fn yes(is: bool) -> &'static str {
    if is { "yes" } else { "no" }
}

impl Plugin for All {
    fn run(tool: &str, selection: &[String], params: &str) -> Result<Outcome, String> {
        let p: Params = read_params(params)?;
        let way = host::get(selection).pop().ok_or("no way")?;
        let line = way.line().ok_or("not whole")?;
        let start = line[0];
        let benches = host::find("amenity=bench", start, 500.0, 5)?;
        let colours = host::values("amenity=bench", &["colour".to_string()], start, 500.0)?;
        let bench = host::get(&benches[..1]).pop().ok_or("no bench")?;
        let at = bench.places[0].ok_or("nowhere")?;
        let ring = [Place { lat: -0.001, lon: 0.0004 }, Place { lat: 0.001, lon: 0.0004 }, Place { lat: 0.001, lon: 0.0015 }, Place { lat: -0.001, lon: 0.0015 }];
        let foot = g::nearest(&line, at).ok_or("no foot")?;
        let crossings = g::crossings(&line, &ring);
        let far = g::towards(start, 90.0, p.metres).ok_or("no place")?;
        let along = g::along(&line, p.metres).ok_or("no place")?;
        let side = g::offset(&line, p.metres);
        let message = format!(
            "{tool} {} {} {} {} {} | {} {} {} {} {} | {:.0} {:.0} {} {:.0} {:.0} {:.0} {:.0} {:.0} {} {} {} {:.0}",
            p.metres,
            p.many.map_or("auto".to_string(), |n| n.to_string()),
            yes(p.lit),
            p.called,
            p.side,
            host::language(),
            benches.join(","),
            colours.join(","),
            host::parents(&way.id).join(",") + &host::parents(&way.nodes[0]).join(","),
            yes(host::loaded(start, 100.0)).to_string() + yes(way.edited) + yes(way.incomplete),
            g::length(&line),
            g::area(&ring) / 100.0,
            yes(g::inside(&ring, at)).to_string() + yes(g::inside(&ring, start)),
            g::bearing(start, line[1]),
            g::distance(start, far),
            g::distance(start, along),
            foot.metres,
            foot.along,
            foot.piece,
            crossings.len(),
            crossings[1].piece_a.to_string() + &crossings[1].piece_b.to_string(),
            g::distance(start, side[0]),
        );
        host::log(host::Level::Info, "ran");
        let id = |s: &str| s.to_string();
        Ok(Outcome {
            edits: vec![
                Edit::SetTag((way.id.clone(), id("name"), Some(p.called))),
                Edit::SetTag((way.id.clone(), id("note"), None)),
                Edit::AddNode((id("new:corner"), Place { lat: 0.001, lon: 0.0 }, vec![Tag::new("entrance", "yes")])),
                Edit::AddWay((id("new:house"), vec![way.nodes[0].clone(), way.nodes[1].clone(), id("new:corner"), way.nodes[0].clone()], vec![Tag::new("building", "yes")])),
                Edit::AddRelation((id("new:site"), vec![Member { id: id("new:house"), role: id("house") }], vec![Tag::new("type", "site")])),
                Edit::MoveNode((benches[0].clone(), Place { lat: 0.0002, lon: 0.0005 })),
                Edit::SetNodes((way.id.clone(), way.nodes[..2].to_vec())),
                Edit::SetMembers((id("r1"), vec![Member { id: way.id.clone(), role: id("b") }])),
                Edit::Delete(benches[1].clone()),
            ],
            select: vec![id("new:site")],
            message: Some(message),
        })
    }

    fn check(check: &str, objects: &[Object]) -> Result<Vec<Issue>, String> {
        let issue = |o: &Object| {
            let at = o.places[0]?;
            Some(Issue {
                severity: Severity::Warning,
                detail: format!("{check} {} {}", o.tag("colour")?, host::find("highway", at, 100.0, 1).ok()?.join(",")),
                ids: vec![o.id.clone()],
                key: Some("colour".into()),
                fix: Some(Fix { label: "Blue".into(), edits: vec![Edit::SetTag((o.id.clone(), "colour".into(), Some("blue".into())))] }),
                at: Some(at),
            })
        };
        Ok(objects.iter().filter_map(issue).collect())
    }

    fn act(action: &str, area: Area, params: &str) -> Result<Vec<Finding>, String> {
        let said = net::fetch(&format!("https://example.org/{action}?{},{},{},{}", area.south, area.west, area.north, area.east))?;
        Ok(vec![Finding {
            title: said,
            detail: params.into(),
            severity: Severity::Info,
            ids: vec!["w1".into()],
            at: Some(Place { lat: area.south, lon: area.west }),
            link: Some("https://example.org/page".into()),
            data: Some("blue".into()),
        }])
    }

    fn review(action: &str, area: Area, findings: &[Finding], params: &str) -> Result<Vec<Reviewed>, String> {
        let f = &findings[0];
        let way = host::get(&f.ids).pop().ok_or("no way")?;
        let place = way.places[0].ok_or("nowhere")?;
        let bench = host::find("amenity=bench", place, 100.0, 1)?;
        Ok(vec![Reviewed {
            title: Some(format!("{action}: {}", f.title)),
            detail: Some(format!("{} {} {params}", f.data.clone().ok_or("no data")?, area.south)),
            severity: Some(Severity::Warning),
            ids: Some(bench.clone()),
            at: Some(place),
            fix: Some(Fix { label: "Blue".into(), edits: vec![Edit::SetTag((bench[0].clone(), "colour".into(), f.data.clone()))] }),
            ..Reviewed::stands(0)
        }])
    }
}
