//! Writes a contact sheet of avatars as a PPM: `cargo run --example sheet --features alloc -- out.ppm`.
use fusuma_avatars::{Avatar, Config, Mood, Resolution, Style, Tone};

fn main() {
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "sheet.ppm".into());
    let styles = [
        Style::Robot,
        Style::Creature,
        Style::Identicon,
        Style::Glyph,
        Style::Orbit,
    ];
    let res = [
        (Resolution::Bit8, 10),
        (Resolution::Bit16, 5),
        (Resolution::Bit32, 3),
    ];
    let moods = [
        Mood::Neutral,
        Mood::Happy,
        Mood::Busy,
        Mood::Alert,
        Mood::Sleepy,
        Mood::Off,
    ];
    let (cell, cols) = (96usize, 12usize);
    let mut tiles = vec![];
    for (r, scale) in res {
        for s in styles {
            for k in 0..cols {
                let mood = if matches!(s, Style::Robot | Style::Creature) {
                    moods[k % 6]
                } else {
                    Mood::Neutral
                };
                let cfg = Config::new()
                    .style(s)
                    .resolution(r)
                    .mood(mood)
                    .background(true)
                    .tone(if k % 5 == 4 { Tone::Pastel } else { Tone::Neon });
                let a = Avatar::new(format!("agent-{k}"), &cfg);
                let (px, w) = a.to_rgba(scale);
                tiles.push((px, w as usize));
            }
        }
    }
    let rows = tiles.len() / cols;
    let (w, h) = (cols * cell, rows * cell);
    let mut img = vec![20u8; w * h * 3];
    for (i, (px, tw)) in tiles.iter().enumerate() {
        let (ox, oy) = (
            (i % cols) * cell + (cell - tw) / 2,
            (i / cols) * cell + (cell - tw) / 2,
        );
        for y in 0..*tw {
            for x in 0..*tw {
                let p = &px[(y * tw + x) * 4..];
                let o = ((oy + y) * w + ox + x) * 3;
                img[o..o + 3].copy_from_slice(&p[..3]);
            }
        }
    }
    let mut out = format!("P6\n{w} {h}\n255\n").into_bytes();
    out.extend(img);
    std::fs::write(path, out).expect("write the sheet");
}
