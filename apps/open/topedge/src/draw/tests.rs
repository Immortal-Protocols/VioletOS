use super::*;

/// Four pixels at a time it is what one after the other says, to the bit: for any weights, and for a stretch of any length.
#[test]
fn four_at_a_time_are_what_each_is() {
    let mut seed = 7u32;
    let mut any = || { seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223); seed >> 3 | seed << 29 };
    for much in [0, 1, 40, 128, 255, 256] {
        for k in [1, 77, 128, 255, 256] {
            for n in [0, 1, 3, 4, 7, 16, 720] {
                let [near, far, under]: [Vec<Color>; 3] = [0; 3].map(|_: i32| (0..n).map(|_| any() | BLACK).collect());
                let (mut a, mut b) = (under.clone(), under);
                between_two(&mut a, [&near, &far], k, much);
                let far_w = k * much >> 8;
                mix_each(&mut b, [&near, &far], [much - far_w, far_w, 256 - much]);
                assert_eq!(a, b, "{much} {k} {n}");
            }
        }
    }
}
