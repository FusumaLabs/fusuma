//! The Elm showcase in a window: `cargo run -p fusuma-showcase-elm`. The window follows the system's dark or light setting.

use fusuma_platform_desktop::{Options, RenderLayer, run};
use fusuma_showcase_elm::App;

fn main() -> anyhow::Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    run(
        App::new,
        Options {
            title: "Fusuma, the Elm way",
            size: (900, 700),
            settings: None,
            build: RenderLayer::EMPTY,
        },
    )
}
