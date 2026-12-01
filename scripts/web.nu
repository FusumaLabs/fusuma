#!/usr/bin/env nu
# ──────────────────────────────────────────────────────────────────────────────
# Fusuma — the showcase in a web page (examples/showcase-web)
# ──────────────────────────────────────────────────────────────────────────────
# WebAssembly with Vello on the CPU drawing one canvas. `build` compiles the crate for `wasm32-unknown-unknown` and runs
# `wasm-bindgen` over it into `examples/showcase-web/pkg`; `serve` serves that directory.
#
# The build turns on WebAssembly's 128-bit SIMD (`simd128`): Vello on the CPU picks its fast paths by it at compile time and
# is a scalar fallback without it, and the integer renderer's mixing is then several pixels at a time. Every current browser
# has it (Chrome 91, Firefox 89, Safari 16.4); `--no-simd` builds for one that does not.
#
# `--integer` adds the microcontrollers' renderer to the page (`?renderer=integer`), to look at what a chip would draw. It
# is never a fallback, and costs over a megabyte of glyph atlases, so it is not in the usual build.
#
#   nu scripts/web.nu install              # the wasm target and wasm-bindgen's CLI, if missing
#   nu scripts/web.nu build [--debug] [--no-simd] [--integer]
#   nu scripts/web.nu serve [--port 8080]
#   nu scripts/web.nu size                 # the .wasm and the pkg, in bytes
# ──────────────────────────────────────────────────────────────────────────────

const ROOT = path self ..
export const CRATE = "fusuma-showcase-web"
export const TARGET = "wasm32-unknown-unknown"
export const DIR = "examples/showcase-web"
# The wasm-bindgen CLI must be the version of the crate (Cargo.toml of the web showcase pins it with `=`).
export const BINDGEN = "0.2.130"

# The cargo arguments that compile the crate for the web.
export def cargo_args [debug: bool, integer: bool = false]: nothing -> list<string> {
    let profile = if $debug { [] } else { ["--release"] }
    let features = if $integer { ["--features" "integer"] } else { [] }
    ["build" "--target" $TARGET "-p" $CRATE ...$profile ...$features]
}

# The compiler flags of the web build, as cargo reads them from `CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUSTFLAGS`.
export def rustflags [simd: bool]: nothing -> string {
    if $simd { "-Ctarget-feature=+simd128" } else { "" }
}

# Where cargo leaves the .wasm file.
export def wasm_path [debug: bool]: nothing -> string {
    let profile = if $debug { "debug" } else { "release" }
    $"target/($TARGET)/($profile)/($CRATE | str replace --all '-' '_').wasm"
}

# The wasm-bindgen arguments that make the JavaScript glue next to the page.
export def bindgen_args [wasm: string]: nothing -> list<string> {
    [$wasm "--target" "web" "--no-typescript" "--out-dir" $"($DIR)/pkg"]
}

# What is missing to build, as a message, or an empty string.
export def missing [targets: list<string>, has_bindgen: bool]: nothing -> string {
    if $TARGET not-in $targets { return $"the Rust target is missing: rustup target add ($TARGET)" }
    if not $has_bindgen { return "wasm-bindgen is missing: cargo install wasm-bindgen-cli --locked (its version must match the crate's wasm-bindgen)" }
    ""
}

# Installs wasm-bindgen's command line tool when it is not there (CI; a developer has it or follows `missing`).
def "main install" [] {
    if (which wasm-bindgen | is-empty) {
        ^cargo install wasm-bindgen-cli --locked --version $BINDGEN
    }
    ^rustup target add $TARGET
}

def "main build" [--debug, --no-simd, --integer] {
    cd $ROOT
    let installed = rustup target list --installed | lines | str trim
    let problem = missing $installed (which wasm-bindgen | is-not-empty)
    if $problem != "" { error make { msg: $problem } }
    # The page's settings are read when the fonts are built: the sizes of the integer renderer's glyph atlases (made
    # only with `--integer`).
    with-env {
        CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUSTFLAGS: (rustflags (not $no_simd))
        FUSUMA_SETTINGS: ($ROOT | path join $DIR fusuma.toml)
    } {
        ^cargo ...(cargo_args $debug $integer)
    }
    ^wasm-bindgen ...(bindgen_args (wasm_path $debug))
    print -e $"built ($DIR)/pkg"
}

def "main serve" [--port: int = 8080] {
    cd $"($ROOT)/($DIR)"
    print -e $"http://localhost:($port)/index.html"
    ^python3 -m http.server $port
}

def "main size" [] {
    cd $ROOT
    ls $"($DIR)/pkg" | select name size
}

def main [] {
    print "nu scripts/web.nu build | serve | size"
}
