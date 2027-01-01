#[path = "FILE"]
mod dense;
use std::time::Instant;
fn main() {
    println!("size={}", std::mem::size_of::<dense::Packer>());
    for mode in ["three", "four", "repeated", "small", "contained"] {
        for cols in [4u8, 9] {
            let mut ms = Vec::new();
            let mut checksum = 0u64;
            for _ in 0..10 {
                let mut a = vec![0u8; 6400 * 12 + 16];
                let mut p = dense::Packer::new(cols, &mut a);
                p.place(&mut a, (cols - 1).into(), 1).unwrap();
                p.place(&mut a, cols.into(), 1).unwrap();
                p.place(&mut a, 1, 6).unwrap();
                let t = Instant::now();
                let mut ck = 0;
                for i in 0..6400 {
                    let (w, h) = match mode {
                        "three" => [(3, 2), (2, 3), (1, 4)][i % 3],
                        "four" => [(4, 2), (3, 3), (2, 4), (1, 5)][i % 4],
                        "small" => (1, 1),
                        "contained" => (1, 2 + (i % 3) as u32),
                        _ => (1, 3),
                    };
                    let (r, c) = p.place(&mut a, w, h).unwrap();
                    ck ^= (u64::from(r) << 4) + u64::from(c)
                }
                ms.push(t.elapsed().as_nanos());
                checksum = ck;
            }
            ms.sort();
            println!(
                "{mode} {cols} p50={} p95={} checksum={checksum}",
                ms[5], ms[9]
            );
        }
    }
}
