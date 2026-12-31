#!/usr/bin/env nu
# Executes one controlled unsigned package command. Inputs, tools and builder are trusted.
use librem_build_plan.nu [plan]

# Small tool executables and artifacts only; this loads each file into memory.
def fingerprint [path: string] {
    if ($path | path type) != 'file' { error make {msg: 'expected a regular file, not a symlink'} }
    let bytes = (open --raw $path | into binary)
    if ($bytes | length) == 0 { error make {msg: 'expected a nonempty file'} }
    {bytes: ($bytes | length), sha256: ($bytes | hash sha256)}
}

def run_checked [exe: string, args: list<string>, what: string] {
    let result = (do { ^$exe ...$args } | complete)
    if $result.exit_code != 0 { error make {msg: $'($what) failed'} }
    $result.stdout
}

def names [dir: string] { ls -a $dir | get name | each {|p| $p | path basename } | sort }

# `source` is a clean tracked Git checkout prepared by the operator: vendor,
# .cargo/config.toml and debian are not authenticated by this command. Tools,
# directories, environment and files must be trusted, stable and held by the operator.
export def build [source: string, commit: string, epoch: int, lock: string, archive: string, archive_sha: string, cargo: string, rustc: string, dpkg: string, tool_hashes: record] {
    if ($source | path type) != 'dir' { error make {msg: 'source must be a regular directory'} }
    let src = ($source | path expand)
    let parent = ($src | path dirname)
    if (names $parent) != [($src | path basename)] { error make {msg: 'build parent must contain only the source checkout'} }
    if ($cargo | path type) != 'file' or ($rustc | path type) != 'file' or ($dpkg | path type) != 'file' { error make {msg: 'explicit tool paths must be regular files'} }
    let cargo = ($cargo | path expand)
    let rustc = ($rustc | path expand)
    let dpkg = ($dpkg | path expand)
    if ($cargo | path basename) != 'cargo' { error make {msg: 'Cargo executable must be named cargo'} }
    let cargo_record = (fingerprint $cargo)
    let rustc_record = (fingerprint $rustc)
    let dpkg_record = (fingerprint $dpkg)
    if $cargo_record.sha256 != $tool_hashes.cargo or $rustc_record.sha256 != $tool_hashes.rustc or $dpkg_record.sha256 != $tool_hashes.dpkg {
        error make {msg: 'tool bytes do not match independently approved hashes'}
    }
    let intended = (plan $src $commit $epoch $lock $archive $archive_sha)
    let git_root = (run_checked git ['--no-replace-objects' '-C' $src 'rev-parse' '--show-toplevel'] 'source Git root' | str trim | path expand)
    if $git_root != $src { error make {msg: 'source must be the Git worktree root'} }
    let actual_head = (run_checked git ['--no-replace-objects' '-C' $src 'rev-parse' 'HEAD'] 'source HEAD' | str trim)
    if $actual_head != $commit { error make {msg: 'source HEAD differs from commit'} }
    for path in [($src | path join target) ($src | path join .cargo-home)] {
        if ($path | path type) != null { error make {msg: 'build target and Cargo home must not already exist'} }
    }
    # Config is generated for the separately supplied vendor tree, and is not authenticated.
    run_checked git ['--no-replace-objects' '-C' $src 'diff' '--exit-code' 'HEAD' '--' '.' ':(exclude).cargo/config.toml'] 'tracked source check' | ignore
    if (fingerprint ($src | path join Cargo.lock)) != $intended.cargo_lock { error make {msg: 'checkout lock differs from approved lock'} }
    for path in [($src | path join vendor) ($src | path join debian)] {
        if ($path | path type) != 'dir' { error make {msg: 'vendor and debian directories must be present'} }
    }
    let config = ($src | path join .cargo config.toml)
    let config_record = (fingerprint $config)
    let version = (run_checked $rustc ['-vV'] 'rustc version')
    if (($version | lines | where {|line| $line == 'host: aarch64-unknown-linux-gnu'} | length) != 1) { error make {msg: 'compiler host must be aarch64-unknown-linux-gnu'} }
    let cargo_version = (run_checked $cargo ['--version'] 'Cargo version' | str trim)
    let dpkg_version = (run_checked $dpkg ['--version'] 'dpkg-buildpackage version' | str trim)
    let build_env = {
        SOURCE_DATE_EPOCH: ($epoch | into string), TZ: 'UTC', CARGO_NET_OFFLINE: 'true', CARGO_BUILD_JOBS: '2', CARGO_INCREMENTAL: '0', RUSTC: $rustc,
        PATH: ([($cargo | path dirname)] ++ $env.PATH), RUSTC_WRAPPER: null, RUSTC_WORKSPACE_WRAPPER: null,
        RUSTFLAGS: null, CARGO_ENCODED_RUSTFLAGS: null
    }
    let run = (with-env $build_env { cd $src; do { ^$dpkg -us -uc -b } | complete })
    if $run.exit_code != 0 { error make {msg: $'unsigned package command failed with exit ($run.exit_code); output directory must not be reused: ($run.stderr)'} }
    let packages = (names $parent | where {|n| $n =~ '\.deb$'})
    if $packages != ['fusuma-showcase-mobile_0.4.0-1_arm64.deb'] { error make {msg: 'expected exactly the named arm64 Debian package'} }
    let package = (fingerprint ($parent | path join ($packages | first)))
    run_checked git ['--no-replace-objects' '-C' $src 'diff' '--exit-code' 'HEAD' '--' '.' ':(exclude).cargo/config.toml'] 'post-build tracked source check' | ignore
    if (run_checked git ['--no-replace-objects' '-C' $src 'rev-parse' 'HEAD'] 'post-build HEAD' | str trim) != $commit { error make {msg: 'source HEAD changed during build'} }
    if (fingerprint $cargo) != $cargo_record or (fingerprint $rustc) != $rustc_record or (fingerprint $dpkg) != $dpkg_record or (plan $src $commit $epoch $lock $archive $archive_sha) != $intended or (fingerprint $config) != $config_record or (fingerprint ($parent | path join ($packages | first))) != $package {
        error make {msg: 'a checked tool or input changed while building'}
    }
    {
        schema: 'fusuma-librem5-controlled-build-v1'
        source_commit: $commit, source_date_epoch: $epoch, archive: $intended.approved_vendored_archive, cargo_lock: $intended.cargo_lock
        cargo_config_unverified: $config_record
        tools: {cargo: ($cargo_record | insert version $cargo_version), rustc: ($rustc_record | insert version $version), dpkg_buildpackage: ($dpkg_record | insert version $dpkg_version)}
        command: ['dpkg-buildpackage' '-us' '-uc' '-b'], output_directory: $parent, package: $package
        verification: 'operator-controlled-single-invocation-not-independent-build-attestation'
    }
}

def main [--source: string, --commit: string, --epoch: int, --lock: string, --archive: string, --archive-sha: string, --cargo: string, --rustc: string, --dpkg: string, --cargo-sha: string, --rustc-sha: string, --dpkg-sha: string] {
    if ([$source $commit $epoch $lock $archive $archive_sha $cargo $rustc $dpkg $cargo_sha $rustc_sha $dpkg_sha] | any {|v| $v == null }) { error make {msg: 'supply source, commit, epoch, lock, archive and approved archive and tool paths/hashes'} }
    build $source $commit $epoch $lock $archive $archive_sha $cargo $rustc $dpkg {cargo: $cargo_sha rustc: $rustc_sha dpkg: $dpkg_sha} | to json --indent 2
}
