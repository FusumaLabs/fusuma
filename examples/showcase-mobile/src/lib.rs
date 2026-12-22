//! The Fusuma components showcase on a phone. The app is `fusuma-gallery`, the same code the desktop window, the web page and
//! the ESP32 firmware run; the window, touch, soft keyboard and the choice of renderer are `fusuma-platform-desktop` (winit,
//! which runs on Android and iOS).
//!
//! * Android: `nu scripts/android.nu run` builds the library, packs an APK and starts it on the emulator or a phone.
//! * iOS: `ios_main` is the entry point an Xcode project calls (see the README).

#[cfg(all(target_os = "android", feature = "android-editor-bridge"))]
mod android_editor;

use fusuma_gallery::Showcase;
use fusuma_platform_desktop::Options;

/// What the app asks of the host. The size is a hint: a phone's window is the whole screen.
fn options() -> Options {
    Options {
        title: "Fusuma components",
        icon: None,
        size: (390, 844),
        settings: Some(if cfg!(target_os = "linux") {
            include_str!("../linux/fusuma.toml")
        } else {
            include_str!("../fusuma.toml")
        }),
        #[cfg(target_os = "linux")]
        app_id: Some("org.fusuma.Showcase"),
        build: fusuma_platform_desktop::RenderLayer::EMPTY,
        round: false,
        // The gallery decides what to keep clear of itself (Foundations page, Screen edges).
        ..Options::default()
    }
}

/// The activity's entry point (`NativeActivity` calls it on its own thread).
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
fn android_main(android: winit::platform::android::activity::AndroidApp) {
    android_logger::init_once(
        android_logger::Config::default()
            .with_max_level(log::LevelFilter::Info)
            .with_tag("fusuma"),
    );
    #[cfg(feature = "android-editor-bridge")]
    let (publish_editor, editor_focus) = android_editor::callbacks(android.clone());
    #[cfg(feature = "android-editor-bridge")]
    let run = fusuma_platform_desktop::run_android_with_editor(
        android.clone(),
        Showcase::new,
        options(),
        publish_editor,
        editor_focus,
    );
    #[cfg(not(feature = "android-editor-bridge"))]
    let run = fusuma_platform_desktop::run_android(android, Showcase::new, options());
    if let Err(e) = run {
        log::error!("the app stopped: {e:#}");
    }
}

/// Runs the app in a window, until it quits: on iOS the app's `main` (`src/main.rs`), on a desktop a phone-sized window to try
/// the layout. Winit takes over `UIApplicationMain` on iOS, so this does not return until the app is closed.
///
/// # Errors
/// When the window or a renderer cannot be made.
#[cfg(not(target_os = "android"))]
pub fn run() -> anyhow::Result<()> {
    fusuma_platform_desktop::run(Showcase::new, options())
}
