#!/usr/bin/env nu
# ── Fusuma · test_workflows.nu ────────────────────────────────────
# GitHub and Gitea run the same CI: every workflow exists on both hosts (except
# GitHub's Dependabot auto-merge and Codeberg mirror, and Gitea's actions-update, its Dependabot
# stand-in), the nightlies keep their schedules, the justfile can start each
# nightly on demand, and all scripting is Nushell.

use std/assert
use runner.nu *
use ../ci/deps_update.nu [LOCKFILES]
use ../project.nu [SHELL_BOOTSTRAP]

def root [] { $env.CURRENT_FILE | path dirname | path join ".." ".." }

def workflows [host: string]: nothing -> list<string> {
    ls (root | path join $host "workflows") | get name | path basename | sort
}

def cron [host: string, file: string]: nothing -> list<string> {
    open (root | path join $host "workflows" $file) | get on | get -o schedule | default [] | get cron
}

# The nightly workflows and their UTC schedule on [GitHub, Gitea].
const NIGHTLIES = [[file github gitea];
    ["deps-update.yml" "0 2 * * *" "30 2 * * *"]
    ["security.yml" "0 3 * * *" "0 3 * * *"]
    ["fuzz.yml" "0 4 * * *" "0 4 * * *"]
    ["screenshots.yml" "0 5 * * *" "0 5 * * *"]]

def "test workflows: both hosts have the same workflows" [] {
    let gh = (workflows ".github" | where $it not-in ["auto-merge.yml" "mirror-codeberg.yml" "website.yml"])
    assert equal $gh (workflows ".gitea" | where $it != "actions-update.yml")
}

def "test regression_workflows: web host evidence is equivalent and prerequisites precede compilation" [] {
    let read = {|host| open (root | path join $host workflows web-host.yml) }
    let gh = (do $read '.github')
    let gt = (do $read '.gitea')
    let audit = {|wf|
        $wf.jobs.browser.steps | get -o run | compact | where {|run|
            ( ($run | str starts-with 'cargo ') or ($run | str starts-with 'wasm-bindgen ') or
              ($run | str starts-with 'node --test ') or ($run | str starts-with 'nu scripts/tests/test_web_host.nu') or
              ($run | str starts-with 'nu scripts/ci/web_host.nu') )
        }
    }
    let runs = (do $audit $gh)
    assert equal (do $audit $gt) $runs 'both hosts must build and run the same browser evidence'
    for required in [
        'cargo install wasm-bindgen-cli --version 0.2.130 --locked'
        'nu scripts/tests/test_web_host.nu'
        'nu scripts/ci/web_host.nu preflight'
        'cargo build --locked --release --target wasm32-unknown-unknown -p fusuma-showcase-web --features gpu'
        'cargo build --locked --release --target wasm32-unknown-unknown --target-dir target/audit-web/deadline-target --manifest-path crates/fusuma-platform-web/tests/deadline-browser/Cargo.toml'
        'nu scripts/ci/web_host.nu run'
    ] { assert ($required in $runs) $"missing evidence step: ($required)" }
    let upload = {|wf| $wf.jobs.browser.steps | where {|s| ($s.uses? | default '') | str starts-with 'actions/upload-artifact@' } | first }
    assert equal (do $upload $gt | get with.path) (do $upload $gh | get with.path) 'both hosts retain the same receipts'
    for wf in [$gh $gt] {
        assert ('workflow_dispatch' in ($wf.on | columns)) 'browser evidence remains manually dispatched'
        let steps = $wf.jobs.browser.steps
        let apt = ($steps | enumerate | where {|s| ($s.item.run? | default '') | str starts-with 'nu scripts/ci/apt.nu' } | get index.0)
        let compile = ($steps | enumerate | where {|s| ($s.item.run? | default '') | str starts-with 'cargo ' } | get index.0)
        assert ($apt < $compile) 'system packages precede even cargo install'
        let node = ($steps | where {|s| ($s.uses? | default '') | str starts-with 'actions/setup-node@' } | first)
        assert equal ($node.with.node-version | into string) '24'
        let upload = ($steps | where {|s| ($s.uses? | default '') | str starts-with 'actions/upload-artifact@' } | first)
        assert equal $upload.if 'always()'
        assert equal $upload.with.if-no-files-found 'error'
        assert equal $upload.with.retention-days 7
        assert ($upload.with.path | str contains 'target/audit-web/result.json')
        assert not ($upload.with.path | str contains 'chrome-')
    }
}

def "test workflows: gitea bumps its actions nightly" [] {
    assert equal (cron ".gitea" "actions-update.yml") ["45 2 * * *"]
    assert (root | path join ".github" "dependabot.yml" | path exists) "GitHub uses Dependabot"
}

def "test workflows: the nightlies are scheduled on both hosts" [] {
    for n in $NIGHTLIES {
        assert equal (cron ".github" $n.file) [$n.github] $"GitHub ($n.file)"
        assert equal (cron ".gitea" $n.file) [$n.gitea] $"Gitea ($n.file)"
    }
}

# Every CI caller of the mandatory Nu suite provisions the same exact cliff
# before the gate, under the same condition. No missing-tool skip is allowed.
def "test workflows: quality gates provision pinned git-cliff" [] {
    for host in ['.github' '.gitea'] {
        for file in ['ci.yml' 'deps-update.yml' 'release.yml'] {
            let wf = (open (root | path join $host workflows $file))
            mut count = 0
            for job in ($wf.jobs | values) {
                let steps = ($job.steps? | default [])
                for gate in ($steps | enumerate | where {|s| ($s.item.run? | default '') == 'nu scripts/ci/quality_gate.nu' }) {
                    $count = $count + 1
                    let preceding = ($steps | take $gate.index | where {|s| ($s.run? | default '') == 'nu scripts/ci/ensure_git_cliff.nu' })
                    assert (($preceding | length) == 1) $'($host)/($file): one pinned prerequisite before quality gate'
                    assert equal ($preceding | first | get -o if | default '') ($gate.item.if? | default '') $'($host)/($file): prerequisite condition matches gate'
                }
            }
            assert ($count > 0) $'($host)/($file): quality gate missing'
        }
    }
}

def "test workflows: deps updates cover the fuzz lockfile" [] {
    assert ("fuzz/Cargo.lock" in $LOCKFILES)
}

def "test workflows: deps updates run the full gate before pushing" [] {
    for host in [".github" ".gitea"] {
        let raw = (open --raw (root | path join $host "workflows" "deps-update.yml"))
        assert ($raw | str contains "nu scripts/ci/quality_gate.nu") $"($host) runs the gate"
        assert ($raw | str contains "nu scripts/ci/deps_update.nu update") $"($host) updates via deps_update.nu"
        assert ($raw | str contains "cancel-in-progress: false") $"($host) never cancels mid-push"
    }
}

def "test workflows: an auto-release nightly releases from GitHub only, after the gate" [] {
    let gh = (open --raw (root | path join .github workflows deps-update.yml))
    assert ($gh | str contains "nu scripts/project.nu auto-release") "GitHub reads AUTO_RELEASE"
    assert ($gh | str contains "nu scripts/ci/deps_update.nu upgrade") "GitHub raises the requirements"
    let gate = ($gh | str index-of "nu scripts/ci/quality_gate.nu")
    let release = ($gh | str index-of "nu scripts/ci/deps_update.nu release")
    assert ($gate > 0 and $release > $gate) "the release comes after the gate"
    assert ($gh | str contains "steps.diff.outputs.release != 'true'") "a release run does not also commit the lockfiles"
    let gitea = (open --raw (root | path join .gitea workflows deps-update.yml))
    assert not ($gitea | str contains "deps_update.nu release") "Gitea never makes its own version"
    assert not ($gitea | str contains "deps_update.nu upgrade") "Gitea updates lockfiles only"
}

def "test workflows: every nightly can be started from the justfile" [] {
    let just = (open --raw (root | path join "justfile"))
    for r in ["deps-update-now:" "security-now:" "fuzz-now:" "screenshots-now:" "gh-run workflow" "gitea-run workflow"] {
        assert ($just | str contains $r) $"justfile has ($r)"
    }
}

def "test workflows: the fuzz workflow fuzzes every target" [] {
    # A target has a fuzz_target!; other files there are shared modules.
    let targets = (ls (root | path join "fuzz" "fuzz_targets") | get name
        | where {|f| open --raw $f | decode utf-8 | str contains "fuzz_target!" } | path parse | get stem)
    let manifest = (open (root | path join "fuzz" "Cargo.toml") | get bin | get name | sort)
    assert equal $manifest ($targets | sort) "every fuzz_targets/*.rs is a [[bin]]"
    for host in [".github" ".gitea"] {
        let raw = (open --raw (root | path join $host "workflows" "fuzz.yml"))
        assert ($raw | str contains "nu scripts/ci/fuzz_all.nu") $"($host) fuzzes all targets"
    }
}

# A run step longer than one line is shell logic. Allowed only to install the
# toolchain and Nushell itself (before nu exists); everything else is a nu script.
def "test workflows: run steps call nushell scripts" [] {
    for host in [".github" ".gitea"] {
        for f in (workflows $host) {
            let wf = open (root | path join $host "workflows" $f)
            for job in ($wf.jobs | values) {
                for s in ($job.steps? | default [] | where {|s| ($s.run? | default "" | str trim | lines | length) > 1 }) {
                    let name = $s.name? | default ""
                    assert ($name | str starts-with "Install") $"($host)/($f): '($name)' is shell logic, move it to scripts/*.nu"
                }
            }
        }
    }
}

def "test workflows: every linux job that compiles installs the system packages first" [] {
    let compiles = '(cargo (build|test|check|clippy|publish|zigbuild)|quality_gate|build_release|check_static|fuzz_all|publish_crate|deps_update\.nu (update|upgrade))'
    for host in [".github" ".gitea"] {
        for f in (workflows $host) {
            let wf = open (root | path join $host "workflows" $f)
            for job in ($wf.jobs | transpose name job) {
                let on = $job.job.runs-on? | default "" | into string
                let matrix = $job.job.strategy?.matrix?
                let oses = if ($matrix | describe | str starts-with "record") { $matrix.os? | default [] } else { [] }
                let matrix_uses_ubuntu = if ($oses | describe) == 'string' { $oses | str contains 'ubuntu' } else { $oses | any {|o| $o | str contains 'ubuntu' } }
                let linux = ($on | str contains "ubuntu") or ($on | str contains "matrix.runner") or $matrix_uses_ubuntu
                let runs = $job.job.steps? | default [] | each {|s| $s.run? | default "" }
                let first = $runs | enumerate | where {|r| $r.item =~ $compiles } | get -o index.0
                if not $linux or $first == null { continue }
                let apt = $runs | enumerate | where {|r| $r.item | str contains "scripts/ci/apt.nu" } | get -o index.0
                assert ($apt != null and $apt < $first) $"($host)/($f) ($job.name): run scripts/ci/apt.nu before it compiles"
            }
        }
    }
}

def "test workflows: no shell or python scripts" [] {
    let found = glob ((root) | path join "**" "*.{sh,bash,zsh,py}") --exclude [**/target/** **/.git/**]
        | each {|f| $f | path expand | path relative-to (root | path expand) }
        | where {|f| $f not-in $SHELL_BOOTSTRAP }
    assert equal $found [] "scripting is Nushell only (a pre-nu installer goes in SHELL_BOOTSTRAP)"
}

def "test workflows: each shell bootstrap exists and hands over to nu" [] {
    for f in $SHELL_BOOTSTRAP {
        let text = open --raw (root | path join $f) | decode utf-8
        assert ($text =~ '\bnu\b') $"($f) never runs nu; port it to Nushell"
    }
}

def "test workflows: justfile recipes run in nushell" [] {
    let just = open --raw (root | path join "justfile")
    assert ($just | str contains 'set shell := ["nu", "-c"]')
    assert not ($just =~ '#!/usr/bin/env (sh|bash)') "no sh/bash shebang recipes"
}

def "test workflows: Darling replaces routine native macOS CI" [] {
    let ci = open (root | path join ".github" "workflows" "ci.yml")
    assert equal $ci.jobs.test.if "${{ github.event_name == 'schedule' || !github.event.repository.private || inputs.full_matrix }}"
    let matrix = $ci.jobs.test.strategy.matrix.os
    assert ($matrix | str contains "github.event_name == 'schedule' || inputs.full_matrix")
    assert ($matrix | str contains "|| '[\"windows-latest\"]'")
    assert equal ($ci.on.schedule | length) 1
    assert equal ($ci.on.workflow_dispatch.inputs.full_matrix.type) "boolean"
    assert equal $ci.jobs.test-darling.runs-on 'ubuntu-24.04'
}

def "test workflows: manual github CI runs do not cancel evidence runs" [] {
    let ci = open (root | path join .github workflows ci.yml)
    assert equal $ci.concurrency.group "${{ github.workflow }}-${{ github.event_name }}-${{ github.event_name == 'workflow_dispatch' && github.run_id || github.event.pull_request.number || github.ref }}"
    assert equal $ci.concurrency.cancel-in-progress "${{ github.event_name != 'workflow_dispatch' }}"
}

def "test workflows: the msrv job pins the toolchain from Cargo.toml without a version ref" [] {
    let cargo = open (root | path join Cargo.toml)
    let msrv = $cargo | get -o workspace.package.rust-version | default ($cargo | get -o package.rust-version)
    let step = open (root | path join .github workflows ci.yml) | get jobs.msrv.steps
        | where {|s| ($s | get -o uses | default "") | str starts-with "dtolnay/rust-toolchain" } | first
    # A version ref (@1.90) is something Dependabot bumps; @master + toolchain is not.
    assert equal $step.uses "dtolnay/rust-toolchain@master"
    assert equal ($step.with.toolchain | into string) $msrv
}

def "test workflows: rust toolchain refs are channels Dependabot leaves alone" [] {
    let refs = ls (root | path join .github workflows) | get name | each {|f| open --raw $f | decode utf-8 }
        | str join "\n" | parse --regex 'dtolnay/rust-toolchain@(?<ref>\S+)' | get ref | uniq
    assert equal ($refs | where $it not-in [stable beta nightly master]) []
}

# A download piped into tar cannot be retried once it started (a dropped HTTP/2
# stream failed a musl job); curl saves the archive first and retries it whole.
def "test workflows: no download is piped into tar" [] {
    let piped = [".github" ".gitea"] | each {|h| workflows $h | each {|f| $"($h)/workflows/($f)" } } | flatten
        | where {|f| (open --raw (root | path join $f)) =~ '\|\s*tar\s' }
    assert equal $piped []
}

# Gitea checks the MSRV too, with the same toolchain and commands as GitHub.
def "test workflows: gitea checks the msrv like github" [] {
    let gh = open (root | path join .github workflows ci.yml) | get jobs.msrv.steps
    let gt = open (root | path join .gitea workflows ci.yml) | get jobs.msrv.steps
    let msrv = $gh | where {|s| ($s.with?.toolchain? | default null) != null } | first | get with.toolchain | into string
    let install = $gt | where {|s| ($s.name? | default "") starts-with "Install Rust" } | first
    assert ($install.run | str contains $"--default-toolchain ($msrv) ") "gitea installs the msrv toolchain"
    let checks = {|steps| $steps | where {|s| ($s.run? | default "") starts-with "cargo " } | get run }
    assert equal (do $checks $gt) (do $checks $gh)
}

def main [] { run-tests }
