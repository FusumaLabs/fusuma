#!/usr/bin/env nu
# Manual GitHub-hosted arm64 macOS CPU-only evidence; not a native GPU gate.

const TARGET = 'aarch64-apple-darwin'
const COMMAND = ['cargo' 'test' '--locked' '-p' 'fusuma-anim' '--lib' '--target' $TARGET '--' '--nocapture' '--test-threads=1']

export def safe_runner [environment: record, os: string, arch: string, host: string, revision: string] {
    ($environment.GITHUB_ACTIONS? == 'true') and ($environment.RUNNER_ENVIRONMENT? == 'github-hosted') and ($environment.GITHUB_EVENT_NAME? == 'workflow_dispatch') and ($environment.GITHUB_REF? == 'refs/heads/main') and ($environment.RUNNER_OS? == 'macOS') and ($os == 'Darwin') and ($arch == 'arm64') and ($host == $TARGET) and ($revision =~ '^[0-9a-f]{40}$') and ($environment.GITHUB_SHA? == $revision)
}

export def test_result [exit_code: int, stdout: string] {
    let summaries = ($stdout | lines | parse -r '^test result: (?<outcome>ok|FAILED)\. (?<passed>[0-9]+) passed; (?<failed>[0-9]+) failed; (?<ignored>[0-9]+) ignored; (?<measured>[0-9]+) measured; (?<filtered>[0-9]+) filtered out;')
    if ($summaries | length) != 1 { return {status: FAIL, reason: 'missing or ambiguous libtest summary'} }
    let s = $summaries.0
    let pass = $exit_code == 0 and $s.outcome == 'ok' and ($s.passed | into int) > 0 and ($s.failed | into int) == 0 and ($s.ignored | into int) == 0 and ($s.measured | into int) == 0 and ($s.filtered | into int) == 0
    {status: (if $pass { 'PASS' } else { 'FAIL' }), passed: ($s.passed | into int), failed: ($s.failed | into int), ignored: ($s.ignored | into int), measured: ($s.measured | into int), filtered: ($s.filtered | into int)}
}

def checked [program: string, ...args: string] {
    let r = (^$program ...$args | complete)
    if $r.exit_code != 0 { error make {msg: $'($program) failed with exit ($r.exit_code): ($r.stderr)'} }
    $r.stdout | str trim
}

# A configured runner could replace direct native execution with a launcher.
def reject_runner_config [path: string] {
    if ($path | path exists) {
        let config = (open --raw $path | from toml)
        let targets = ($config.target? | default {} | values)
        if ($targets | any {|target| ($target.runner? | is-not-empty) }) {
            error make {msg: $'Cargo runner is not allowed in ($path)'}
        }
    }
}

export def receipt [revision: string, host: string, rustc: string, cargo: string, run_id: string, attempt: string, code: int, stdout: string] {
    {
        schema: 'fusuma-native-mac-focused-v1'
        source_revision: $revision
        evidence_kind: 'github-hosted-macos-arm64-cpu-test'
        host: $host
        rustc_verbose: $rustc
        cargo_version: $cargo
        github_run_id: $run_id
        github_run_attempt: $attempt
        crate: 'fusuma-anim'
        target: $TARGET
        command: $COMMAND
        exit_code: $code
        outcome: (test_result $code $stdout)
        note: 'Focused CPU tests only; not physical GPU, Metal, accessibility, VoiceOver, IME, GUI or full native gate evidence.'
    }
}

def main [] {
    let workspace = ($env.GITHUB_WORKSPACE? | default '')
    if ($workspace | is-empty) { error make {msg: 'GITHUB_WORKSPACE is required'} }
    cd $workspace
    let revision = (checked git rev-parse HEAD)
    let os = (checked uname '-s')
    let arch = (checked uname '-m')
    let rustc = (checked rustc '-vV')
    let hosts = ($rustc | lines | parse 'host: {host}')
    let releases = ($rustc | lines | parse 'release: {release}')
    if ($hosts | length) != 1 or ($releases | length) != 1 or $releases.0.release != '1.90.0' { error make {msg: 'rustc must report exactly one host and the pinned 1.90.0 release'} }
    let host = $hosts.0.host
    if not (safe_runner $env $os $arch $host $revision) { error make {msg: 'Native Mac slice requires a trusted GitHub-hosted macOS arm64 main dispatch and matching source revision and Rust host'} }
    if ((checked git status '--porcelain' '--untracked-files=no') | is-not-empty) { error make {msg: 'Tracked source changes are not allowed'} }
    for key in [RUSTC RUSTC_WRAPPER RUSTC_WORKSPACE_WRAPPER RUSTFLAGS CARGO_ENCODED_RUSTFLAGS CARGO_BUILD_RUSTC CARGO_BUILD_RUSTC_WRAPPER CARGO_BUILD_RUSTC_WORKSPACE_WRAPPER CARGO_BUILD_RUSTFLAGS CARGO_TARGET_AARCH64_APPLE_DARWIN_RUNNER CARGO_TARGET_AARCH64_APPLE_DARWIN_RUSTFLAGS] {
        if (($env | get -o $key | default '') | is-not-empty) { error make {msg: $'Unexpected compiler or target runner override: ($key)'} }
    }
    let cargo_home = ($env.CARGO_HOME? | default ($env.HOME | path join '.cargo'))
    for path in [($workspace | path join '.cargo' 'config') ($workspace | path join '.cargo' 'config.toml') ($cargo_home | path join 'config') ($cargo_home | path join 'config.toml')] { reject_runner_config $path }
    let cargo = (checked cargo '--version')
    if not ($cargo =~ '^cargo 1\.90\.0( |$)') { error make {msg: 'cargo must be the pinned 1.90.0 release'} }
    let dir = ($workspace | path join 'target' 'native-mac-focused')
    if ($dir | path exists) { error make {msg: 'Evidence directory already exists; refusing to overwrite'} }
    mkdir $dir
    let test = (with-env {CARGO_TERM_COLOR: never, CARGO_TARGET_DIR: ($dir | path join 'build')} {
        ^cargo test --locked -p fusuma-anim --lib --target $TARGET -- --nocapture --test-threads=1 | complete
    })
    $test.stdout | save ($dir | path join 'test-stdout.txt')
    $test.stderr | save ($dir | path join 'test-stderr.txt')
    let evidence = (receipt $revision $'os=($os); arch=($arch)' $rustc $cargo ($env.GITHUB_RUN_ID? | default '') ($env.GITHUB_RUN_ATTEMPT? | default '') $test.exit_code $test.stdout)
    $evidence | to json --indent 2 | save ($dir | path join 'receipt.json')
    print ($evidence | to json --indent 2)
    if $evidence.outcome.status != 'PASS' { error make {msg: 'Native Mac focused test did not pass'} }
}
