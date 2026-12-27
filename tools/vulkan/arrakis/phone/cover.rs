//! Encode a native BGRA title frame as a fixed-size indexed launch card.
//! The color axis of this game's sepia artwork is almost entirely luminance.
use std::{env,fs};
fn main() {
    let src = fs::read(env::args().nth(1).unwrap()).unwrap();
    assert_eq!(src.len(),720*1528*4);
    let mut data = vec![0;1024];
    let mut sums = [[0u64;4];256];
    for px in src.chunks_exact(4) {
        let y = (19*px[0] as usize+183*px[1] as usize+54*px[2] as usize+128)>>8;
        for i in 0..3 { sums[y][i] += u64::from(px[i]); }
        sums[y][3]+=1;
        data.push(y as u8);
    }
    for (i,[b,g,r,n]) in sums.into_iter().enumerate() {
        if n > 0 {
            let avg = |v:u64| ((v+n/2)/n) as u8;
            data[i*4..i*4+4].copy_from_slice(&[avg(b),avg(g),avg(r),255]);
        }
    }
    fs::write(env::args().nth(2).unwrap(),data).unwrap();
}
