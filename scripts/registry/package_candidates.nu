#!/usr/bin/env nu
# Only package supplied workspace members with Cargo; never upload or invent index rows.
use ../project.nu [PUBLISH]

# Trusted, stable checkout, cargo home and private parent required. The output is
# exclusively created, and left in place after any failure. The caller must bind
# the checkout to the approved revision and verify the resulting archives later.
export def package-members [source: path, destination: path, cargo_home: path, names: list<string>, version: string] {
    if ($names | is-empty) or (($names | uniq | length) != ($names | length)) or ($names | any {|n| not ($n =~ '^[a-zA-Z0-9_-]+$') }) {
        error make {msg: 'invalid or duplicate package names'}
    }
    if not ($version =~ '^[0-9][0-9A-Za-z.+-]*$') { error make {msg: 'invalid package version'} }
    for dir in [$source $cargo_home ($destination | path dirname)] {
        if (ls --all --directory $dir | first).type != 'dir' { error make {msg: 'source, cargo home and destination parent must be directories'} }
    }
    let root = ($source | path expand --strict)
    let home = ($cargo_home | path expand --strict)
    let parent = ($destination | path dirname | path expand --strict)
    let leaf = ($destination | path basename)
    if $leaf in ['' '.' '..'] { error make {msg: 'invalid destination'} }
    let out = ($parent | path join $leaf)
    for input in [$root $home] {
        if $out == $input or ($out | str starts-with $'($input)/') or ($input | str starts-with $'($out)/') { error make {msg: 'destination overlaps input'} }
    }
    if ($out | path exists -n) { error make {msg: 'destination already exists'} }
    let cargo = (do { ^rustup which --toolchain 1.90 cargo } | complete)
    let rustc = (do { ^rustup which --toolchain 1.90 rustc } | complete)
    if $cargo.exit_code != 0 or $rustc.exit_code != 0 { error make {msg: 'installed Rust 1.90 is required'} }
    let cargo_path = ($cargo.stdout | str trim)
    let rustc_path = ($rustc.stdout | str trim)
    if not ((^$cargo_path --version | str trim) | str starts-with 'cargo 1.90.0 ') or not ((^$rustc_path --version | str trim) | str starts-with 'rustc 1.90.0 ') {
        error make {msg: 'Cargo and rustc 1.90.0 are required'}
    }
    let made = (do { ^mkdir $out } | complete)
    if $made.exit_code != 0 { error make {msg: 'cannot exclusively create destination'} }
    let args = ($names | each {|name| ['--package' $name] } | flatten)
    let result = (with-env {CARGO_HOME: $home, CARGO_TARGET_DIR: $out, RUSTC: $rustc_path, CARGO_BUILD_JOBS: '2', CARGO_NET_OFFLINE: 'true'} {
        cd $root
        do { ^$cargo_path package --manifest-path ($root | path join Cargo.toml) --offline --locked --no-verify ...$args } | complete
    })
    if $result.exit_code != 0 { error make {msg: $'offline Cargo package failed; destination is incomplete: ($result.stderr)'} }
    let package_dir = ($out | path join package)
    let expected = ($names | each {|name| $'($name)-($version).crate' } | sort)
    let entries = (ls --all $package_dir | where {|it| ($it.name | str ends-with '.crate') })
    if ($entries | any {|it| $it.type != 'file' }) or (($entries | each {|it| $it.name | path basename } | sort) != $expected) {
        error make {msg: 'Cargo output archive set differs from requested members and version'}
    }
    {outcome: 'local-cargo-archives-only', directory: $package_dir, packages: $expected}
}

def main [--source: path, --destination: path, --cargo-home: path] {
    if $source == null or $destination == null or $cargo_home == null { error make {msg: 'required: --source --destination --cargo-home'} }
    let manifest = (open ($source | path join Cargo.toml))
    if ($manifest | get -o workspace.package.version) != '0.5.0' { error make {msg: 'workspace version must be 0.5.0'} }
    let result = (package-members $source $destination $cargo_home $PUBLISH '0.5.0')
    print $'Created ($result.packages | length) local Cargo archives only; attribution, index, content validation and release qualification are still required.'
}
