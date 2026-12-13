//! The Fusuma components showcase in a window. The app is `fusuma-gallery`, the same code the tests draw and
//! the ESP32-P4 firmware runs; the window and the choice of pixel format are `fusuma-platform-desktop`.
//!
//! `cargo run -p fusuma-showcase-desktop` picks the format from the hardware (RGBA8 on a computer; built with
//! `--features gpu`, sumie's GPU engine, or RGBA8 when no GPU opens); `-- --pixels rgb565` (or `rgba8`, `gpu`,
//! `auto`) overrides it. `RUST_LOG=info` shows the choice.
//!
//! `just showcase-chip` (`-- --pixels rgb565`) shows the picture a microcontroller draws: a chip's screen in a window,
//! each of its pixels a square of whole screen pixels. `--size 480x480` makes it the screen of a board, and `--round` a
//! round one: `just showcase-chip --size 466x466 --round`.

use fusuma_gallery::Showcase;
use fusuma_platform_desktop::{FormatSetting, Icon, Options, PixelFormat, RenderLayer, run};

/// The size of the window with no `--size`.
const SIZE: (u32, u32) = (1180, 760);

/// The window's icon: `assets/icon/icon-128.rgba`, made from the master by `nu scripts/icon.nu build`.
const ICON: Icon = Icon {
    rgba: include_bytes!("../../../assets/icon/icon-128.rgba"),
    width: 128,
    height: 128,
};

/// What the command line asks for.
#[derive(Debug, PartialEq)]
struct Flags {
    /// The `--pixels` flag as the build's layer of the choice.
    build: RenderLayer,
    /// `--size 480x480`: the drawing area, which in RGB565 is the screen of a board.
    size: (u32, u32),
    /// `--round`: a round screen.
    round: bool,
    /// `--fullscreen`: open full screen (F11 toggles it in the window).
    fullscreen: bool,
}

/// `480x320` as a width and a height, each from 1 to 8192.
fn size(text: &str) -> Option<(u32, u32)> {
    let (w, h) = text.split_once(['x', 'X'])?;
    let side = |s: &str| s.parse::<u32>().ok().filter(|n| (1..=8192).contains(n));
    Some((side(w)?, side(h)?))
}

fn flags(args: impl IntoIterator<Item = String>) -> anyhow::Result<Flags> {
    let mut args = args.into_iter();
    let mut flags = Flags {
        build: RenderLayer::EMPTY,
        size: SIZE,
        round: false,
        fullscreen: false,
    };
    while let Some(a) = args.next() {
        match a.as_str() {
            "--pixels" => {
                let name = args
                    .next()
                    .ok_or_else(|| anyhow::anyhow!("--pixels needs auto, rgb565, rgba8 or gpu"))?;
                flags.build.pixels = Some(match name.as_str() {
                    "auto" => FormatSetting::Auto,
                    other => {
                        FormatSetting::Fixed(PixelFormat::from_name(other).ok_or_else(|| {
                            anyhow::anyhow!(
                                "unknown pixel format '{other}'; auto, rgb565, rgba8 or gpu"
                            )
                        })?)
                    }
                });
            }
            "--size" => {
                let text = args.next().ok_or_else(|| {
                    anyhow::anyhow!("--size needs a width and a height, as 480x480")
                })?;
                flags.size = size(&text).ok_or_else(|| {
                    anyhow::anyhow!("--size '{text}' is not a width and a height, as 480x480")
                })?;
            }
            "--round" => flags.round = true,
            "--fullscreen" => flags.fullscreen = true,
            other => anyhow::bail!(
                "unknown argument '{other}'; --pixels, --size, --round and --fullscreen are known"
            ),
        }
    }
    Ok(flags)
}

fn main() -> anyhow::Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    let flags = flags(std::env::args().skip(1))?;
    run(
        Showcase::new,
        Options {
            title: "Fusuma components",
            icon: Some(ICON),
            size: flags.size,
            settings: Some(include_str!("../fusuma.toml")),
            build: flags.build,
            round: flags.round,
            fullscreen: flags.fullscreen,
            ..Options::default()
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(s: &str) -> Vec<String> {
        s.split_whitespace().map(str::to_owned).collect()
    }

    #[test]
    fn the_icon_is_as_big_as_it_says() {
        assert!(ICON.is_valid());
        assert!(
            ICON.rgba.iter().skip(3).step_by(4).any(|&a| a == 255),
            "opaque pixels"
        );
    }

    #[test]
    fn no_flag_says_nothing_and_a_flag_is_the_builds_layer() {
        let none = flags(args("")).unwrap();
        assert_eq!(
            (none.build, none.size, none.round),
            (RenderLayer::EMPTY, SIZE, false)
        );
        assert_eq!(
            flags(args("--pixels rgba8")).unwrap().build.pixels,
            Some(FormatSetting::Fixed(PixelFormat::Rgba8))
        );
        assert_eq!(
            flags(args("--pixels auto")).unwrap().build.pixels,
            Some(FormatSetting::Auto)
        );
    }

    #[test]
    fn a_board_is_a_size_and_may_be_round() {
        let f = flags(args("--pixels rgb565 --size 480x480 --round")).unwrap();
        assert_eq!((f.size, f.round), ((480, 480), true));
        assert_eq!(
            f.build.pixels,
            Some(FormatSetting::Fixed(PixelFormat::Rgb565))
        );
        assert_eq!(flags(args("--size 240X135")).unwrap().size, (240, 135));
        assert!(!flags(args("--size 240x135")).unwrap().round);
        assert!(flags(args("--fullscreen")).unwrap().fullscreen);
        assert!(!flags(args("")).unwrap().fullscreen);
    }

    #[test]
    fn mistakes_are_errors_that_name_the_problem() {
        let err = |s: &str| flags(args(s)).unwrap_err().to_string();
        assert!(err("--pixels sumie").contains("unknown pixel format 'sumie'"));
        assert!(err("--pixels").contains("needs"));
        assert!(err("--bogus").contains("--bogus"));
        assert!(err("--size").contains("needs"));
        for bad in ["480", "0x10", "10x0", "axb", "9000x10", "10x10x10", "-4x4"] {
            assert!(err(&format!("--size {bad}")).contains(bad), "{bad}");
        }
    }
}
