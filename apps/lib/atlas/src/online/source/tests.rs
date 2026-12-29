use super::*;
use crate::{
    camera::Camera,
    ground::Tones,
    online::{plan::overview, Update, DAM},
};
use violet::faceplate::look::{settings_from, wear};
fn fixture(url: &str, _: usize) -> std::io::Result<http::Response> {
    let body = if url == BASE {
        br#"{"tiles":["https://tiles.openfreemap.org/planet/20261227_test/{z}/{x}/{y}.pbf"],"minzoom":0,"maxzoom":14}"#.to_vec()
    } else {
        assert_eq!(
            url,
            "https://tiles.openfreemap.org/planet/20261227_test/14/8415/5384.pbf"
        );
        b"\x1a\x18\x0a\x05water\x12\x0d\x18\x03\x22\x09\x09\x00\x00\x12\x10\x00\x00\x10\x0f\x28\x10"
            .to_vec()
    };
    Ok(http::Response {
        status: 200,
        headers: vec![("Cache-Control".into(), "public, max-age=3600".into())],
        body,
    })
}

#[test]
fn foreground_cache_no_network_and_stale_generation() {
    let _lock = crate::worn();
    wear(settings_from(&[]));
    let dir = std::env::temp_dir().join(format!("atlas-flow-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let mut source = Source {
        downloads: None,
        fetch: fixture,
        store: Store::open(dir.clone()),
        revision: None,
        retry: Instant::now(),
        used: 0,
        issue: None,
    };
    let job = |net| Job {
        reuse: false,
        view: View {
            corridor: None,
            origin: DAM,
            tiles: vec![Tile(14, 8415, 5384)],
            net,
            style: 0,
        },
        cam: Camera {
            x: 0.,
            y: 0.,
            z: 0.24,
        },
        tones: Tones::drawn(None),
    };
    let mut memory = Memory::default();
    assert!(memory
        .load(&mut source, job(false), || true)
        .unwrap()
        .ground
        .is_empty());
    assert_eq!(source.used, 0);
    assert!(memory.load(&mut source, job(true), || false).is_none());
    let f = memory.load(&mut source, job(true), || true).unwrap();
    assert_eq!(f.ground.parts.len(), 1);
    assert!(f.cache.is_some());
    source.fetch = |_, _| panic!("offline");
    source.store = Store::open(dir.clone());
    let saved = Memory::default()
        .load(&mut source, job(false), || true)
        .unwrap();
    assert!(saved.refresh.is_none());
    assert_eq!(saved.ground.parts.len(), 1);
    // Restart with network permission and no TileJSON in memory.
    // The fetch function still panics on any network request.
    let rev = source.revision.take();
    let warm = Memory::default()
        .load(&mut source, job(true), || true)
        .unwrap();
    assert!(warm.complete && warm.cache.is_some() && warm.refresh.is_some());
    source.revision = rev;
    // Change the camera while the first detail response is in flight.
    // Publish the parent and saved detail first. Keep the overlapping response
    // for the next view without repeating its network request.
    source.fetch = |_, n| {
        fixture(
            "https://tiles.openfreemap.org/planet/20261227_test/14/8415/5384.pbf",
            n,
        )
    };
    let mut sweep = job(true);
    sweep.view.tiles = vec![Tile(14, 8414, 5384), Tile(14, 8415, 5384)];
    let mut mem = Memory::default();
    let previews = std::cell::Cell::new(0);
    let checks = std::cell::Cell::new(0);
    let result = mem.stream(
        &mut source,
        sweep.clone(),
        &|| {
            if previews.get() < 2 {
                return true;
            }
            checks.set(checks.get() + 1);
            checks.get() <= 2
        },
        &|t| t == Tile(14, 8414, 5384),
        &mut |f| {
            assert!(f.preview);
            assert_eq!(f.ground.parts.len(), previews.get() + 1);
            previews.set(previews.get() + 1);
        },
    );
    assert!(result.is_none());
    assert_eq!(previews.get(), 2);
    assert!(mem.parts.iter().any(|p| p.tile == Tile(14, 8414, 5384)));
    source.fetch = |_, _| panic!("repeated request");
    let mut pan = sweep.clone();
    pan.reuse = true;
    let view = sweep.view.clone();
    let complete = mem.load(&mut source, sweep, || true).unwrap();
    assert_eq!(complete.ground.parts.len(), 3);
    let reused = mem.load(&mut source, pan, || true).unwrap();
    assert!(reused.cache.is_none());
    assert_eq!(reused.ground.parts.len(), 3);
    let mut layers = Vec::new();
    mem.annotations(
        &view,
        || false,
        || panic!("obsolete decode"),
        |_| panic!("obsolete view"),
    );
    mem.annotations(&view, || true, || true, |layer| layers.push(layer));
    assert!(matches!(
        layers.as_slice(),
        [Update::Streets(_), Update::Pins(_)]
    ));
    // Exercise the real scheduler and decoder together, including the
    // fifth request which must wait for an available transfer slot.
    let mut fresh = job(true);
    fresh.reuse = true;
    fresh.view.tiles = (8400..8405).map(|x| Tile(14, x, 5384)).collect();
    let interest = Arc::new(Mutex::new(Interest::default()));
    let mut needed = fresh.view.tiles.clone();
    needed.extend(overview(&fresh.view.tiles));
    let count = needed.len();
    interest.lock().unwrap().set(needed);
    source.downloads = Some(
        Downloads::start(interest.clone(), |w| {
            fixture(
                "https://tiles.openfreemap.org/planet/20261227_test/14/8415/5384.pbf",
                w.limit,
            )
        })
        .unwrap(),
    );
    let before = source.used;
    let result = mem.load(&mut source, fresh, || true).unwrap();
    assert!(result.complete);
    assert_eq!(result.ground.parts.len(), count);
    assert!(interest.lock().unwrap().running.is_empty());
    assert_eq!(source.used - before, count * 26);
    source.used = CAP;
    assert!(source.get(BASE, 100).is_none());
    assert!(source.store.clear());
    std::fs::remove_dir(dir).unwrap();
}
#[test]
fn a_pan_during_backoff_retries_at_the_provider_deadline_without_fetching() {
    let _lock = crate::worn();
    wear(settings_from(&[]));
    let dir = std::env::temp_dir().join(format!("atlas-retry-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let now = Instant::now();
    let mut source = Source {
        downloads: None,
        fetch: |_, _| panic!("backoff must cover a new view"),
        store: Store::open(dir.clone()),
        revision: Some(("test".into(), now)),
        retry: now,
        used: 0,
        issue: None,
    };
    let mut busy = fixture(BASE, 1).unwrap();
    busy.status = 429;
    busy.headers.push(("retry-after".into(), "90".into()));
    assert!(source.accept(Ok(busy), BODY).is_none());
    let deadline = source.retry;
    assert!(deadline >= now + Duration::from_secs(90));
    let job = Job {
        reuse: true,
        view: View {
            corridor: None,
            origin: DAM,
            tiles: vec![Tile(14, 1, 1)],
            net: true,
            style: 0,
        },
        cam: Camera {
            x: 0.,
            y: 0.,
            z: 0.24,
        },
        tones: Tones::drawn(None),
    };
    let frame = Memory::default().load(&mut source, job, || true).unwrap();
    assert_eq!(frame.issue, Some(Issue::Unavailable));
    assert_eq!(frame.refresh, Some(deadline));
    assert!(!frame.complete);
    assert_eq!(source.used, 0);
    assert_eq!(
        source.refresh(deadline, false),
        deadline + Duration::from_secs(60)
    );
    assert_eq!(
        source.refresh(deadline, true),
        deadline + Duration::from_secs(3600)
    );
    std::fs::remove_dir(dir).unwrap();
}

#[test]
fn reject_other_hosts_and_non_cacheable_responses() {
    assert_eq!(
        revision(&fixture(BASE, 1).unwrap().body).as_deref(),
        Some("20261227_test")
    );
    assert!(revision(
        br#"{"tiles":["https://example.org/planet/x/{z}/{x}/{y}.pbf"],"minzoom":0,"maxzoom":14}"#
    )
    .is_none());
    let mut r = fixture(BASE, 1).unwrap();
    r.headers.push(("cache-control".into(), "no-store".into()));
    assert!(expiry(&r).is_none());
}
