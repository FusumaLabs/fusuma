#!/usr/bin/env nu
# A deterministic inventory of caller-supplied packaging inputs, not an image builder or attestation.

def artifact [path: string] {
    if ($path | path type) != 'file' { error make {msg: 'artifact must be a regular file, not a symlink'} }
    let before = (ls -ld $path | first | get size | into int)
    if $before <= 0 { error make {msg: 'artifact must be nonempty'} }
    let digest = (open --raw $path | hash sha256)
    if ($path | path type) != 'file' or (ls -ld $path | first | get size | into int) != $before {
        error make {msg: 'artifact changed while hashing'}
    }
    {bytes: $before sha256: $digest}
}

# The source identity and epoch are operator declarations, not checked against Git or the artifacts.
export def manifest [commit: string, epoch: int, lockfile: string, archive: string, package: string] {
    if $commit !~ '^[0-9a-f]{40}$' or $commit == ('0' | fill -a right -c '0' -w 40) or $epoch <= 0 {
        error make {msg: 'expected nonzero lowercase 40-hex source commit and positive source epoch'}
    }
    let lock = (artifact $lockfile)
    let source = (artifact $archive)
    let deb = (artifact $package)
    if $lock.sha256 == $source.sha256 or $lock.sha256 == $deb.sha256 or $source.sha256 == $deb.sha256 {
        error make {msg: 'lockfile, source archive and package must be distinct content'}
    }
    {
        schema: 'fusuma-librem5-package-inventory-v1'
        target_intent: 'pureos-librem5-phosh-aarch64'
        source_commit_claim: $commit
        source_epoch_claim: $epoch
        cargo_lock: $lock
        vendored_source_archive: $source
        deb_package: $deb
        verification: 'unverified-operator-inventory'
    }
}

# Inspects declared control fields only. Inputs and the installed dpkg-deb are trusted and must remain stable;
# the second digest check catches ordinary accidental changes, not a hostile swap-and-restore race.
export def validate_deb [inventory: record, package: string] {
    if $inventory.schema != 'fusuma-librem5-package-inventory-v1' or $inventory.target_intent != 'pureos-librem5-phosh-aarch64' {
        error make {msg: 'unexpected inventory schema or target'}
    }
    let before = (artifact $package)
    if $before != $inventory.deb_package { error make {msg: 'package does not match inventory'} }
    if (which dpkg-deb | is-empty) { error make {msg: 'dpkg-deb is required to inspect Debian control metadata'} }
    let result = (do { ^dpkg-deb --field ($package | path expand) Package Architecture } | complete)
    if $result.exit_code != 0 { error make {msg: 'dpkg-deb could not read package control metadata'} }
    if ($result.stdout | lines) != ['Package: fusuma-showcase-mobile' 'Architecture: arm64'] {
        error make {msg: 'package must declare fusuma-showcase-mobile and arm64'}
    }
    if (artifact $package) != $before { error make {msg: 'package changed while inspecting metadata'} }
    $inventory | insert deb_declared_metadata {package: 'fusuma-showcase-mobile' architecture: 'arm64' reader: 'dpkg-deb' scope: 'declared-control-fields-only'}
}

# This checks only fixed ELF header fields on a separately supplied staging file.
# It does not show that the inventoried package contains these bytes.
export def validate_payload [inventory: record, payload: string] {
    if $inventory.schema != 'fusuma-librem5-package-inventory-v1' or $inventory.target_intent != 'pureos-librem5-phosh-aarch64' {
        error make {msg: 'unexpected inventory schema or target'}
    }
    let before = (artifact $payload)
    if $before.bytes < 64 { error make {msg: 'staged payload has a truncated ELF64 header'} }
    # Nushell returns UTF-8 input as a string, even when it contains NUL bytes.
    let data = (open --raw $payload | into binary)
    let header = ($data | bytes at 0..63)
    if (($data | hash sha256) != $before.sha256) or (($data | length) != $before.bytes) {
        error make {msg: 'payload changed while reading ELF header'}
    }
    if (($header | bytes at 0..6) != 0x[7f 45 4c 46 02 01 01]) or (($header | bytes at 16..17) not-in [0x[02 00] 0x[03 00]]) or (($header | bytes at 18..19) != 0x[b7 00]) or (($header | bytes at 20..23) != 0x[01 00 00 00]) or (($header | bytes at 52..53) != 0x[40 00]) {
        error make {msg: 'staged payload must have a current little-endian ELF64 AArch64 executable or shared-object header'}
    }
    if (artifact $payload) != $before { error make {msg: 'payload changed while inspecting ELF header'} }
    $inventory | insert staged_payload ($before | merge {format: 'ELF64-little-endian' machine: 'AArch64' scope: 'operator-supplied-header-only-not-bound-to-deb'})
}

# Reader is an operator-built, trusted executable from librem_deb_member.rs. The reader
# compares the package stream to the staged file without extracting archive paths.
export def bind_payload [inventory: record, package: string, payload: string, reader: string] {
    if ('deb_declared_metadata' not-in $inventory) or ('staged_payload' not-in $inventory) {
        error make {msg: 'binding requires declared metadata and staged ELF checks'}
    }
    let deb = (artifact $package)
    let staged = (artifact $payload)
    if $deb != $inventory.deb_package or $staged.sha256 != $inventory.staged_payload.sha256 or $staged.bytes != $inventory.staged_payload.bytes {
        error make {msg: 'binding inputs do not match inventory'}
    }
    if ($reader | path type) != 'file' { error make {msg: 'binding reader must be a regular file'} }
    let result = (do { ^($reader | path expand) ($package | path expand) ($payload | path expand) } | complete)
    if $result.exit_code != 0 { error make {msg: 'bounded package member inspection failed'} }
    if (artifact $package) != $deb or (artifact $payload) != $staged { error make {msg: 'binding inputs changed during inspection'} }
    $inventory | insert packaged_payload_binding {member: 'usr/bin/fusuma-showcase-mobile' scope: 'unique-regular-member-matches-staged-bytes-narrow-tar-only' reader: 'operator-supplied-librem-deb-member'}
}

def main [--commit: string, --epoch: int, --lockfile: string, --archive: string, --package: string, --validate-deb, --staged-payload: string, --bind-reader: string] {
    if $commit == null or $epoch == null or $lockfile == null or $archive == null or $package == null {
        error make {msg: 'supply --commit --epoch --lockfile --archive --package'}
    }
    let inventory = (manifest $commit $epoch $lockfile $archive $package)
    let checked = (if $validate_deb { validate_deb $inventory $package } else { $inventory })
    let staged = (if $staged_payload != null { validate_payload $checked $staged_payload } else { $checked })
    if $bind_reader != null and (not $validate_deb or $staged_payload == null) { error make {msg: '--bind-reader requires --validate-deb and --staged-payload'} }
    (if $bind_reader != null { bind_payload $staged $package $staged_payload $bind_reader } else { $staged }) | to json --indent 2
}
