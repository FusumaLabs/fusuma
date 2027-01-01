#!/usr/bin/env nu
# Build and review the real confined Fusuma Click; no install, launch or sandbox bypass.
const CONFIG = (path self | path dirname | path join '..' '..' 'examples' 'showcase-mobile' 'ubuntu-touch' 'showcase' 'clickable.yaml' | path expand)

export def target [arch: string] {
    match $arch {
        arm64 => { {class: '02', machine: 'b700', triplet: 'aarch64-linux-gnu'} }
        armhf => { {class: '01', machine: '2800', triplet: 'arm-linux-gnueabihf'} }
        _ => { error make {msg: 'target must be arm64 or armhf'} }
    }
}

export def validate-manifest [manifest: record, policy: record, arch: string] {
    target $arch | ignore
    if ($manifest | get -o name) != 'showcase.fusumalabs' or ($manifest | get -o framework) != 'ubuntu-sdk-20.04' or ($manifest | get -o architecture) != $arch {
        error make {msg: 'Click manifest identity, framework or architecture mismatch'}
    }
    if (($manifest | get -o hooks | default {} | columns) != ['showcase']) or (($manifest | get -o hooks.showcase | default {} | columns | sort) != ['apparmor' 'desktop']) or ($manifest | get -o hooks.showcase.apparmor) != 'apparmor.json' or ($manifest | get -o hooks.showcase.desktop) != 'showcase.desktop' {
        error make {msg: 'Click hook paths do not match the reviewed showcase'}
    }
    if (($policy | columns | sort) != ['policy_groups' 'policy_version']) or ($policy | get -o policy_groups) != [] or ($policy | get -o policy_version) != 20.04 {
        error make {msg: 'AppArmor policy must contain only empty groups and version 20.04'}
    }
}

# This is a deliberately narrow reviewed desktop contract, not a general desktop
# file parser. Reject additional groups and keys, including alternate launch
# mechanisms, rather than assuming how a target shell resolves ambiguity.
export def validate-desktop [desktop: string] {
    let lines = ($desktop | lines | each {|line| $line | str trim } | where {|line| ($line | is-not-empty) and not ($line | str starts-with '#') })
    let reviewed = [
        'Name=Fusuma showcase'
        'Exec=fusuma-lomiri'
        'Icon=showcase.svg'
        'Terminal=false'
        'Type=Application'
        'X-Lomiri-Touch=true'
    ]
    if ($lines | first) != '[Desktop Entry]' or ($lines | skip 1 | sort) != ($reviewed | sort) {
        error make {msg: 'desktop entry must contain exactly the reviewed Fusuma launch keys in one section'}
    }
}

# ELF identification bytes: require executable or PIE, target class, LE, version 1,
# and architecture. This is not a dynamic-linker/ABI compatibility check.
export def validate-elf [bytes: binary, arch: string] {
    let t = (target $arch)
    if ($bytes | bytes length) < 20 { error make {msg: 'missing or truncated ELF'} }
    let ident = ($bytes | bytes at 0..6 | encode hex | str lowercase)
    let ty = ($bytes | bytes at 16..17 | encode hex | str lowercase)
    let machine = ($bytes | bytes at 18..19 | encode hex | str lowercase)
    if $ident != $'7f454c46($t.class)0101' or $ty not-in ['0200' '0300'] or $machine != $t.machine {
        error make {msg: 'ELF class, encoding, executable type or architecture mismatch'}
    }
}

# Only exact, non-duplicated paths are read from the archive, never extracted.
export def validate-members [members: list<string>, arch: string] {
    let binary = $'./lib/((target $arch).triplet)/bin/fusuma-lomiri'
    for path in ['./manifest.json' './apparmor.json' './showcase.desktop' './showcase.svg' $binary] {
        if (($members | where {|x| $x == $path } | length) != 1) {
            error make {msg: $'Click must contain exactly one ($path)'}
        }
    }
    $binary
}

def checked [program: string, ...args: string] {
    let result = (do { run-external $program ...$args } | complete)
    if $result.exit_code != 0 { error make {msg: $'($program) failed (($result.exit_code)): ($result.stderr)'} }
    if ($result.stdout | is-not-empty) { print $result.stdout }
    if ($result.stderr | is-not-empty) { print -e $result.stderr }
}

def member [click: path, name: string]: nothing -> binary {
    let result = (do { ^dpkg-deb --fsys-tarfile $click | ^tar -xOf - $name } | complete)
    if $result.exit_code != 0 { error make {msg: $'cannot read ($name) from Click: ($result.stderr)'} }
    $result.stdout | into binary
}

# Takes an explicitly named artifact so an old or unrelated Click is not guessed.
export def inspect [click: path, arch: string] {
    target $arch | ignore
    if not ($click | path exists) or ($click | path type) != 'file' { error make {msg: 'Click must be an existing regular file'} }
    let digest = (open --raw $click | hash sha256)
    checked dpkg-deb '--info' $click
    let listing = (do { ^dpkg-deb --fsys-tarfile $click | ^tar -tf - } | complete)
    if $listing.exit_code != 0 { error make {msg: $'cannot list Click data archive: ($listing.stderr)'} }
    let binary = (validate-members ($listing.stdout | lines) $arch)
    let manifest = (member $click './manifest.json' | decode utf-8 | from json)
    let policy = (member $click './apparmor.json' | decode utf-8 | from json)
    validate-manifest $manifest $policy $arch
    validate-desktop (member $click './showcase.desktop' | decode utf-8)
    validate-elf (member $click $binary) $arch
    checked click-review $click
    if (open --raw $click | hash sha256) != $digest { error make {msg: 'Click changed during inspection or review'} }
    print $'Reviewed actual Click: ($click); sha256=($digest); architecture=($arch). This is not device or runtime acceptance.'
}

def 'main build' [--arch: string, --click: path] {
    target $arch | ignore
    if $nu.os-info.name != 'linux' { error make {msg: 'build requires a prepared Linux Clickable host'} }
    let output = ($click | path expand)
    if ($output | path exists) { error make {msg: 'expected Click path already exists; move it yourself before building'} }
    checked clickable '-c' $CONFIG build '--arch' $arch
    if not ($output | path exists) { error make {msg: 'build did not create the explicitly named Click'} }
    inspect $output $arch
}

def 'main review' [click: path, --arch: string] {
    if $nu.os-info.name != 'linux' { error make {msg: 'review requires Linux and the official Click review tools'} }
    inspect ($click | path expand) $arch
}

def main [] { error make {msg: 'choose build --arch <arm64|armhf> --click <fresh expected output> or review <click> --arch <arm64|armhf>'} }
