//! The app's `main` where there is one: iOS (and a desktop, for a phone-sized window). Android starts at `android_main`.

#[cfg(not(target_os = "android"))]
fn main() -> anyhow::Result<()> {
    fusuma_showcase_mobile::run()
}

#[cfg(target_os = "android")]
fn main() {}
