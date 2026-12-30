#!/usr/bin/env nu
# Linux phone showcase. Operates on an explicitly owned prefix; no sudo or provisioning.
const ROOT = (path self | path dirname | path dirname)
const APP = 'org.fusuma.Showcase'
const BIN = 'fusuma-showcase-mobile'
const DESKTOP = ($ROOT | path join 'examples/showcase-mobile/linux/org.fusuma.Showcase.desktop')

# Keep the desktop Exec line literal: desktop-file command parsing is not shell parsing.
export def install-paths [prefix: string] {
    if not ($prefix | str starts-with '/') { error make {msg: 'prefix must be absolute'} }
    let p = ($prefix | path expand)
    if not ($p | str starts-with '/') or not ($p =~ '^/[A-Za-z0-9_./-]+$') or $p == '/' {
        error make {msg: 'prefix must be a non-root absolute path without spaces or desktop Exec metacharacters'}
    }
    {prefix: $p, binary: ($p | path join bin $BIN), desktop: ($p | path join share applications $'($APP).desktop')}
}

export def desktop-content [prefix: string] {
    let paths = (install-paths $prefix)
    let template = (open --raw $DESKTOP)
    let expected = $'Exec=($BIN)'
    if ($template | lines | where {|line| $line == $expected } | length) != 1 { error make {msg: 'invalid desktop template'} }
    $template | str replace $expected $'Exec=($paths.binary)'
}

# `path exists` alone misses dangling destination symlinks.
def entry-exists [p: string] { try { (ls -a -D $p | length) != 0 } catch { false } }

# Stages only into a prefix the caller owns; refuse existing files instead of replacing them.
export def install-showcase [binary: string, prefix: string] {
    let p = (install-paths $prefix)
    if not ($binary | path exists) or (($binary | path type) != 'file') { error make {msg: 'binary must be an existing regular file'} }
    if (entry-exists $p.binary) or (entry-exists $p.desktop) { error make {msg: 'showcase destination already exists; refusing overwrite'} }
    mkdir ($p.binary | path dirname) ($p.desktop | path dirname)
    cp $binary $p.binary
    ^chmod 755 $p.binary
    if $env.LAST_EXIT_CODE != 0 { error make {msg: 'cannot set executable permissions'} }
    desktop-content $prefix | save $p.desktop
    print $'installed ($p.binary) and ($p.desktop)'
}

# Cargo's environment and config can otherwise silently select a cross target.
# This only reads a compiler-reported target, not the kernel or an artifact's ABI.
export def native-linux-target [result: record] {
    if $result.exit_code != 0 { error make {msg: 'rustc host query failed'} }
    let hosts = ($result.stdout | lines | where {|line| $line =~ '^host[[:space:]]*:' })
    if ($hosts | length) != 1 or not ($hosts.0 =~ '^host: [A-Za-z0-9_]+(-[A-Za-z0-9_]+)+$') {
        error make {msg: 'rustc must report exactly one well-formed host target'}
    }
    let target = ($hosts.0 | str substring 6..)
    if not ($target | str contains '-linux-') { error make {msg: 'rustc host target must be Linux'} }
    $target
}

export def native-build-args [target: string] {
    [build --locked --offline --release -j 2 -p fusuma-showcase-mobile --bin fusuma-showcase-mobile --features fusuma-platform-desktop/accessibility --target $target]
}

# An explicit operator action, on native Linux, using the existing offline cache.
def 'main build' [] {
    if $nu.os-info.name != 'linux' { error make {msg: 'native Linux build required'} }
    cd $ROOT
    let compiler = ($env.RUSTC? | default 'rustc')
    let result = (do { ^$compiler -vV } | complete)
    let target = (native-linux-target $result)
    let args = (native-build-args $target)
    ^cargo ...$args
    if $env.LAST_EXIT_CODE != 0 { error make {msg: 'showcase build failed'} }
    print $'built for compiler-reported host ($target); executable is under <target-dir>/($target)/release/($BIN)'
}

def 'main install' [binary: string, --prefix: string = ($nu.home-dir | path join '.local')] {
    if $nu.os-info.name != 'linux' { error make {msg: 'Linux installation required'} }
    install-showcase $binary $prefix
}

def 'main run' [--prefix: string = ($nu.home-dir | path join '.local')] {
    if $nu.os-info.name != 'linux' { error make {msg: 'Linux session required'} }
    let executable = (install-paths $prefix).binary
    if not ($executable | path exists) { error make {msg: 'install the showcase first'} }
    ^$executable
    if $env.LAST_EXIT_CODE != 0 { error make {msg: 'showcase exited unsuccessfully'} }
}

def main [] { help main }
