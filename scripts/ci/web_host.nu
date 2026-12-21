#!/usr/bin/env nu
# Exact-source preflight, build provenance and receipt policy for the browser
# fixture. The fixture-scoped JavaScript adapter owns only Chromium/CDP and its
# loopback server. This script never builds or installs anything.

const ROOT = (path self | path dirname | path join .. .. | path expand)
const OUT = 'target/audit-web'
const ADAPTER = 'crates/fusuma-platform-web/tests/host-browser/remote-browser.mjs'
export const ARTIFACTS = [
    'examples/showcase-web/pkg/fusuma_showcase_web.js'
    'examples/showcase-web/pkg/fusuma_showcase_web_bg.wasm'
    'target/audit-web/deadline/pkg/fusuma_web_deadline_browser_regression.js'
    'target/audit-web/deadline/pkg/fusuma_web_deadline_browser_regression_bg.wasm'
]
export const CASES = [host_ready cpu_suite chromium_accessibility_tree browser_trusted_outside_backspace deadline_private_module]
export const CPU_STEPS = [
    'CPU host ready' 'semantic text inputs have durable names' 'semantic input focus'
    'synthetic semantic composition routed once' 'synthetic hidden textarea composition commits once'
    'canvas owns navigation keys' 'canvas pointer refocuses field after outside focus'
    'touch dispatch refocuses field after outside focus' 'outside input keeps edit keys'
    'outside input keeps focus after redraw'
]

def fail [message: string] { error make {msg: $"UNVERIFIED: ($message)"} }

export def source-valid [source: record] {
    ( (($source | get -o expected | default '') =~ '^[0-9a-f]{40}$') and
      (($source | get -o actual) == ($source | get -o expected)) and
      (($source | get -o status) == '') )
}

export def preflight-valid [before: record, source: record, run_id: string, attempt: string] {
    ( (source-valid $source) and ($run_id =~ '^\d+$') and ($attempt =~ '^\d+$') and
      (($before | get -o schema) == 1) and (($before | get -o source) == $source) and
      (($before | get -o run_id) == $run_id) and (($before | get -o attempt) == $attempt) )
}

export def browser-run-valid [report: record, run_id: string, attempt: string] {
    ( ($run_id =~ '^\d+$') and ($attempt =~ '^\d+$') and
      (($report | get -o run_id) == $run_id) and (($report | get -o attempt) == $attempt) )
}

export def artifacts-valid [before: list, after: list] {
    try {
        ( (($before | length) == ($ARTIFACTS | length)) and
          (($before | get path | sort) == ($ARTIFACTS | sort)) and
          ($before == $after) and ($before | all {|item| $item.sha256 =~ '^[0-9a-f]{64}$' }) )
    } catch { false }
}

# Validate the complete receipt again on the Nu side. Skips, extra/missing
# cases, malformed/partial CPU results or browser console errors cannot pass.
export def browser-valid [report: record] {
    try {
        if ( $report.schema != 1 or $report.outcome != 'pass' or
            (($report.browserErrors | describe) !~ '^list') or ($report.browserErrors | is-not-empty) ) { return false }
        if (($report.cases | columns | sort) != ($CASES | sort)) { return false }
        if not ($CASES | all {|name| ($report.cases | get $name | get outcome) == 'pass' }) { return false }
        let cpu = $report.cpu
        if $cpu.outcome != 'pass' or $cpu.aborted != false or (($cpu.steps | length) != ($CPU_STEPS | length)) { return false }
        if (($cpu.steps | get name) != $CPU_STEPS) or not ($cpu.steps | all {|step| $step.outcome == 'pass' }) { return false }
        if $cpu.steps.0.detail.renderer != 'sumie' or ($cpu.steps.0.detail.textFieldFid !~ '^\d+$') { return false }
        if not ($report.ax | any {|node|
            ( (($node | get -o ignored) == false) and (($node | get -o role.value) == 'textbox') and
              ($node | get -o name.value | default '' | str trim | is-not-empty) )
        }) { return false }
        if $report.deadline.state != 'pass' or not ($report.deadline.text | str starts-with 'PASS:') { return false }
        let key = $report.trustedKey
        if $key.outsideValue != 'ab' or $key.hostBefore != $key.hostAfter or $key.outsideFocused != true or $key.trustedBackspace != true { return false }
        true
    } catch { false }
}

def command [name: string, args: list<string>] {
    let result = (do { ^$name ...$args } | complete)
    if $result.exit_code != 0 { fail $"($name) failed: ($result.stderr | str trim)" }
    $result.stdout | str trim
}

def source-state [] {
    {expected: ($env | get -o GITHUB_SHA | default ''), actual: (command git [rev-parse HEAD]),
     status: (command git [status --porcelain=v1 --untracked-files=all])}
}

def tools [] {
    let node = (command node [--version])
    let major = (try { $node | str replace 'v' '' | split row '.' | first | into int } catch { 0 })
    if $major < 22 { fail 'Node 22+ is required for the browser fixture' }
    let bindgen = (command wasm-bindgen [--version])
    if $bindgen != 'wasm-bindgen 0.2.130' { fail 'wasm-bindgen 0.2.130 is required' }
    if 'wasm32-unknown-unknown' not-in (command rustup [target list --installed] | lines | str trim) { fail 'wasm target missing' }
    let browsers = ([google-chrome google-chrome-stable chromium chromium-browser] | each {|name| which $name } | flatten)
    if ($browsers | is-empty) { fail 'Chromium executable not found' }
    let browser = $browsers.0.path
    {nu: (command nu [--version]), node: $node, rust: (command rustc [--version]), cargo: (command cargo [--version]), bindgen: $bindgen,
     browser: $browser, browser_version: (command $browser [--version])}
}

def artifacts [] {
    $ARTIFACTS | each {|file| {path: $file, sha256: (open --raw $file | hash sha256)} }
}

def 'main preflight' [] {
    cd $ROOT
    mkdir $OUT
    let source = (source-state)
    let run_id = ($env | get -o GITHUB_RUN_ID | default '')
    let attempt = ($env | get -o GITHUB_RUN_ATTEMPT | default '')
    if not (source-valid $source) or ($run_id !~ '^\d+$') or ($attempt !~ '^\d+$') { fail 'clean dispatched source and workflow identity required' }
    {schema: 1, source: $source, run_id: $run_id, attempt: $attempt, tools: (tools)} | to json -r | save --force $'($OUT)/preflight.json'
}

def 'main run' [] {
    cd $ROOT
    mkdir $OUT
    let run_id = ($env | get -o GITHUB_RUN_ID | default '')
    let attempt = ($env | get -o GITHUB_RUN_ATTEMPT | default '')
    let before = (open $'($OUT)/preflight.json')
    let current = (source-state)
    if not (preflight-valid $before $current $run_id $attempt) { fail 'pre-build source/workflow provenance mismatched' }
    if $before.tools != (tools) { fail 'tool versions changed since preflight' }
    let built = (artifacts)
    if not (artifacts-valid $built $built) { fail 'build artifacts missing or malformed' }
    let execution = (do { ^node $ADAPTER $before.tools.browser } | complete)
    let browser_path = $'($OUT)/browser.json'
    let browser = if ($browser_path | path exists) { open $browser_path } else { {} }
    let final_source = (source-state)
    let final_artifacts = (artifacts)
    let passed = ( ($execution.exit_code == 0) and (preflight-valid $before $final_source $run_id $attempt) and
        (artifacts-valid $built $final_artifacts) and ($before.tools == (tools)) and
        (browser-run-valid $browser $run_id $attempt) and (browser-valid $browser) )
    {schema: 1, outcome: (if $passed { 'pass' } else { 'fail' }), source: $current.actual, preflight: $before,
     artifacts: $built, browser_exit: $execution.exit_code, browser_stderr: $execution.stderr, browser: $browser} |
        to json -r | save --force $'($OUT)/result.json'
    if not $passed { fail 'browser, provenance or artifact validation failed; see result.json' }
}

def main [] { fail 'usage: nu scripts/ci/web_host.nu preflight|run' }
