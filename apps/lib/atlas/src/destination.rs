//! One-shot destination passed between the two image apps. No GNSS fix is persisted.
use super::world::Place;
use std::{fs, io};
use violet::location::Point;

const TARGET: &str = "/tmp/.faceplate-target";

fn encode(place: &Place) -> String {
    format!(
        "{}\n{}\n{}\n{}",
        place.point.lat,
        place.point.lon,
        place.kind.replace('\n', " "),
        place.name.replace('\n', " ")
    )
}

fn decode(data: &str) -> Option<Place> {
    if data.len() > 8192 {
        return None;
    }
    let mut fields = data.splitn(4, '\n');
    let lat = fields.next()?.parse().ok()?;
    let lon = fields.next()?.parse().ok()?;
    if !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lon) {
        return None;
    }
    Some(Place {
        point: Point { lat, lon },
        kind: fields.next()?.into(),
        name: fields.next()?.into(),
    })
}

pub fn open(place: &Place) -> io::Result<()> {
    let pending = format!("{TARGET}.next");
    fs::write(&pending, encode(place))?;
    fs::rename(&pending, TARGET)?;
    if violet::faceplate::request_open("compass").is_err() {
        let _ = fs::remove_file(TARGET);
        return Err(io::Error::other("Couldn’t open Compass"));
    }
    Ok(())
}

pub fn take() -> Option<Place> {
    let data = fs::read_to_string(TARGET).ok()?;
    fs::remove_file(TARGET).ok()?;
    decode(&data)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn transfers_a_mapped_place_and_rejects_invalid_coordinates() {
        let place = Place {
            point: Point {
                lat: 50.18,
                lon: 8.51,
            },
            name: "Spring\nHöhe".into(),
            kind: "spring".into(),
        };
        let copy = decode(&encode(&place)).unwrap();
        assert_eq!(
            (copy.point, copy.kind.as_str(), copy.name.as_str()),
            (place.point, "spring", "Spring Höhe")
        );
        assert!(decode("NaN\n0\nspring\nA").is_none());
        assert!(decode("50\n181\nspring\nA").is_none());
    }
}

// A user may deliberately share a small snapshot with Compass. It gets no
// access to Maps' cache, location history or network capability.
const SAVED: &str = "/data/atlas-places";

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs()
}

pub fn share(places: impl Iterator<Item = Place>) -> io::Result<usize> {
    let list: Vec<_> = places.filter(|p| matches!(p.layer(), 1 | super::world::PLACE) && !p.settlement())
        .take(256).map(|p| encode(&p)).collect();
    if list.is_empty() { return Ok(0); }
    let bytes = serde_json::to_vec(&(now(), &list))?;
    let pending = "/data/maps.share";
    fs::write(pending, bytes)?;
    fs::rename(pending, SAVED)?;
    Ok(list.len())
}

pub fn clear_shared() -> bool {
    [SAVED, "/data/maps.share"].iter().all(|p| match fs::remove_file(p) {
        Ok(()) => true,
        Err(e) => e.kind() == io::ErrorKind::NotFound,
    })
}

pub fn shared(fix: Point) -> Vec<Place> {
    use std::io::Read;
    let Ok(f) = fs::File::open(SAVED) else { return vec![] };
    let mut bytes = vec![];
    if f.take(65537).read_to_end(&mut bytes).is_err() || bytes.len() > 65536 { return vec![]; }
    snapshot(&bytes, fix, now())
}

fn snapshot(bytes: &[u8], fix: Point, now: u64) -> Vec<Place> {
    let Ok((time, places)) = serde_json::from_slice::<(u64, Vec<String>)>(bytes) else { return vec![] };
    if time > now || now - time >= 7 * 86400 { return vec![]; }
    places.iter().take(256).filter_map(|s| decode(s))
        .filter(|p| super::world::distance(fix, p.point) < 10000.).collect()
}

#[test]
fn compass_snapshot_is_local_and_expires() {
    let fix = Point {lat:52.37308,lon:4.89255};
    let bytes = serde_json::to_vec(&(100, ["52.373\n4.892\ndrinking_water\nTap", "52.52\n13.405\nstation\nBerlin", "bad"])).unwrap();
    let places = snapshot(&bytes, fix, 110);
    assert_eq!(places.len(), 1);
    assert!(super::compass::marks(&places, fix)[0].water);
    assert!(snapshot(&bytes, fix, 100 + 7 * 86400).is_empty());
}
