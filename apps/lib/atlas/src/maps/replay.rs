//! Deterministic host replay. No network, tile worker or frame limiter.
//! Time vector painting and overlays independently with the same camera.
use super::*;
use crate::flight::Flight;
use std::time::Duration;

fn poses(start: Instant) -> Vec<(&'static str, Camera)> {
    let end = Camera {
        x: 0.,
        y: 0.,
        z: camera::FIRST,
    };
    let from = Camera {
        x: 3000.,
        z: camera::NEAREST,
        ..end
    };
    let mut result = Vec::new();
    for i in 0..=60 {
        result.push((
            "pan",
            Camera {
                x: from.x * i as f64 / 60.,
                ..end
            },
        ));
    }
    for i in 0..=60 {
        let z = end.z * (from.z / end.z).powf(i as f64 / 60.);
        result.push(("zoom", Camera { z, ..from }));
    }
    let flight = Flight::new(from, end, start).unwrap();
    for i in 0.. {
        let cam = flight.sample(start + Duration::from_secs_f64(i as f64 / 60.));
        result.push(("flight", cam.unwrap_or(end)));
        if cam.is_none() {
            break;
        }
    }
    result
}

#[test]
fn replay_returns_from_three_km_at_street_zoom() {
    let start = Instant::now();
    let route = poses(start);
    assert_eq!(route, poses(start + Duration::from_secs(8)));
    assert_eq!(route[60].1.x, 3000.);
    assert!((route[122].1.z - camera::NEAREST).abs() < 1e-12);
    assert_eq!(route[0].1, route.last().unwrap().1);
}

#[test]
#[ignore = "release host benchmark, fixed Berlin fixture"]
fn atlas_replay() {
    let _look = crate::worn();
    let home = Point {
        lat: 52.52,
        lon: 13.405,
    };
    let source = Atlas::open(Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/maps/berlin.vmap"
    )))
    .unwrap();
    let mut maps = Maps::with(Vec::new());
    maps.place(source.places(home, REGION).unwrap(), home);
    maps.fix = Some(home);
    maps.loaded = Some((0., 0., 20000.));
    maps.ground = Arc::new(Ground::of(&source.around(home, 10000.).unwrap(), home));
    let tones = Tones::drawn(STYLES[maps.style].sheet.as_ref());
    let mut canvas = Canvas::new(device::W, device::H);
    canvas.set_clip(fp::bounds(0., TOP, WIDTH, HEIGHT));
    let start = Instant::now();
    let mut path = poses(start);
    // The eastern end of the fixture is sparse. Also zoom at the centre
    // so the labels, user marker and POIs have visible work at street scale.
    for i in 0..=60 {
        let z = camera::FIRST * (camera::NEAREST / camera::FIRST).powf(i as f64 / 60.);
        path.push(("centre_zoom", Camera { x: 0., y: 0., z }));
    }
    let mut samples = std::collections::BTreeMap::new();
    // Warm glyphs and allocations before the measured pass.
    for pass in 0..2 {
        for (i, &(gesture, cam)) in path.iter().enumerate() {
            let frame = start + Duration::from_secs_f64((pass * path.len() + i) as f64 / 60.);
            maps.look_at(cam.x, cam.y, cam.z);
            macro_rules! time {
                ($layer:literal, $body:expr) => {{
                    let begin = Instant::now();
                    std::hint::black_box($body);
                    if pass == 1 {
                        samples
                            .entry((gesture, $layer))
                            .or_insert_with(Vec::new)
                            .push(begin.elapsed().as_nanos());
                    }
                }};
            }
            time!("advance", maps.advance(frame));
            time!(
                "vectors",
                ground::paint(&mut canvas, &maps.ground, &cam, &tones)
            );
            time!("names", maps.labels(&mut canvas, &cam, &tones));
            time!("points", maps.points().draw(&mut canvas, &cam, &tones));
            time!(
                "location",
                layers::location(&mut canvas, &cam, &tones, Some(maps.you))
            );
            std::hint::black_box(&canvas.px);
        }
    }
    for ((gesture, layer), mut times) in samples {
        times.sort_unstable();
        let n = times.len();
        println!(
            "replay {gesture} {layer} n={n} p50_us={} p95_us={} max_us={}",
            times[n / 2] / 1000,
            times[(95 * n - 1) / 100] / 1000,
            times[n - 1] / 1000
        );
    }
    #[cfg(feature = "atlas-perf")]
    crate::perf::report();
}
