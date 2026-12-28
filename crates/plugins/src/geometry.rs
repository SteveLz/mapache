use mapache_core::{geodesy, plane, LatLon};

use crate::runtime::geometry::{Crossing, Foot, Host};
use crate::runtime::{Place, State, MOST_FOUND};

const MITRE: f64 = 4.0;
const SAME: f64 = 0.001;

fn on_earth(p: Place) -> Option<LatLon> {
    LatLon::checked(p.lat, p.lon)
}

fn line(places: Vec<Place>) -> Option<Vec<LatLon>> {
    places.into_iter().map(on_earth).collect()
}

fn place((lat, lon): (f64, f64)) -> Place {
    Place { lat, lon }
}

impl State {
    fn flattened(&self, about: LatLon, line: &[LatLon]) -> wasmtime::Result<Vec<plane::P>> {
        let flat = geodesy::Plane::new(about);
        line.iter().map(|&p| self.on_time().map(|()| flat.to_plane(p))).collect()
    }
}

impl Host for State {
    fn distance(&mut self, a: Place, b: Place) -> wasmtime::Result<f64> {
        Ok(on_earth(a).zip(on_earth(b)).map_or(f64::NAN, |(a, b)| geodesy::distance(a, b)))
    }

    fn length(&mut self, places: Vec<Place>) -> wasmtime::Result<f64> {
        let Some(line) = line(places) else { return Ok(f64::NAN) };
        line.windows(2).try_fold(0.0, |sum, s| self.on_time().map(|()| sum + geodesy::distance(s[0], s[1])))
    }

    fn area(&mut self, ring: Vec<Place>) -> wasmtime::Result<f64> {
        let Some(ring) = line(ring) else { return Ok(f64::NAN) };
        if ring.len() < 3 {
            return Ok(0.0);
        }
        let (_, area) = geodesy::ring_perimeter_area(ring.into_iter().take_while(|_| !self.is_over()));
        self.on_time().map(|()| area)
    }

    fn inside(&mut self, ring: Vec<Place>, at: Place) -> wasmtime::Result<bool> {
        let (Some(ring), Some(at)) = (line(ring), on_earth(at)) else { return Ok(false) };
        Ok(plane::ring_contains(&self.flattened(at, &ring)?, [0.0, 0.0]))
    }

    fn bearing(&mut self, a: Place, b: Place) -> wasmtime::Result<f64> {
        Ok(on_earth(a).zip(on_earth(b)).map_or(f64::NAN, |(a, b)| geodesy::bearing(a, b)))
    }

    fn towards(&mut self, from: Place, bearing: f64, metres: f64) -> wasmtime::Result<Option<Place>> {
        let fine = bearing.is_finite() && metres.is_finite();
        Ok(on_earth(from).filter(|_| fine).map(|p| place(geodesy::direct_deg((p.lat(), p.lon()), bearing, metres))))
    }

    fn along(&mut self, places: Vec<Place>, metres: f64) -> wasmtime::Result<Option<Place>> {
        let Some(line) = line(places) else { return Ok(None) };
        let mut left = metres.max(0.0);
        for s in line.windows(2) {
            self.on_time()?;
            let (length, azimuth) = geodesy::inverse(s[0], s[1]);
            if left < length {
                return Ok(Some(place(geodesy::direct_deg((s[0].lat(), s[0].lon()), azimuth, left))));
            }
            left -= length;
        }
        Ok(line.last().map(|p| place((p.lat(), p.lon()))))
    }

    fn nearest(&mut self, places: Vec<Place>, to: Place) -> wasmtime::Result<Option<Foot>> {
        let (Some(line), Some(to)) = (line(places), on_earth(to)) else { return Ok(None) };
        let flat = self.flattened(to, &line)?;
        let Some(on) = plane::nearest_on_line(&flat, [0.0, 0.0]) else { return Ok(None) };
        let at = geodesy::Plane::new(to).to_deg(on.at);
        let before = self.length(line[..=on.seg].iter().map(|p| place((p.lat(), p.lon()))).collect())?;
        let from = line[on.seg];
        Ok(Some(Foot { at: place(at), metres: on.dist, along: before + geodesy::distance_deg((from.lat(), from.lon()), at), piece: on.seg as u32 }))
    }

    fn crossings(&mut self, a: Vec<Place>, b: Vec<Place>) -> wasmtime::Result<Vec<Crossing>> {
        const END: f64 = 1e-9;
        let (Some(a), Some(b)) = (line(a), line(b)) else { return Ok(Vec::new()) };
        let Some(&about) = a.first() else { return Ok(Vec::new()) };
        let flat = geodesy::Plane::new(about);
        let (a, b) = (self.flattened(about, &a)?, self.flattened(about, &b)?);
        let near = |p: plane::P, q: plane::P| plane::len(plane::sub(p, q)) < SAME;
        let mut out: Vec<Crossing> = Vec::new();
        let mut ends: Option<[plane::P; 2]> = None;
        for (i, s) in a.windows(2).enumerate() {
            let mut here: Vec<(f64, usize)> = Vec::new();
            for (j, o) in b.windows(2).enumerate() {
                if j % 256 == 0 {
                    self.on_time()?;
                }
                let on = |t: f64| (-END..=1.0 + END).contains(&t);
                if let Some((t, u)) = plane::line_crossing(s[0], s[1], o[0], o[1])
                    && on(t)
                    && on(u)
                {
                    here.push((t, j));
                }
            }
            here.sort_by(|x, y| x.0.total_cmp(&y.0));
            for (t, j) in here {
                let at = plane::along(s[0], s[1], t);
                let back = i + 2 == a.len() && t > 1.0 - END;
                if ends.is_some_and(|[first, last]| near(at, last) || (back && near(at, first))) {
                    continue;
                }
                ends = Some([ends.map_or(at, |[first, _]| first), at]);
                out.push(Crossing { at: place(flat.to_deg(at)), piece_a: i as u32, piece_b: j as u32 });
                if out.len() == MOST_FOUND {
                    return Ok(out);
                }
            }
        }
        Ok(out)
    }

    fn offset(&mut self, places: Vec<Place>, metres: f64) -> wasmtime::Result<Vec<Place>> {
        let Some(line) = line(places).filter(|_| metres.is_finite()) else { return Ok(Vec::new()) };
        let Some(&about) = line.first() else { return Ok(Vec::new()) };
        let closed = line.len() > 3 && line.first() == line.last();
        let mut flat = self.flattened(about, &line)?;
        if closed {
            flat.pop();
        }
        let back = geodesy::Plane::new(about);
        let mut out = plane::offset(&flat, -metres, closed, MITRE).into_iter().map(|p| self.on_time().map(|()| place(back.to_deg(p)))).collect::<wasmtime::Result<Vec<Place>>>()?;
        if closed {
            out.extend(out.first().copied());
        }
        Ok(out)
    }
}
