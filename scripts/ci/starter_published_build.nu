#!/usr/bin/env nu
# Controlled development build of an unmodified starter; not publication proof.
use starter_lock_guard.nu [check-starter-lock]
use ../registry/receipt.nu [strict-json]

export def clean-ancestor-configs [directory: string] {
    mut here = ($directory | path expand --strict)
    loop {
        # Reject the directory itself, including dangling symlinks, rather than
        # attempting to discover and follow a potentially mutable config tree.
        if not (ls -a $here | where {|entry| ($entry.name | path basename) == '.cargo' } | is-empty) { error make {msg: $'Cargo ancestor .cargo not permitted: ($here)'} }
        let parent = ($here | path dirname)
        if $parent == $here { break }
        $here = $parent
    }
}

export def selected-binary [stdout: string, package: string, source: string, target: string] {
    let rows = ($stdout | lines | where {|line| ($line | str trim | is-not-empty)} | each {|line| (strict-json ($line | into binary)).value } | where {|row|
        ($row.reason? | default '') == 'compiler-artifact' and ($row.target.name? | default '') == $package and ($row.target.kind? | default []) == ['bin'] and ($row.target.src_path? | default '') == $source and ($row.profile.test? | default true) == false and ($row.executable? | default null) != null
    })
    if ($rows | length) != 1 { error make {msg: 'expected one matching starter binary artifact'} }
    let exe = ($rows.0.executable | path expand --no-symlink)
    let target = ($target | path expand --no-symlink)
    if not ($exe | str starts-with ($target + '/')) { error make {msg: 'Cargo artifact outside target'} }
    $exe
}

def regular-bytes [p: string] {
    let item = (ls -D $p)
    if ($item | length) != 1 or ($item.0.type != 'file') { error make {msg: $'expected regular file: ($p)'} }
    open --raw $p | into binary
}

export def clean-cargo-home [cargo_home: string] {
    if not (ls -a $cargo_home | where {|entry| ($entry.name | path basename) in [config config.toml] } | is-empty) { error make {msg: 'Cargo home config forbidden'} }
}

def create-dir [p: string] {
    let r = (do { ^mkdir $p } | complete)
    if $r.exit_code != 0 { error make {msg: $'expected fresh directory: ($p)'} }
}

# Inputs must be independent, reviewed published inventory, project files and toolchain.
# HOME, source and target are freshly created; no output executable is run.
def main [spec: path, output: path, cargo_home: path, rustup_home: path, cargo: path, rustc: path, --target: string] {
    let input = (regular-bytes ($spec | path expand --strict))
    let s = (strict-json $input).value
    if (($s | columns | sort) != [allowed lock manifest source version]) { error make {msg: 'unexpected spec fields'} }
    if $target not-in [aarch64-unknown-linux-gnu x86_64-unknown-linux-gnu] { error make {msg: 'unsupported explicit target'} }
    for path in [$s.manifest $s.lock $s.source] {
        if not ($path | str starts-with '/') { error make {msg: 'starter inputs require absolute paths'} }
    }
    let manifest = (regular-bytes ($s.manifest | path expand --no-symlink))
    let lock = (regular-bytes ($s.lock | path expand --no-symlink))
    let source = (regular-bytes ($s.source | path expand --no-symlink))
    let checked = (check-starter-lock $s.version $s.allowed $manifest $lock)
    let cargo_home = ($cargo_home | path expand --strict)
    let rustup_home = ($rustup_home | path expand --strict)
    let cargo = ($cargo | path expand --strict)
    let rustc = ($rustc | path expand --strict)
    clean-cargo-home $cargo_home
    let cargo_hash = (regular-bytes $cargo | hash sha256)
    let rustc_hash = (regular-bytes $rustc | hash sha256)
    let requested = ($output | path expand --no-symlink)
    let parent = ($requested | path dirname | path expand --strict)
    let output = ($parent | path join ($requested | path basename))
    clean-ancestor-configs $parent
    create-dir $output
    let project = ($output | path join project)
    let target_dir = ($output | path join target)
    let home = ($output | path join home)
    create-dir $project
    create-dir ($project | path join src)
    create-dir $target_dir
    create-dir $home
    $manifest | save --raw ($project | path join Cargo.toml)
    $lock | save --raw ($project | path join Cargo.lock)
    $source | save --raw ($project | path join src main.rs)
    # Cargo discovers configuration from the process cwd, not the manifest path.
    cd $project
    clean-ancestor-configs $project
    # env -i removes CARGO_*, RUSTFLAGS, wrappers and dynamic loader overrides.
    let path = ($env.PATH | str join (char esep))
    let base_env = [$'HOME=($home)' $'CARGO_HOME=($cargo_home)' $'RUSTUP_HOME=($rustup_home)' $'RUSTC=($rustc)' $'PATH=($path)' 'CARGO_BUILD_JOBS=2' 'CARGO_INCREMENTAL=0' 'CARGO_TERM_COLOR=never']
    let cargo_version = (do { ^env -i ...$base_env $cargo -V } | complete)
    let rustc_version = (do { ^env -i ...$base_env $rustc -Vv } | complete)
    if $cargo_version.exit_code != 0 or $rustc_version.exit_code != 0 { error make {msg: 'toolchain identification failed'} }
    let built = (do { ^env -i ...$base_env $cargo build --locked --offline --manifest-path ($project | path join Cargo.toml) --target $target --target-dir $target_dir --bin $checked.package --message-format=json } | complete)
    $built.stdout | save --raw ($output | path join cargo.jsonl)
    $built.stderr | save --raw ($output | path join cargo.stderr)
    if $built.exit_code != 0 { error make {msg: 'offline starter build failed; no success receipt'} }
    let exe = (selected-binary $built.stdout $checked.package ($project | path join src main.rs) $target_dir)
    let exe_bytes = (regular-bytes $exe)
    if not (($exe | path expand --strict) | str starts-with (($target_dir | path expand --strict) + '/')) { error make {msg: 'resolved binary outside fresh target'} }
    if (regular-bytes ($project | path join Cargo.toml)) != $manifest or (regular-bytes ($project | path join Cargo.lock)) != $lock or (regular-bytes ($project | path join src main.rs)) != $source { error make {msg: 'starter inputs changed during build'} }
    clean-ancestor-configs $project
    clean-cargo-home $cargo_home
    if (regular-bytes $cargo | hash sha256) != $cargo_hash or (regular-bytes $rustc | hash sha256) != $rustc_hash { error make {msg: 'tool executable changed during build'} }
    {schema: 1, outcome: 'starter-offline-build-only', target: $target, inventory: $checked, source_sha256: ($source | hash sha256), cargo_home: $cargo_home, cargo_path: $cargo, cargo_sha256: $cargo_hash, cargo_version: ($cargo_version.stdout | str trim), rustc_path: $rustc, rustc_sha256: $rustc_hash, rustc_version: ($rustc_version.stdout | str trim), cargo_command: ['build' '--locked' '--offline' '--manifest-path' ($project | path join Cargo.toml) '--target' $target '--target-dir' $target_dir '--bin' $checked.package '--message-format=json'], cargo_json_sha256: ($built.stdout | hash sha256), cargo_stderr_sha256: ($built.stderr | hash sha256), executable: $exe, executable_sha256: ($exe_bytes | hash sha256), limitations: 'caller inventory and cache are not publication authentication; toolchain, linker, include paths and transitive third-party packages are not authenticated; executable not run'} | to json --indent 2 | save --raw ($output | path join receipt.json)
}
