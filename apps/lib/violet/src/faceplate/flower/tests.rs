use super::*;

const N: usize = 240;
fn page(draw: impl FnOnce(&mut Canvas)) -> Canvas {
    let mut cv = Canvas::new(N, N);
    cv.fill(cv.bounds(), 0xff00_0000);
    draw(&mut cv);
    cv
}
fn at(seen: Seen, small: bool) -> Canvas {
    page(|cv| draw(cv, (60., 60.), 100., small, seen, 0xffff_ffff, 1.))
}
fn sum(cv: &Canvas) -> u64 {
    cv.px.iter().map(|c| u64::from(c & 255)).sum()
}

/// What is drawn stays, and there is always more of it: no picture is far from the one before it.
#[test]
fn it_only_ever_grows_and_never_jumps() {
    for small in [false, true] {
        let mut was = page(|_| ());
        let all = sum(&at(Seen::grown(1.), small));
        for i in 1..=400 {
            let is = at(Seen::grown(i as f32 / 400.), small);
            let (a, b) = (sum(&was), sum(&is));
            assert!(b + all / 90 >= a && b < a + all / 34, "{small} at {i}: {a} to {b} of {all}");
            was = is;
        }
        assert!(sum(&at(Seen::grown(1.3), small)) == all && sum(&at(Seen::grown(0.), small)) == 0);
    }
}

/// All of it stands in its box, whatever the wind does; only one that hangs its head may lean out at the side.
#[test]
fn it_stands_in_its_box() {
    let b = Rect::new(20, 20, 220, 220);
    for small in [false, true] {
        for wind in [-1.8, 0., 1.8] {
            let cv = at(Seen { far: 1., wind, hangs: 0. }, small);
            for y in 0..N as i32 {
                for x in 0..N as i32 {
                    assert!(cv.get(x, y) & 255 == 0 || b.contains(x, y), "{small} {wind}: {x} {y}");
                }
            }
        }
    }
}

/// Its foot does not move in the wind, and its head does.
#[test]
fn the_wind_bends_it_from_its_foot() {
    let [a, b] = [-1., 1.].map(|wind| at(Seen { far: 1., wind, hangs: 0. }, false));
    let middle = |cv: &Canvas, y: std::ops::Range<i32>| {
        let (mut s, mut n) = (0., 0.);
        for y in y {
            for x in 0..N as i32 {
                let c = (cv.get(x, y) & 255) as f32;
                (s, n) = (s + c * x as f32, n + c);
            }
        }
        s / n / SCALE
    };
    assert!((middle(&a, 200..209) - middle(&b, 200..209)).abs() < 0.3);
    let head = middle(&b, 30..90) - middle(&a, 30..90);
    assert!(head > 2.5 && head < 7., "{head}");
}
