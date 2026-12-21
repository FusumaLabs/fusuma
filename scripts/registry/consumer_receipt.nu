#!/usr/bin/env nu
# Pure inspection of an externally supplied receipt, not a Cargo runner.
use receipt.nu [strict-json]
use ../project.nu [PUBLISH]

const REGISTRY = 'registry+https://github.com/rust-lang/crates.io-index'

def toml-bytes [bytes: binary] {
    let text = ($bytes | decode utf-8)
    if ($text | into binary) != $bytes { error make {msg: 'invalid UTF-8 TOML'} }
    $text | from toml
}

def safe-path [path: string] {
    if not ($path =~ '^/([A-Za-z0-9._-]+/)*[A-Za-z0-9._-]+$') or (($path | path split) | any {|p| $p == '.' or $p == '..' }) {
        error make {msg: 'expected paths must be simple absolute POSIX paths'}
    }
}

# This is a plan only. Receipt consistency never marks an operation as run.
export def prefix-plan [] {
    $PUBLISH | enumerate | each {|row|
        let n = ($row.index + 1)
        {ordinal: $n, added: $row.item, crates: ($PUBLISH | first $n), status: 'not-run'}
    }
}

# All inputs are caller-supplied bytes and an independently chosen expected
# policy. A matching assertion is not evidence that a command was executed.
export def check-receipt [evidence: record, expected: record] {
    if ($PUBLISH | first) != 'tsubo' { error make {msg: 'first publish prefix changed'} }
    if (($evidence | columns | sort) != (['receipt' 'manifest' 'lock' 'metadata' 'config' 'source'] | sort)) {
        error make {msg: 'receipt artifact set mismatch'}
    }
    for spec in [{name: receipt, max: 65536} {name: manifest, max: 16384} {name: lock, max: 131072} {name: metadata, max: 1048576} {name: config, max: 16384} {name: source, max: 1024}] {
        let bytes = ($evidence | get $spec.name)
        if ($bytes | describe) != 'binary' or ($bytes | bytes length) > $spec.max { error make {msg: $'invalid or oversized artifact: ($spec.name)'} }
    }
    if (($expected | columns | sort) != (['revision' 'version' 'archive_sha256' 'index_sha256' 'consumer_root' 'registry' 'cargo_home' 'target' 'cargo_version' 'rustc_version' 'cargo_sha256' 'rustc_sha256'] | sort)) {
        error make {msg: 'expected policy fields mismatch'}
    }
    if not ($expected.revision =~ '^[0-9a-f]{40}$') or not ($expected.version =~ '^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)(-[0-9A-Za-z.-]+)?(\+[0-9A-Za-z.-]+)?$') or not ($expected.archive_sha256 =~ '^[0-9a-f]{64}$') or not ($expected.index_sha256 =~ '^[0-9a-f]{64}$') or not ($expected.cargo_sha256 =~ '^[0-9a-f]{64}$') or not ($expected.rustc_sha256 =~ '^[0-9a-f]{64}$') {
        error make {msg: 'invalid expected revision, version or SHA-256'}
    }
    if not ($expected.cargo_version =~ '^cargo 1\.90\.0 \([^\r\n]+\)$') or not ($expected.rustc_version =~ '^rustc 1\.90\.0 \([^\r\n]+\)$') {
        error make {msg: 'expected tool identity is not Rust 1.90.0'}
    }
    let paths = [$expected.consumer_root $expected.registry $expected.cargo_home $expected.target]
    for path in $paths { safe-path $path }
    for a in $paths {
        for b in $paths {
            if $a != $b and (($a | str starts-with $'($b)/') or ($b | str starts-with $'($a)/')) {
                error make {msg: 'expected paths must not be nested'}
            }
        }
    }
    if ($paths | uniq | length) != ($paths | length) { error make {msg: 'expected paths must be distinct'} }
    let artifacts = {manifest: ($evidence.manifest | hash sha256), lock: ($evidence.lock | hash sha256), metadata: ($evidence.metadata | hash sha256), config: ($evidence.config | hash sha256), source: ($evidence.source | hash sha256)}
    let claim = (strict-json $evidence.receipt).value
    let required = {schema: 'fusuma-offline-prefix-receipt-v1', revision: $expected.revision, version: $expected.version, prefix: 1, crates: ['tsubo'], index_sha256: $expected.index_sha256, cargo_version: $expected.cargo_version, rustc_version: $expected.rustc_version, cargo_sha256: $expected.cargo_sha256, rustc_sha256: $expected.rustc_sha256, cwd: $expected.consumer_root, argv: ['cargo' '+1.90' 'metadata' '--offline' '--locked' '--format-version' '1'], environment: {CARGO_NET_OFFLINE: 'true', RUSTUP_TOOLCHAIN: '1.90', CARGO_HOME: $expected.cargo_home, CARGO_TARGET_DIR: $expected.target}, exit_code: 0, artifacts: $artifacts}
    if $claim != $required { error make {msg: 'receipt assertion or artifact digest mismatch'} }
    if $evidence.source != ("fn main() {}\n" | into binary) { error make {msg: 'unexpected consumer source'} }
    let config = (toml-bytes $evidence.config)
    let required_config = {source: {'crates-io': {'replace-with': 'candidate'}, candidate: {'local-registry': $expected.registry}}, net: {offline: true}}
    if $config != $required_config { error make {msg: 'consumer Cargo configuration contains overrides or differs from policy'} }
    let manifest = (toml-bytes $evidence.manifest)
    let required_manifest = {package: {name: 'candidate-consumer', version: '0.0.0', edition: '2021'}, workspace: {}, dependencies: {tsubo: {version: $'=($expected.version)', 'default-features': false}}}
    if $manifest != $required_manifest { error make {msg: 'consumer manifest is not the exact registry-only prefix'} }
    let lock = (toml-bytes $evidence.lock)
    if (($lock | columns | sort) != ['package' 'version']) or ($lock | get -o version) != 4 or (($lock | get -o package | length) != 2) {
        error make {msg: 'unexpected lockfile shape'}
    }
    let lockroot = ($lock.package | where name == 'candidate-consumer')
    let lockcrate = ($lock.package | where name == 'tsubo')
    if ($lockroot | length) != 1 or ($lockcrate | length) != 1 or $lockroot.0 != {name: 'candidate-consumer', version: '0.0.0', dependencies: ['tsubo']} or $lockcrate.0 != {name: 'tsubo', version: $expected.version, source: $REGISTRY, checksum: $expected.archive_sha256} {
        error make {msg: 'lockfile package, version, source or checksum mismatch'}
    }
    let meta = (strict-json $evidence.metadata).value
    let rootid = $'path+file://($expected.consumer_root)#candidate-consumer@0.0.0'
    let crateid = $'($REGISTRY)#tsubo@($expected.version)'
    if ($meta | get -o workspace_root) != $expected.consumer_root or ($meta | get -o workspace_members) != [$rootid] or ($meta | get -o resolve.root) != $rootid or (($meta | get -o packages | length) != 2) {
        error make {msg: 'metadata workspace or package count mismatch'}
    }
    let roots = ($meta.packages | where id == $rootid)
    let crates = ($meta.packages | where id == $crateid)
    if ($roots | length) != 1 or ($crates | length) != 1 { error make {msg: 'metadata package identities are missing or duplicated'} }
    let root = $roots.0
    let crate = $crates.0
    for field in ['name' 'version' 'id' 'source' 'manifest_path' 'dependencies'] {
        if $field not-in ($root | columns) or $field not-in ($crate | columns) { error make {msg: 'metadata package field missing'} }
    }
    let crate_manifest = ($crate | get -o manifest_path)
    let prefix = $'($expected.cargo_home)/registry/src/'
    if ($crate_manifest | describe) != 'string' or not ($crate_manifest | str starts-with $prefix) {
        error make {msg: 'candidate manifest is not in the reported Cargo registry source'}
    }
    let suffix = ($crate_manifest | str substring ($prefix | str length).. | split row '/')
    if ($suffix | length) != 3 or not ($suffix.0 =~ '^[A-Za-z0-9_-]+$') or $suffix.1 != $'tsubo-($expected.version)' or $suffix.2 != 'Cargo.toml' {
        error make {msg: 'candidate registry manifest path is invalid'}
    }
    if ($root | get -o name) != 'candidate-consumer' or ($root | get -o version) != '0.0.0' or ($root | get -o source) != null or ($root | get -o manifest_path) != $'($expected.consumer_root)/Cargo.toml' or ($crate | get -o name) != 'tsubo' or ($crate | get -o version) != $expected.version or ($crate | get -o source) != $REGISTRY {
        error make {msg: 'metadata package identity/source mismatch'}
    }
    let direct = ($root | get -o dependencies)
    if ($direct | length) != 1 { error make {msg: 'consumer metadata dependency count mismatch'} }
    let dep = $direct.0
    for field in ['name' 'source' 'req' 'kind' 'rename' 'target' 'registry' 'optional' 'uses_default_features' 'features'] {
        if $field not-in ($dep | columns) { error make {msg: 'metadata dependency field missing'} }
    }
    if ($dep | get -o name) != 'tsubo' or ($dep | get -o source) != $REGISTRY or ($dep | get -o req) != $'=($expected.version)' or ($dep | get -o kind) != null or ($dep | get -o rename) != null or ($dep | get -o target) != null or ($dep | get -o registry) != null or ($dep | get -o path) != null or ($dep | get -o optional) != false or ($dep | get -o uses_default_features) != false or ($dep | get -o features) != [] {
        error make {msg: 'consumer metadata dependency contains an override'}
    }
    let declared = ($crate | get -o dependencies)
    let declaration_type = ($declared | describe)
    if not (($declaration_type | str starts-with 'list<') or ($declaration_type | str starts-with 'table<')) or ($declared | any {|d| ($d | get -o kind) != 'dev' or ($d | get -o source) != $REGISTRY }) {
        error make {msg: 'candidate metadata has non-dev or non-registry declarations'}
    }
    let nodes = ($meta | get -o resolve.nodes)
    if ($nodes | length) != 2 { error make {msg: 'unexpected metadata resolution node count'} }
    let rootnodes = ($nodes | where id == $rootid)
    let cratenodes = ($nodes | where id == $crateid)
    if ($rootnodes | length) != 1 or ($cratenodes | length) != 1 { error make {msg: 'missing or duplicated resolution nodes'} }
    if ($rootnodes.0 | get -o dependencies) != [$crateid] or ($rootnodes.0 | get -o features) != [] or ($rootnodes.0 | get -o deps) != [{name: 'tsubo', pkg: $crateid, dep_kinds: [{kind: null, target: null}]}] or ($cratenodes.0 | get -o dependencies) != [] or ($cratenodes.0 | get -o deps) != [] or ($cratenodes.0 | get -o features) != [] {
        error make {msg: 'metadata resolution graph mismatch'}
    }
    {outcome: 'self-reported-consistency-only', evidence: $evidence, expected: $expected, plan: (prefix-plan)}
}

# Byte equality includes the receipt and every artifact; no filesystem access.
export def recheck-receipt [checked: record, current: record] {
    if $checked.evidence != $current { error make {msg: 'receipt or artifact bytes changed'} }
    check-receipt $current $checked.expected
}
