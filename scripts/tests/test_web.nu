#!/usr/bin/env nu
# ── Fusuma · test_web.nu ──────────────────────────────────────────
# The web showcase's build: the arguments, the paths and what is reported missing.

use std/assert
use runner.nu *
use ../web.nu [cargo_args wasm_path bindgen_args missing rustflags cargo_path worker_config has_cloudflare worker_headers]

def "test web: the release build targets wasm and the crate" [] {
    assert equal (cargo_args false) ["build" "--target" "wasm32-unknown-unknown" "-p" "fusuma-showcase-web" "--release"]
    assert equal (cargo_args true) ["build" "--target" "wasm32-unknown-unknown" "-p" "fusuma-showcase-web"]
}

def "test web: cargo's directory comes first on the PATH, once" [] {
    assert equal (cargo_path "/home/ci" ["/usr/bin" "/bin"]) ["/home/ci/.cargo/bin" "/usr/bin" "/bin"]
    assert equal (cargo_path "/home/ci" ["/usr/bin" "/home/ci/.cargo/bin"]) ["/home/ci/.cargo/bin" "/usr/bin"]
}

def "test web: the build turns SIMD on unless told not to" [] {
    assert equal (rustflags true) "-Ctarget-feature=+simd128"
    assert equal (rustflags false) ""
}

def "test web: the wasm file is where cargo puts it" [] {
    assert equal (wasm_path false) "target/wasm32-unknown-unknown/release/fusuma_showcase_web.wasm"
    assert equal (wasm_path true) "target/wasm32-unknown-unknown/debug/fusuma_showcase_web.wasm"
}

def "test web: bindgen writes the glue into the page's pkg directory" [] {
    let a = bindgen_args "x.wasm"
    assert equal ($a | first) "x.wasm"
    assert ("examples/showcase-web/pkg" in $a)
    assert ("web" in $a)
}

def "test web: a missing target or tool is named" [] {
    assert ((missing ["x86_64-unknown-linux-gnu"] true) | str contains "rustup target add wasm32-unknown-unknown")
    assert ((missing ["wasm32-unknown-unknown"] false) | str contains "wasm-bindgen")
    assert equal (missing ["wasm32-unknown-unknown"] true) ""
}

def "test web: the bindgen version is the one the crate pins" [] {
    use ../web.nu [BINDGEN]
    let manifest = open examples/showcase-web/Cargo.toml
    assert ($manifest.dependencies.wasm-bindgen | str contains $BINDGEN)
}

def "test web: publishing mirrors a staged copy into the demo folder only" [] {
    use ../web.nu [publish_args PUBLISH_TARGET PUBLISH_DIR page_files has_key]
    let a = (publish_args /tmp/k /tmp/stage false)
    assert ("--delete" in $a)
    assert ("--chmod=D755,F644" in $a) "a 0700 staging folder must not become the published folder's mode"
    assert (not ("F644" in $a)) "the comma of the mode list is quoted, or nu splits it into a second argument"
    assert equal ($a | last 2) ["/tmp/stage/" $"($PUBLISH_TARGET):($PUBLISH_DIR)/"]
    assert equal $PUBLISH_DIR "demo" "the website's own deploy leaves demo/ alone, nothing else"
    assert (not ("--dry-run" in $a))
    assert ("--dry-run" in (publish_args /tmp/k /tmp/stage true))
    assert ("pkg/fusuma_showcase_web_bg.wasm" in (page_files))
    assert (has_key "-----BEGIN OPENSSH PRIVATE KEY-----\nx")
    assert (not (has_key "  "))
}

def "test web: the Worker serves the staged folder on the demo route of fusuma.org" [] {
    let c = (worker_config "/tmp/stage")
    assert equal $c.name "fusuma-demo"
    assert equal $c.assets.directory "/tmp/stage"
    assert equal $c.routes [{ pattern: "fusuma.org/demo*", zone_name: "fusuma.org" }]
}

def "test web: the Cloudflare copy needs both variables, trimmed" [] {
    assert equal (has_cloudflare {}) false
    assert equal (has_cloudflare { CLOUDFLARE_API_TOKEN: "t" }) false
    assert equal (has_cloudflare { CLOUDFLARE_API_TOKEN: "t", CLOUDFLARE_ACCOUNT_ID: " \n" }) false
    assert equal (has_cloudflare { CLOUDFLARE_API_TOKEN: "t", CLOUDFLARE_ACCOUNT_ID: "a\n" }) true
}

def "test web: the glue and the wasm are cached for minutes, not for a year" [] {
    let h = (worker_headers)
    assert ($h | str starts-with "/demo/pkg/*\n")
    assert ($h | str contains "max-age=600")
    assert (not ($h | str contains "immutable")) "their names do not change with the build"
}
