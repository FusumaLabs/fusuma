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

# An explicit operator action, on native Linux, using the existing offline cache.
def 'main build' [] {
    if $nu.os-info.name != 'linux' { error make {msg: 'native Linux build required'} }
    cd $ROOT
    ^cargo build --locked --offline --release -j 2 -p fusuma-showcase-mobile --bin fusuma-showcase-mobile --features fusuma-platform-desktop/accessibility
    if $env.LAST_EXIT_CODE != 0 { error make {msg: 'showcase build failed'} }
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
