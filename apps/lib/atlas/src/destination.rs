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
