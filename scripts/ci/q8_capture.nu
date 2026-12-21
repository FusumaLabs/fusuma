#!/usr/bin/env nu
# Offline Q8 diagnostic. Run only as PID 1 in the networkless, read-only container described in
# docs/plans/Q8-REMOTE-DIAGNOSTIC.md. This is recorded evidence, not a signed build attestation.
const BASE = '9638f855b75f09320fd9c8208ebb625d967a2b66'
const Q8 = '00a236d6d4cf85cc2ef2ca208366a905d2a5777c'
const FIXTURE = 'crates/sumie/tests/shadow_uniform_snapshot.rs'
const FIXTURE_HASH = 'f21f4ace542506c4f779785214fa26d23cf40794e68eee5ede34f8e2b0c429c5'
const GIB = 1073741824

def fail [s: string] { error make {msg: $"Q8 diagnostic: ($s)"} }

def sha [path: string] { open --raw $path | hash sha256 }

# glob includes dot files and does not follow symlinks. Retain every path, mode, symlink target
# and file hash, sorted deterministically; do not include timestamps or host inode numbers.
export def snapshot [root: string, dest: string] {
    let root = ($root | path expand --strict)
    let paths = (glob ($root | path join '**/*') | where {|p| $p != $root } | sort)
    let entries = ($paths | each {|p|
        let meta = (ls -laD $p | first)
        let rel = ($p | str substring (($root | str length) + 1)..)
        match $meta.type {
            'file' => { {path: $rel, kind: 'file', mode: $meta.mode, sha256: (sha $p)} }
            'dir' => { {path: $rel, kind: 'dir', mode: $meta.mode} }
            'symlink' => { {path: $rel, kind: 'symlink', mode: $meta.mode, target: $meta.target} }
            _ => { fail $"unsupported input: ($p)" }
        }
    })
    $entries | to json --raw | save --raw $dest
    sha $dest
}

# Reject absent, duplicate, wrong-target and non-file executable records. The caller additionally
# enforces that this artifact belongs to its unique target directory.
export def select-artifact [messages: string] {
    let hits = ($messages | lines | each {|line| try { $line | from json } catch { null } }
        | compact | where {|m| ($m.reason? == 'compiler-artifact') and ($m.target.name? == 'shadow_uniform_snapshot') and ($m.target.kind? == ['test']) and ($m.executable? != null) })
    if ($hits | length) != 1 { fail $"expected exactly one test executable, found ($hits | length)" }
    let path = ($hits | first | get executable)
    if ($path | path type) != 'file' { fail 'artifact is not an existing file' }
    $path
}

export def enough [bytes: int, floor: int] { $bytes >= $floor }

def free-bytes [path: string] {
    let r = (do { ^df --output=avail -B1 -- $path } | complete)
    if $r.exit_code != 0 { fail 'df failed' }
    try { $r.stdout | lines | last | str trim | into int } catch { fail 'unparseable df output' }
}

# External commands are given only this explicit environment, not the runner's inherited variables.
export def execute [argv: list<string>, cwd: string, process_env: record] {
    let args = ($process_env | transpose key value | each {|kv| $"($kv.key)=($kv.value)" })
    try { do { cd $cwd; ^env -i ...$args ...$argv } | complete } catch {|err|
        {stdout: '', stderr: $"launch error: ($err.msg)", exit_code: -1}
    }
}

# Run one command in a job while PID 1 itself samples the disk. Namespace init cannot reliably be
# SIGKILLed by a child in the same PID namespace. On low disk PID 1 raises an error and exits; the
# container runtime must tear down all descendants. The mailbox tag is private to this sequential
# runner. A stopped process has incomplete output. Synthetic tests cannot prove container teardown.
export def supervise [work: closure, probe: closure, floor: int, guardlog: string, interval: duration] {
    let worker = (job spawn {
        let result = (do $work)
        $result | job send --tag 8208 0
    })
    loop {
        let free = (try { do $probe } catch { 0 })
        $"(date now | format date '%+') ($free)\n" | save --append --raw $guardlog
        if not (enough $free $floor) { fail 'disk floor crossed or df failed during command' }
        let message = (try { {arrived: true, value: (job recv --tag 8208 --timeout $interval)} } catch { {arrived: false} })
        if $message.arrived { return $message.value }
        if (job list | where id == $worker | is-empty) {
            # The worker may send between the timeout and job-list read.
            let final = (try { {arrived: true, value: (job recv --tag 8208 --timeout 0sec)} } catch { {arrived: false} })
            if $final.arrived { return $final.value }
            fail 'command job ended without a result'
        }
    }
}

# This runner must be PID 1 in an isolated container. Its two-second guard is not a hard quota.
def guarded [name: string, argv: list<string>, cwd: string, process_env: record, out: string] {
    let logs = ($out | path join logs)
    let prefix = ($logs | path join $name)
    {argv: $argv, cwd: $cwd, environment: $process_env} | to json --indent 2 | save --raw $"($prefix).command.json"
    if not (enough (free-bytes $out) (16 * $GIB)) { fail $"disk floor crossed before ($name)" }
    let guardlog = $"($prefix).guard.log"
    let result = (supervise { execute $argv $cwd $process_env } { free-bytes $out } (16 * $GIB) $guardlog 2sec)
    $result.stdout | save --raw $"($prefix).stdout"
    $result.stderr | save --raw $"($prefix).stderr"
    $"($result.exit_code)\n" | save --raw $"($prefix).status"
    if $result.exit_code != 0 { fail $"($name) failed with exit ($result.exit_code)" }
    $result.stdout
}

# A trusted Git archive is safe to extract only after rejecting all links, submodules, unusual
# names and modes. Git itself disallows '.' and '..' tree names. This is deliberately strict.
export def validate-tree [listing: string] {
    for line in ($listing | lines) {
        if $line !~ '^(100644|100755) blob [0-9a-f]{40}\t[A-Za-z0-9_./ -]+$' {
            fail $"unsafe Git tree entry: ($line)"
        }
        let path = ($line | split row "\t" | last)
        if (($path | split row '/') | any {|part| $part in ['' '.' '..'] }) {
            fail $"unsafe Git tree path: ($path)"
        }
    }
    true
}

def main [--repo: string, --candidate: string, --out: string, --seed-cargo-home: string, --image-digest: string] {
    if $nu.pid != 1 { fail 'must run as PID 1 in the dedicated Docker container' }
    if $candidate !~ '^[0-9a-f]{40}$' { fail 'candidate must be a full lowercase commit ID' }
    if $image_digest !~ '^sha256:[0-9a-f]{64}$' { fail 'invalid image ID' }
    let repo = ($repo | path expand --strict)
    let seed = ($seed_cargo_home | path expand --strict)
    let out = ($out | path expand --no-symlink)
    if not (enough (free-bytes ($out | path dirname)) (20 * $GIB)) { fail 'need 20 GiB free before starting' }
    mkdir --fail-if-exists $out
    let logs = ($out | path join logs)
    let tmp = ($out | path join tmp)
    let home = ($out | path join home)
    mkdir $logs $tmp $home
    let process_env = {
        PATH: '/opt/cargo/bin:/usr/bin:/bin', HOME: $home, RUSTUP_HOME: '/opt/rustup'
        CARGO_HOME: ($out | path join seed-copy), CARGO_NET_OFFLINE: 'true'
        CARGO_INCREMENTAL: '0', CARGO_PROFILE_RELEASE_DEBUG: '0'
        TZ: 'UTC', LC_ALL: 'C', TMPDIR: $tmp, SOURCE_DATE_EPOCH: '0'
    }
    $process_env | to json --indent 2 | save --raw ($out | path join environment.json)
    $image_digest | save --raw ($out | path join image-digest.txt)
    let tool_head = (guarded tool-head [git rev-parse HEAD] $repo $process_env $out | str trim)
    let status = (guarded tool-status [git status --porcelain=v1 --untracked-files=all] $repo $process_env $out)
    if not ($status | str trim | is-empty) { fail 'tool checkout must be clean, including untracked files' }
    let tool_dir = ($out | path join tools)
    mkdir $tool_dir
    for tool in ['scripts/ci/q8_capture.nu' 'scripts/shadow_uniform_compare.nu' 'scripts/tests/test_shadow_uniform_compare.nu'] {
        let dest = ($tool_dir | path join $tool)
        mkdir ($dest | path dirname)
        cp ($repo | path join $tool) $dest
    }
    snapshot $tool_dir ($out | path join tool-manifest.json) | ignore
    guarded candidate-ancestor [git merge-base --is-ancestor $Q8 $candidate] $repo $process_env $out | ignore
    guarded copy-seed [cp -a $seed $process_env.CARGO_HOME] $repo $process_env $out | ignore
    let rustc = (guarded rustc-version [rustc -vV] $repo $process_env $out | str trim)
    let host = ($rustc | lines | where {|line| $line | str starts-with 'host: ' } | first | str replace 'host: ' '')
    guarded cargo-version [cargo -vV] $repo $process_env $out | ignore
    let machine = (guarded machine [uname -a] $repo $process_env $out | str trim)
    mut records = {}
    for item in [{label: baseline, commit: $BASE} {label: candidate, commit: $candidate}] {
        let label = $item.label
        let dir = ($out | path join $label)
        let src = ($dir | path join source)
        mkdir $src
        let listing = (guarded $"($label)-tree" [git ls-tree -r --full-tree $item.commit] $repo $process_env $out)
        validate-tree $listing | ignore
        let archive = ($dir | path join source.tar)
        guarded $"($label)-archive" [git archive --format=tar $"--output=($archive)" $item.commit] $repo $process_env $out | ignore
        guarded $"($label)-extract" [tar -xf $archive -C $src] $repo $process_env $out | ignore
        let fixture = ($src | path join $FIXTURE)
        if $label == 'baseline' and not ($fixture | path exists) {
            mkdir ($fixture | path dirname)
            cp ($repo | path join $FIXTURE) $fixture
        }
        if (sha $fixture) != $FIXTURE_HASH { fail $"($label) fixture differs from comparator pin" }
        let source_hash = (snapshot $src ($dir | path join source-manifest.json))
        let vendor = ($dir | path join vendor)
        let config = ($dir | path join vendor.toml)
        let vendor_stdout = (guarded $"($label)-vendor" [cargo vendor --locked --offline $vendor] $src $process_env $out)
        $vendor_stdout | save --raw $config
        let vendor_hash = (snapshot $vendor ($dir | path join vendor-manifest.json))
        let build_env = ($process_env | upsert CARGO_HOME ($dir | path join clean-cargo-home) | upsert CARGO_TARGET_DIR ($dir | path join target))
        mkdir $build_env.CARGO_HOME
        let build_rustc = (guarded $"($label)-rustc-version" [rustc -vV] $src $build_env $out | str trim)
        if $build_rustc != $rustc { fail 'source trees resolved different toolchains' }
        let build = (guarded $"($label)-build" [cargo --config $config test --locked --offline --release --jobs 2 -p sumie --test shadow_uniform_snapshot --no-run --message-format=json] $src $build_env $out)
        let artifact = (select-artifact $build | path expand --strict)
        if not ($artifact | str starts-with $"($build_env.CARGO_TARGET_DIR)/") { fail 'artifact outside unique target directory' }
        let executable = ($dir | path join shadow_uniform_snapshot)
        cp $artifact $executable
        if (sha $artifact) != (sha $executable) { fail 'copied executable differs' }
        if (snapshot $src ($dir | path join source-after.json)) != $source_hash { fail 'source changed during build' }
        if (snapshot $vendor ($dir | path join vendor-after.json)) != $vendor_hash { fail 'vendor changed during build' }
        let record = {
            source_commit: $item.commit, source_tree_sha256: $source_hash, fixture_path: $fixture, fixture_sha256: $FIXTURE_HASH
            executable_path: $executable, executable_sha256: (sha $executable), rustc_verbose: $rustc, target: $host
            features: 'default features; no explicit features', profile: release
            command: './shadow_uniform_snapshot capture_uniform_shadows_for_exact_comparison --exact --ignored --nocapture'
            machine: $"image=($image_digest); uname=($machine)", negative_control: false
        }
        $records = ($records | upsert $label $record)
    }
    mut captures = {}
    for item in [{label: baseline, origin: baseline} {label: candidate, origin: candidate} {label: negative, origin: candidate}] {
        let original = ($records | get $item.origin)
        let capture_env = if $item.label == 'negative' { $process_env | upsert SUMIE_SHADOW_NEGATIVE_CONTROL '1' } else { $process_env }
        let cwd = ($original.executable_path | path dirname)
        guarded $"($item.label)-capture" ['./shadow_uniform_snapshot' capture_uniform_shadows_for_exact_comparison --exact --ignored --nocapture] $cwd $capture_env $out | ignore
        let capture = ($logs | path join $"($item.label)-capture.stdout")
        let record = ($original | upsert capture_path $capture | upsert capture_sha256 (sha $capture) | upsert negative_control ($item.label == 'negative'))
        $captures = ($captures | upsert $item.label $record)
    }
    let manifest = {schema: 1, width: 40, height: 40, formats: [rgba8 rgb565], frames_per_format: 144, probe_encoding: rgba8, baseline: $captures.baseline, candidate: $captures.candidate, negative: $captures.negative}
    let manifest_path = ($out | path join manifest.json)
    $manifest | to json --indent 2 | save --raw $manifest_path
    guarded comparator-selftest [nu --no-config-file ($repo | path join scripts/tests/test_shadow_uniform_compare.nu)] $repo $process_env $out | ignore
    guarded comparison [nu --no-config-file ($repo | path join scripts/shadow_uniform_compare.nu) $manifest_path] $repo $process_env $out | ignore
    print $"Comparison succeeded. Tool HEAD ($tool_head). Retain complete evidence: ($out)"
}
