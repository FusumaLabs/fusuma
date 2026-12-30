#!/usr/bin/env nu
# Controlled local execution of Cargo metadata, never package publication.
# The caller supplies an archive-content verification record and exact 1.90.0
# binaries. Requires a private filesystem without concurrent mutation and trusted
# tools; hashes are observations, not signatures or independent provenance.
use materialize_local.nu [materialize recheck-view]
use archive_contents.nu [recheck-archive-contents]
use prefix_graph.nu [check-bound-prefix-graph]
use indexed_receipt.nu [snapshot-fingerprint]
use ../project.nu [PUBLISH]

def fail [s: string] { error make {msg: $s} }

def safe-path [p: string] {
    if not ($p =~ '^/([A-Za-z0-9._-]+/)*[A-Za-z0-9._-]+$') or (($p | path split) | any {|part| $part in ['.' '..'] }) or ($p | path expand --no-symlink) != $p { fail 'expected a canonical simple absolute path' }
}

# Pure renderers are also used by the scoped tests. Default features are
# deliberately disabled; this is a resolver rehearsal, not a feature matrix.
export def consumer-manifest [ordinal: int, version: string] {
    if $ordinal < 1 or $ordinal > ($PUBLISH | length) { fail 'invalid prefix' }
    if $version != '0.5.0' { fail 'expected 0.5.0 candidate' }
    let deps = ($PUBLISH | first $ordinal | each {|name| $'($name) = { version = "=($version)", default-features = false }' } | str join "\n")
    $'[package]\nname = "candidate-consumer"\nversion = "0.0.0"\nedition = "2024"\n\n[workspace]\n\n[dependencies]\n($deps)\n' | str replace --all '\n' "\n"
}

export def registry-config [registry: string] {
    safe-path $registry
    $'[source.crates-io]\nreplace-with = "candidate"\n\n[source.candidate]\nlocal-registry = "($registry)"\n\n[net]\noffline = true\n' | str replace --all '\n' "\n"
}

# Cargo searches every ancestor for .cargo/config, even with CARGO_HOME set.
def no-ancestor-config [dir: string] {
    mut at = $dir
    loop {
        for name in ['config' 'config.toml'] {
            if (($at | path join '.cargo' $name) | path exists -n) { fail $'ambient Cargo config: ($at)' }
        }
        if $at == '/' { break }
        $at = ($at | path dirname)
    }
}

def directory-chain [parent: string] {
    let parts = ($parent | path split)
    mut current = ($parts | first)
    for component in ($parts | skip 1) {
        $current = ($current | path join $component)
        if (ls -D $current | first).type != 'dir' { fail 'destination ancestor must be a non-symlink directory' }
    }
}

def regular-tool [path: string, label: string] {
    safe-path $path
    let entry = (ls -l -D $path | first)
    if $entry.type != 'file' { fail $'($label) must be a regular file' }
    let result = (do { ^/usr/bin/env -i 'PATH=/usr/bin:/bin' $path --version } | complete)
    if $result.exit_code != 0 or not ($result.stdout | str starts-with $'($label) 1.90.0 ') { fail $'($label) is not version 1.90.0' }
    {path: $path, version: ($result.stdout | str trim), sha256: (open --raw $path | hash sha256)}
}

# This helper performs no verification and its result is not a receipt. It is
# public so a tiny synthetic registry can exercise the exact command path.
export def invoke-offline [tool: string, rustc: string, root: string, home: string, target: string, args: list<string>] {
    if $args not-in [['generate-lockfile' '--offline'] ['metadata' '--offline' '--locked' '--format-version' '1']] { fail 'unsupported Cargo invocation' }
    # No inherited Cargo, rustup, proxy, compiler-wrapper or loader variables.
    # --offline is passed to every resolution command as well as being in config.
    cd $root
    do { ^/usr/bin/env -i 'PATH=/usr/bin:/bin' $'HOME=($home)' $'CARGO_HOME=($home)' $'CARGO_TARGET_DIR=($target)' $'RUSTC=($rustc)' 'CARGO_NET_OFFLINE=true' $tool ...$args } | complete
}

# Fingerprints bind exact observed input bytes, not their origin or approval.
# This pure helper does not validate any input; the caller must independently
# verify the live content chain before using it as rehearsal evidence.
export def rehearsal-input-fingerprints [approval: binary, manifest: binary, lock: binary, snapshot: list] {
    {
        approval_sha256: ($approval | hash sha256)
        archive_inventory_sha256: ($manifest | hash sha256)
        source_lock_sha256: ($lock | hash sha256)
        index_snapshot_sha256: (snapshot-fingerprint $snapshot)
    }
}

# Project the retained bytes of a live content-verification record. This helper
# itself performs no verification; rehearse surrounds it with live rechecks.
export def bound-input-fingerprints [content: record] {
    let archives = $content.inventory.index.archives
    rehearsal-input-fingerprints $archives.attribution.input.receipt.bytes $archives.manifest.bytes $content.inventory.lock_bytes $content.inventory.index.snapshot
}

# Compare against independently supplied bytes. A match does not authenticate
# either the supplied bytes or the self-reported local execution receipt.
export def check-rehearsal-inputs [receipt: record, approval: binary, manifest: binary, lock: binary, snapshot: list] {
    let expected = (rehearsal-input-fingerprints $approval $manifest $lock $snapshot)
    if ($receipt | get -o inputs) != $expected { fail 'rehearsal input fingerprints differ' }
    $expected
}

# Caller may retain the returned value and files as a local execution receipt.
# A failure leaves its private directory intact for inspection and never returns
# success. The caller must not run this with an untrusted or changing filesystem.
export def rehearse [content: record, destination: string, cargo_path: string, rustc_path: string] {
    safe-path $destination
    let parent = ($destination | path dirname)
    directory-chain $parent
    no-ancestor-config $parent
    if ($destination | path exists -n) { fail 'destination already exists' }
    recheck-archive-contents $content | ignore
    let archives = $content.inventory.index.archives
    let inputs = (bound-input-fingerprints $content)
    let version = $archives.manifest.value.version
    if $version != '0.5.0' { fail 'expected verified 0.5.0 archives' }
    let cargo = (regular-tool $cargo_path cargo)
    let rustc = (regular-tool $rustc_path rustc)
    let created = (do { ^mkdir -m 700 $destination } | complete)
    if $created.exit_code != 0 { fail 'cannot create fresh destination' }
    mut results = []
    for ordinal in 1..($PUBLISH | length) {
        let prefix = ($destination | path join $'prefix-($ordinal | fill -a right -c "0" -w 2)')
        mkdir $prefix
        let registry = ($prefix | path join registry)
        let consumer = ($prefix | path join consumer)
        let home = ($prefix | path join cargo-home)
        let target = ($prefix | path join target)
        let view = (materialize $content $ordinal $registry)
        mkdir ($consumer | path join src) ($consumer | path join '.cargo') $home $target
        let manifest = (consumer-manifest $ordinal $version)
        let config = (registry-config $registry)
        $manifest | save --raw ($consumer | path join Cargo.toml)
        $config | save --raw ($consumer | path join '.cargo' config.toml)
        "fn main() {}\n" | save --raw ($consumer | path join src main.rs)
        no-ancestor-config $parent
        let generate = (invoke-offline $cargo.path $rustc.path $consumer $home $target ['generate-lockfile' '--offline'])
        $generate.stderr | save --raw ($prefix | path join generate-stderr.txt)
        if $generate.exit_code != 0 { fail $'prefix ($ordinal): offline lock generation failed: ($generate.stderr)' }
        let lockfile = ($consumer | path join Cargo.lock)
        let lock = (open --raw $lockfile | into binary)
        let metadata = (invoke-offline $cargo.path $rustc.path $consumer $home $target ['metadata' '--offline' '--locked' '--format-version' '1'])
        $metadata.stderr | save --raw ($prefix | path join metadata-stderr.txt)
        if $metadata.exit_code != 0 { fail $'prefix ($ordinal): locked offline metadata failed: ($metadata.stderr)' }
        let bytes = ($metadata.stdout | into binary)
        if (open --raw $lockfile | into binary) != $lock { fail $'prefix ($ordinal): lockfile changed' }
        if (open --raw ($consumer | path join Cargo.toml)) != $manifest or (open --raw ($consumer | path join '.cargo' config.toml)) != $config or (open --raw ($consumer | path join src main.rs)) != "fn main() {}\n" { fail 'consumer inputs changed' }
        recheck-view $content $view | ignore
        let graph = (check-bound-prefix-graph $content $ordinal $lock $bytes $consumer $home)
        $bytes | save --raw ($prefix | path join metadata.json)
        $results = ($results | append {ordinal: $ordinal, crates: $graph.crates, view_sha256: $view.original_index_sha256, manifest_sha256: ($manifest | hash sha256), config_sha256: ($config | hash sha256), lock_sha256: $graph.lock_sha256, metadata_sha256: $graph.metadata_sha256})
    }
    recheck-archive-contents $content | ignore
    if (regular-tool $cargo_path cargo) != $cargo or (regular-tool $rustc_path rustc) != $rustc { fail 'tool changed during rehearsal' }
    let receipt = {outcome: 'local-offline-metadata-rehearsal', version: $version, revision: $archives.attribution.input.receipt.value.source_revision, inputs: $inputs, cargo: $cargo, rustc: $rustc, destination: $destination, commands: [['generate-lockfile' '--offline'] ['metadata' '--offline' '--locked' '--format-version' '1']], prefixes: $results}
    check-rehearsal-inputs $receipt $content.inventory.index.archives.attribution.input.receipt.bytes $content.inventory.index.archives.manifest.bytes $content.inventory.lock_bytes $content.inventory.index.snapshot | ignore
    let pending = ($destination | path join '.receipt.json.pending')
    $receipt | to json --indent 2 | save --raw $pending
    mv $pending ($destination | path join receipt.json)
    $receipt
}
