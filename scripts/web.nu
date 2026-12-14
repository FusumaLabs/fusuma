#!/usr/bin/env nu
# ──────────────────────────────────────────────────────────────────────────────
# Fusuma — the showcase in a web page (examples/showcase-web)
# ──────────────────────────────────────────────────────────────────────────────
# WebAssembly with sumie drawing one canvas. `build` compiles the crate for `wasm32-unknown-unknown` and runs
# `wasm-bindgen` over it into `examples/showcase-web/pkg`; `serve` serves that directory.
#
# The build turns on WebAssembly's 128-bit SIMD (`simd128`), which the compiler uses where it can. Every current browser
# has it (Chrome 91, Firefox 89, Safari 16.4); `--no-simd` builds for one that does not.
#
#   nu scripts/web.nu install              # the wasm target and wasm-bindgen's CLI, if missing
#   nu scripts/web.nu build [--debug] [--no-simd]
#   nu scripts/web.nu serve [--port 8080]
#   nu scripts/web.nu size                 # the .wasm and the pkg, in bytes
#   nu scripts/web.nu publish [--dry-run]  # copy the built page to the web container, the backup host (needs DEPLOY_SSH_KEY)
#   nu scripts/web.nu cloudflare [--dry-run]  # publish the page as the Worker fusuma-demo on fusuma.org/demo (needs CLOUDFLARE_API_TOKEN and CLOUDFLARE_ACCOUNT_ID)
# ──────────────────────────────────────────────────────────────────────────────

const ROOT = path self ..
export const CRATE = "fusuma-showcase-web"
export const TARGET = "wasm32-unknown-unknown"
export const DIR = "examples/showcase-web"
# The wasm-bindgen CLI must be the version of the crate (Cargo.toml of the web showcase pins it with `=`).
export const BINDGEN = "0.2.130"

# The cargo arguments that compile the crate for the web.
export def cargo_args [debug: bool]: nothing -> list<string> {
    let profile = if $debug { [] } else { ["--release"] }
    ["build" "--target" $TARGET "-p" $CRATE ...$profile]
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

# The PATH with cargo's directory first: a runner's shell for a job does not read the profile that puts it there.
export def cargo_path [home: string, path: list<string>]: nothing -> list<string> {
    $path | where {|p| $p != ($home | path join .cargo bin) } | prepend ($home | path join .cargo bin)
}

# Installs Rust (rustup, the minimal profile) when the machine has none, then wasm-bindgen's command line tool when it is
# not there (CI; a developer has them or follows `missing`).
def "main install" [] {
    with-env { PATH: (cargo_path $env.HOME $env.PATH) } {
        if (which cargo | is-empty) {
            ^sh -c "curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal"
        }
        if (which wasm-bindgen | is-empty) {
            ^cargo install wasm-bindgen-cli --locked --version $BINDGEN
        }
        ^rustup target add $TARGET
    }
}

# `--gpu`: sumie's GPU engine on WebGPU too (the CPU when the browser has none, or with `?renderer=cpu`).
def "main build" [--debug, --no-simd, --gpu] {
    cd $ROOT
    with-env { PATH: (cargo_path $env.HOME $env.PATH) } {
        let installed = rustup target list --installed | lines | str trim
        let problem = missing $installed (which wasm-bindgen | is-not-empty)
        if $problem != "" { error make { msg: $problem } }
        with-env { CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUSTFLAGS: (rustflags (not $no_simd)) } {
            ^cargo ...(cargo_args $debug) ...(if $gpu { ["--features" "gpu"] } else { [] })
        }
        ^wasm-bindgen ...(bindgen_args (wasm_path $debug))
    }
    print -e $"built ($DIR)/pkg"
}

# Where the built page is published: the web container behind fusuma.org. Its `deploy` user may only run rsync inside
# the web root (rrsync), so the destination is relative to it. The site itself is published by the fusuma-website
# repository, which leaves `demo/` alone.
export const PUBLISH_TARGET = "deploy@192.168.1.206"
export const PUBLISH_DIR = "demo"

# True when a private key looks like one (a secret that is not set arrives empty).
export def has_key [key: string]: nothing -> bool {
    ($key | str trim | str starts-with "-----BEGIN")
}

# The rsync arguments that mirror a staged copy of the page into the published folder.
export def publish_args [key_file: string, stage: string, dry_run: bool]: nothing -> list<string> {
    let ssh = $"ssh -i ($key_file) -o BatchMode=yes -o StrictHostKeyChecking=accept-new"
    # --chmod: the staging folder made by mktemp is 0700, and rsync -a would copy that onto the published folder,
    # which the web server (another user) can then no longer read: 403/404 for the whole page.
    [-a --delete "--chmod=D755,F644"] | append (if $dry_run { [--dry-run --itemize-changes] } else { [] }) | append [-e $ssh $"($stage)/" $"($PUBLISH_TARGET):($PUBLISH_DIR)/"]
}

# The files of the page, relative to the showcase directory, that must exist before publishing.
export def page_files []: nothing -> list<string> {
    ["index.html" "pkg/fusuma_showcase_web.js" "pkg/fusuma_showcase_web_bg.wasm"]
}

def "main publish" [--dry-run] {
    cd $ROOT
    let key = ($env | get -o DEPLOY_SSH_KEY | default "")
    if not (has_key $key) { error make --unspanned { msg: "DEPLOY_SSH_KEY is not set (a repository secret: the private key of the deploy user)" } }
    let gone = (page_files | where {|f| not ($"($DIR)/($f)" | path exists) })
    if ($gone | is-not-empty) { error make --unspanned { msg: $"not built: ($gone | str join ', ') \(nu scripts/web.nu build)" } }
    let stage = (mktemp --directory -t fusuma-demo.XXXXXX)
    let key_file = (mktemp -t deploy-key.XXXXXX)
    let result = (try {
        cp $"($DIR)/index.html" $stage
        cp --recursive $"($DIR)/pkg" $stage
        $"($key | str trim)\n" | save --force $key_file
        chmod 600 $key_file
        ^rsync ...(publish_args $key_file $stage $dry_run)
        ""
    } catch {|e| $e.msg })
    rm --force $key_file
    rm --recursive --force $stage
    if $result != "" { error make --unspanned { msg: $"publishing failed: ($result)" } }
    if not $dry_run {
        let host = ($PUBLISH_TARGET | split row "@" | last)
        let status = (http get --full --allow-errors $"http://($host)/($PUBLISH_DIR)/" | get status)
        if $status != 200 { error make --unspanned { msg: $"published, but the page answers ($status)" } }
        print -e $"published to ($PUBLISH_TARGET):($PUBLISH_DIR), the page answers 200"
    }
}

# The Worker that serves the page: static assets from the staged folder (which holds `demo/`), on the route
# fusuma.org/demo*. The site around it is another Worker (fusuma-website) on the custom domain; a route is more
# specific than that, so the page keeps its own deploy.
export def worker_config [assets: string]: nothing -> record {
    {
        name: "fusuma-demo"
        compatibility_date: "2026-01-01"
        assets: { directory: $assets }
        routes: [{ pattern: "fusuma.org/demo*", zone_name: "fusuma.org" }]
    }
}

# The `_headers` file of the Worker: the glue and the wasm keep their names from one build to the next, so they are kept ten minutes and
# may be shown for a day while a fresh copy is fetched; a page that loads a stale wasm with new glue would not start.
export def worker_headers []: nothing -> string {
    "/demo/pkg/*\n  Cache-Control: public, max-age=600, stale-while-revalidate=86400\n  X-Content-Type-Options: nosniff\n"
}

# True when both Cloudflare variables are set after trimming.
export def has_cloudflare [env_vars: record]: nothing -> bool {
    ["CLOUDFLARE_API_TOKEN" "CLOUDFLARE_ACCOUNT_ID"] | all {|k| ($env_vars | get -o $k | default "" | into string | str trim | is-not-empty) }
}

def "main cloudflare" [--dry-run] {
    cd $ROOT
    if not (has_cloudflare $env) { print -e "Cloudflare secrets are not set: skipping the Cloudflare copy"; return }
    let gone = (page_files | where {|f| not ($"($DIR)/($f)" | path exists) })
    if ($gone | is-not-empty) { error make --unspanned { msg: $"not built: ($gone | str join ', ') \(nu scripts/web.nu build)" } }
    let stage = (mktemp --directory -t fusuma-worker.XXXXXX)
    let result = (try {
        mkdir $"($stage)/($PUBLISH_DIR)"
        cp $"($DIR)/index.html" $"($stage)/($PUBLISH_DIR)"
        cp --recursive $"($DIR)/pkg" $"($stage)/($PUBLISH_DIR)"
        worker_headers | save --force $"($stage)/_headers"
        let config = $"($stage)/wrangler.json"
        worker_config $"($stage)" | to json | save --force $config
        let cf = ($env | select CLOUDFLARE_API_TOKEN CLOUDFLARE_ACCOUNT_ID | items {|k, v| [$k ($v | into string | str trim)] } | into record)
        with-env $cf { ^npx -y wrangler@latest deploy --config $config ...(if $dry_run { [--dry-run] } else { [] }) }
        ""
    } catch {|e| $e.msg })
    rm --recursive --force $stage
    if $result != "" { error make --unspanned { msg: $"publishing to Cloudflare failed: ($result)" } }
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
    print "nu scripts/web.nu build | serve | size | publish | cloudflare"
}
