#![allow(clippy::unwrap_used)]
//! The showcase on a black and white panel: drawn by sumie in RGB565 and in RGBA8, quantised, batched and sent to
//! an SSD1680 whose bus is a recorder.

use fusuma::platform::PixelFormat;
use fusuma::render::Rect;
use fusuma::{Input, Key};
use fusuma_gallery::Showcase;
use fusuma_platform_embedded::eink::ssd1680::{Bus, Call, Config, Recorder, Ssd1680};
use fusuma_platform_embedded::eink::{EinkDriver, Panel, Refresh, RefreshPolicy};

fn policy() -> RefreshPolicy {
    RefreshPolicy {
        min_interval_ms: 300,
        settle_ms: 100,
        full_every: 30,
        dither: fusuma_platform_embedded::eink::Dither::default(),
    }
}

fn data_of(log: &[Call], after: u8) -> Vec<Vec<u8>> {
    // The data sent right after command `after`, each time.
    let mut out = Vec::new();
    for w in log.windows(2) {
        if let [Call::Command(c), Call::Data(d)] = w
            && *c == after
        {
            out.push(d.clone());
        }
    }
    out
}

fn commands(log: &[Call]) -> Vec<u8> {
    log.iter()
        .filter_map(|c| {
            if let Call::Command(c) = c {
                Some(*c)
            } else {
                None
            }
        })
        .collect()
}

fn ink(frame: &[u8]) -> usize {
    frame.iter().map(|b| b.count_zeros() as usize).sum()
}

fn run(backend: PixelFormat) {
    let (w, h) = (128, 296);
    let panel = Ssd1680::new(Recorder::default(), Config::EPD_2IN9);
    assert_eq!(panel.size(), (w, h));
    let mut d = EinkDriver::new(Showcase::new(w, h), panel, backend, policy()).unwrap();

    // The first refresh is a full one of everything, after the first picture has settled.
    assert_eq!(d.step(0).unwrap().refreshed, None);
    let s = d.step(10).unwrap();
    assert_eq!(s.refreshed, None);
    assert!(matches!(s.wake, fusuma::Wake::At(90)), "{s:?}");
    let s = d.step(100).unwrap();
    assert_eq!(s.refreshed, Some(Refresh::Full));
    let log = d.panel_mut().bus_mut().log.clone();
    let frame = &data_of(&log, 0x24)[0];
    assert_eq!(frame.len(), 16 * 296, "the whole picture, a bit a pixel");
    assert_eq!(
        &data_of(&log, 0x26)[0],
        frame,
        "the previous memory gets it too"
    );
    let ink_px = ink(frame);
    assert!(
        ink_px > 300,
        "there is text and edges: {ink_px} black pixels"
    );
    assert!(
        ink_px < frame.len() * 8 / 2,
        "most of a page is paper: {ink_px}"
    );
    // The panel was set up once, in the order the chip needs.
    let cmds = commands(&log);
    assert_eq!(&cmds[..3], [0x12, 0x01, 0x11]);
    assert_eq!(*cmds.last().unwrap(), 0x20, "the refresh is the last thing");
    // The app was told what the glass is: no animation, so the first frame is also the last.
    assert!(d.shell().app.device().is_reflective());

    // Nothing changed: nothing is sent, and the driver may sleep.
    let n = d.panel_mut().bus_mut().log.len();
    let s = d.step(1000).unwrap();
    assert_eq!(s.refreshed, None);
    assert_eq!(d.panel_mut().bus_mut().log.len(), n);

    // A key press moves the focus: one small partial refresh, after the screen has settled and not before. The renderers
    // measure text a little differently, so the first focus can land on a widget past the 128 px edge: nothing to show,
    // and the driver must go quiet (once a bug: a frame asked for for ever); the next key then shows.
    let mut now = 2000u64;
    let mut shown = None;
    let mut asked_at = 0u64;
    for key in 0..3 {
        d.input(Input::Key(Key::Next));
        asked_at = now;
        for _ in 0..60 {
            now += 10;
            let s = d.step(now).unwrap();
            if s.refreshed.is_some() {
                shown = Some(s);
                break;
            }
        }
        if shown.is_some() {
            break;
        }
        assert_eq!(
            d.step(now + 10).unwrap().wake,
            fusuma::Wake::Never,
            "key {key}: quiet"
        );
    }
    let s = shown.expect("a key press ends in a refresh");
    assert!(
        now - asked_at >= 100,
        "not before the settle time: {} ms",
        now - asked_at
    );
    let Some(Refresh::Partial(r)) = s.refreshed else {
        panic!("a partial refresh: {s:?}");
    };
    assert_eq!(r.x % 8, 0, "whole bytes");
    assert!(r.w < 128 || r.h < 296, "not the whole screen: {r:?}");
    let log = d.panel_mut().bus_mut().log.clone();
    let part = data_of(&log, 0x24).pop().unwrap();
    assert_eq!(part.len(), (r.w as usize / 8) * r.h as usize);
    // The partial refresh used the partial sequence, then wrote the previous memory.
    assert_eq!(data_of(&log, 0x22).pop().unwrap(), [0x0F]);
    assert!(log.ends_with(&[Call::Command(0x26), Call::Data(part)]));
}

#[test]
fn the_showcase_on_an_e_paper_panel_with_the_integer_renderer() {
    run(PixelFormat::Rgb565);
}

#[cfg(feature = "rgba8")]
#[test]
fn the_showcase_on_an_e_paper_panel_in_rgba8() {
    run(PixelFormat::Rgba8);
}

#[test]
fn an_idle_page_costs_the_panel_nothing_and_a_long_run_cleans_up_now_and_then() {
    let panel = Ssd1680::new(Recorder::default(), Config::EPD_2IN9);
    let mut p = policy();
    p.full_every = 3;
    let mut d = EinkDriver::new(Showcase::new(128, 296), panel, PixelFormat::Rgb565, p).unwrap();
    d.step(0).unwrap();
    d.step(10).unwrap();
    assert_eq!(d.step(100).unwrap().refreshed, Some(Refresh::Full));
    let mut fulls = 1;
    let mut partials = 0;
    let mut now = 100u64;
    for i in 0..12 {
        now += 1000;
        d.input(Input::Key(if i % 2 == 0 { Key::Next } else { Key::Prev }));
        // The key is followed by a few steps, 250 ms apart (the focus ring and a scroll may take two frames to settle).
        for _ in 0..4 {
            match d.step(now).unwrap().refreshed {
                Some(Refresh::Full) => fulls += 1,
                Some(Refresh::Partial(_)) => partials += 1,
                None => {}
            }
            now += 250;
        }
    }
    assert!(partials >= 4, "{partials} partial");
    assert!(
        fulls >= 3,
        "{fulls} full: one at the start and one after every three"
    );
    // Sleeping keeps the picture and the next refresh is a full one.
    d.sleep().unwrap();
    assert_eq!(
        *commands(&d.panel_mut().bus_mut().log).last().unwrap(),
        0x10
    );
    d.input(Input::Key(Key::Next));
    let first = (0..8u64).find_map(|k| d.step(now + 10_000 + k * 250).unwrap().refreshed);
    assert_eq!(
        first,
        Some(Refresh::Full),
        "after a sleep the first refresh is a full one"
    );
}

#[test]
fn the_sequences_name_the_window_the_data_goes_to() {
    let mut panel = Ssd1680::new(Recorder::default(), Config::EPD_2IN9);
    panel.partial(Rect::new(8, 10, 16, 2), &[0xAA; 4]).unwrap();
    let log = &panel.bus_mut().log;
    // x range in bytes (1 to 2), y range 10 to 11, the counters at the corner.
    assert_eq!(data_of(log, 0x44).pop().unwrap(), [1, 2]);
    assert_eq!(data_of(log, 0x45).pop().unwrap(), [10, 0, 11, 0]);
    assert_eq!(data_of(log, 0x4E).pop().unwrap(), [1]);
    // Data of the wrong length is refused rather than sent crooked.
    let before = panel.bus_mut().log.len();
    panel.partial(Rect::new(8, 10, 16, 2), &[0xAA; 3]).unwrap();
    assert_eq!(panel.bus_mut().log.len(), before);
    // A region off the panel sends nothing.
    panel
        .partial(Rect::new(900, 10, 16, 2), &[0xAA; 4])
        .unwrap();
    assert_eq!(panel.bus_mut().log.len(), before);
    // Sleep twice is one deep-sleep command.
    panel.sleep().unwrap();
    panel.sleep().unwrap();
    let sleeps = commands(&panel.bus_mut().log)
        .iter()
        .filter(|&&c| c == 0x10)
        .count();
    assert_eq!(sleeps, 1);
    let _ = Bus::wait_busy(panel.bus_mut());
}

#[test]
fn the_showcase_on_the_sticky_800x480_lands_mirrored_on_the_panel() {
    use fusuma_platform_embedded::eink::ssd1677::{Config, Ssd1677};
    let frame = |config: Config| {
        let panel = Ssd1677::new(Recorder::default(), config);
        let mut d = EinkDriver::new(
            Showcase::new(800, 480),
            panel,
            PixelFormat::Rgb565,
            policy(),
        )
        .unwrap();
        d.step(0).unwrap();
        d.step(10).unwrap();
        assert_eq!(d.step(100).unwrap().refreshed, Some(Refresh::Full));
        let log = d.panel_mut().bus_mut().log.clone();
        data_of(&log, 0x24).remove(0)
    };
    let plain = frame(Config::new(800, 480));
    let sticky = frame(Config::STICKY);
    assert_eq!(plain.len(), 100 * 480);
    assert_eq!(sticky.len(), plain.len());
    assert!(
        ink(&plain) > 1000,
        "there is something on the page: {}",
        ink(&plain)
    );
    // The same picture, turned about the vertical axis.
    let mirrored: Vec<u8> = plain
        .chunks(100)
        .flat_map(|row| row.iter().rev().map(|b| b.reverse_bits()))
        .collect();
    assert_eq!(sticky, mirrored);
}

fn run_until_refresh(
    d: &mut EinkDriver<Showcase, Ssd1680<Recorder>>,
    now: &mut u64,
) -> Option<Refresh> {
    for _ in 0..80 {
        let s = d.step(*now).unwrap();
        *now += 10;
        if s.refreshed.is_some() {
            return s.refreshed;
        }
    }
    None
}

#[test]
fn the_one_bit_canvas_is_a_sixteenth_of_the_memory_and_gives_the_same_picture() {
    // Memory: 800x480 as bits against RGB565.
    assert_eq!(
        fusuma_platform_embedded::eink::MonoFrame::<Vec<u8>>::stride_of(800) * 480,
        48_000
    );
    assert_eq!(800 * 480 * 2, 768_000);

    let mk = |mono: bool| {
        let panel = Ssd1680::new(Recorder::default(), Config::EPD_2IN9);
        if mono {
            EinkDriver::new_mono(Showcase::new(128, 296), panel, policy()).unwrap()
        } else {
            EinkDriver::new(
                Showcase::new(128, 296),
                panel,
                PixelFormat::Rgb565,
                policy(),
            )
            .unwrap()
        }
    };
    let (mut rgb, mut mono) = (mk(false), mk(true));
    let (mut n1, mut n2) = (0u64, 0u64);
    assert_eq!(run_until_refresh(&mut rgb, &mut n1), Some(Refresh::Full));
    assert_eq!(run_until_refresh(&mut mono, &mut n2), Some(Refresh::Full));
    let first = |d: &mut EinkDriver<Showcase, Ssd1680<Recorder>>| {
        data_of(&d.panel_mut().bus_mut().log.clone(), 0x24).remove(0)
    };
    let (a, b) = (first(&mut rgb), first(&mut mono));
    assert_eq!(a.len(), b.len());
    // Both are sumie, quantised by the same threshold: the pictures agree except where an anti-aliased edge
    // is mixed before or after the threshold.
    let differ: u32 = a.iter().zip(&b).map(|(x, y)| (x ^ y).count_ones()).sum();
    let (ink_a, ink_b) = (ink(&a) as u32, ink(&b));
    assert!(ink_a > 300 && ink_b > 300, "there is something on the page");
    assert!(
        differ * 20 < ink_a,
        "{differ} pixels differ of {ink_a} inked: the one-bit picture is the same page"
    );
    assert!(d_text_is_sharp(&b), "only black and white, by construction");
}

fn d_text_is_sharp(bytes: &[u8]) -> bool {
    // Trivially true for packed bits; the check is that the picture is not blank and not solid.
    bytes.iter().any(|&b| b != 0xFF) && bytes.iter().any(|&b| b != 0x00)
}

#[test]
fn a_partial_refresh_of_the_one_bit_canvas_is_exactly_the_change_in_the_whole_picture() {
    let panel = Ssd1680::new(Recorder::default(), Config::EPD_2IN9);
    let mut d = EinkDriver::new_mono(Showcase::new(128, 296), panel, policy()).unwrap();
    let mut now = 0u64;
    assert_eq!(run_until_refresh(&mut d, &mut now), Some(Refresh::Full));
    let mut frame = data_of(&d.panel_mut().bus_mut().log.clone(), 0x24).remove(0);
    // A key press moves the focus: a partial refresh, which is painted over the first picture.
    let mut partial = None;
    for _ in 0..4 {
        d.input(Input::Key(Key::Next));
        now += 500;
        if let Some(Refresh::Partial(r)) = run_until_refresh(&mut d, &mut now) {
            partial = Some(r);
            break;
        }
    }
    let r = partial.expect("a key press ends in a partial refresh");
    let part = data_of(&d.panel_mut().bus_mut().log.clone(), 0x24)
        .pop()
        .unwrap();
    let wb = r.w as usize / 8;
    assert_eq!(part.len(), wb * r.h as usize);
    for (i, line) in part.chunks(wb).enumerate() {
        let at = (r.y as usize + i) * 16 + r.x as usize / 8;
        frame[at..at + wb].copy_from_slice(line);
    }
    // Now the whole picture, asked for on purpose: it must be the first picture with the partial painted over it.
    d.planner_mut().want_full();
    assert_eq!(run_until_refresh(&mut d, &mut now), Some(Refresh::Full));
    let whole = data_of(&d.panel_mut().bus_mut().log.clone(), 0x24)
        .pop()
        .unwrap();
    assert!(
        frame == whole,
        "partial over the old picture equals the new whole picture"
    );
}

#[test]
fn the_showcase_on_a_7_5_inch_uc8179_is_a_full_refresh_then_a_partial_one_with_the_chips_polarities()
 {
    use fusuma_platform_embedded::eink::uc8179::{Config, Uc8179};
    let panel = Uc8179::new(Recorder::default(), Config::EPD_7IN5);
    let mut d = EinkDriver::new_mono(Showcase::new(800, 480), panel, policy()).unwrap();
    let mut now = 0u64;
    let run = |d: &mut EinkDriver<Showcase, Uc8179<Recorder>>, now: &mut u64| {
        for _ in 0..80 {
            let s = d.step(*now).unwrap();
            *now += 10;
            if s.refreshed.is_some() {
                return s.refreshed;
            }
        }
        None
    };
    assert_eq!(run(&mut d, &mut now), Some(Refresh::Full));
    let log = d.panel_mut().bus_mut().log.clone();
    let old = data_of(&log, 0x10).remove(0);
    let new = data_of(&log, 0x13).remove(0);
    assert_eq!(old.len(), 100 * 480);
    assert!(
        old.iter().zip(&new).all(|(a, b)| *a == !*b),
        "the new data is the old one inverted"
    );
    assert!(ink(&old) > 1000, "there is something on the page");
    // Keys, until a partial refresh comes: the chip is put in its partial mode (a reset) and gets the window.
    let mut partial = None;
    for _ in 0..4 {
        d.input(Input::Key(Key::Next));
        now += 1000;
        if let Some(Refresh::Partial(r)) = run(&mut d, &mut now) {
            partial = Some(r);
            break;
        }
    }
    let r = partial.expect("a key press ends in a partial refresh");
    let log = d.panel_mut().bus_mut().log.clone();
    assert_eq!(r.x % 8, 0);
    let win = data_of(&log, 0x90).pop().unwrap();
    assert_eq!(win.len(), 9);
    assert_eq!(u32::from(win[0]) << 8 | u32::from(win[1]), r.x as u32);
    assert_eq!(*win.last().unwrap(), 0x01);
    let part = data_of(&log, 0x13).pop().unwrap();
    assert_eq!(part.len(), (r.w as usize / 8) * r.h as usize);
}

#[test]
fn a_four_gray_panel_gets_the_whole_picture_in_levels_with_smooth_edges_for_every_refresh() {
    use fusuma_platform_embedded::eink::uc8179::{Config, Uc8179};
    let panel = Uc8179::new(Recorder::default(), Config::EPD_7IN5).with_gray4();
    // A panel with no gray mode is refused, a gray one is taken.
    assert!(
        EinkDriver::new_gray4(
            Showcase::new(800, 480),
            Ssd1680::new(
                Recorder::default(),
                fusuma_platform_embedded::eink::ssd1680::Config::EPD_2IN9
            ),
            PixelFormat::Rgb565,
            policy()
        )
        .is_none()
    );
    let mut d = EinkDriver::new_gray4(
        Showcase::new(800, 480),
        panel,
        PixelFormat::Rgb565,
        policy(),
    )
    .unwrap();
    let mut now = 0u64;
    let mut first = None;
    for _ in 0..80 {
        let s = d.step(now).unwrap();
        now += 10;
        if s.refreshed.is_some() {
            first = s.refreshed;
            break;
        }
    }
    assert_eq!(first, Some(Refresh::Full));
    let log = d.panel_mut().bus_mut().log.clone();
    let (a, b) = (data_of(&log, 0x10).remove(0), data_of(&log, 0x13).remove(0));
    assert_eq!(
        (a.len(), b.len()),
        (100 * 480, 100 * 480),
        "two planes of one bit a pixel"
    );
    // Four levels on the glass: anti-aliased text has pixels in all four combinations of the planes, not only black and white.
    let mut seen = [0usize; 4];
    for (x, y) in a.iter().zip(&b) {
        for k in 0..8 {
            let (pa, pb) = ((x >> k) & 1, (y >> k) & 1);
            seen[usize::from(pa * 2 + pb)] += 1;
        }
    }
    assert!(
        seen[1] > 50 && seen[2] > 50,
        "dark and light grays appear: {seen:?}"
    );
    assert!(seen[0] > seen[1] && seen[3] > 0, "{seen:?}");
    // A key press: the next refresh is a whole gray one again, never a partial.
    let mut again = None;
    for _ in 0..4 {
        d.input(Input::Key(Key::Next));
        for _ in 0..120 {
            now += 10;
            let s = d.step(now).unwrap();
            if let Some(r) = s.refreshed {
                again = Some(r);
                break;
            }
        }
        if again.is_some() {
            break;
        }
    }
    assert_eq!(again, Some(Refresh::Full));
    assert!(
        !d.panel_mut()
            .bus_mut()
            .log
            .iter()
            .any(|c| matches!(c, Call::Command(0x91))),
        "no partial window in gray"
    );
}
