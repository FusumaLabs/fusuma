#!/usr/bin/env nu
# Host-side preflight only. It never boots, installs, launches or changes a guest.
use ubuntu_touch_click.nu [inspect]

export def validate-identities [arch: string, image_sha256: string, click_sha256: string] {
    if $arch != 'arm64' { error make {msg: 'headless preflight currently requires an arm64 guest and Click'} }
    for hash in [$image_sha256 $click_sha256] {
        if not ($hash =~ '^[0-9a-f]{64}$') { error make {msg: 'each artifact requires a full lowercase SHA-256'} }
    }
}

# Reject symlinks, directories and zero-length inputs. Do not follow a guessed image path.
export def regular-artifact [artifact: path] {
    if not ($artifact | path exists) { error make {msg: $'missing artifact: ($artifact)'} }
    let item = (ls --all --directory $artifact | first)
    if $item.type != 'file' or $item.size == 0b { error make {msg: $'artifact must be a nonempty regular file: ($artifact)'} }
}

export def verify-artifact [artifact: path, expected: string] {
    regular-artifact $artifact
    let result = (do { ^sha256sum --binary $artifact } | complete)
    if $result.exit_code != 0 { error make {msg: $'sha256sum failed for ($artifact): ($result.stderr)'} }
    let actual = ($result.stdout | split row ' ' | first)
    if $actual != $expected { error make {msg: $'artifact SHA-256 mismatch: ($artifact)'} }
}

# Explicit opt-in; identity and tool presence are prerequisites, not VM support.
def 'main preflight' [--arch: string, --image: path, --image-sha256: string, --click: path, --click-sha256: string] {
    validate-identities $arch $image_sha256 $click_sha256
    if $nu.os-info.name != 'linux' { error make {msg: 'preflight needs a trusted Linux arm64 QEMU/KVM host'} }
    let host = (do { ^uname -m } | complete)
    if $host.exit_code != 0 or ($host.stdout | str trim) != 'aarch64' { error make {msg: 'arm64 KVM preflight requires an aarch64 Linux host'} }
    for name in [qemu-system-aarch64 qemu-img sha256sum dpkg-deb tar click-review] {
        if (which $name | is-empty) { error make {msg: $'missing required tool: ($name)'} }
    }
    let kvm_read = (do { ^test -r /dev/kvm } | complete)
    let kvm_write = (do { ^test -w /dev/kvm } | complete)
    if $kvm_read.exit_code != 0 or $kvm_write.exit_code != 0 { error make {msg: 'read/write access to /dev/kvm is required; do not weaken runner isolation'} }
    verify-artifact $image $image_sha256
    verify-artifact $click $click_sha256
    inspect $click $arch
    # Inspect also hashes the Click across review; bind it again to the caller's expected bytes.
    verify-artifact $click $click_sha256
    print 'Preflight only: inputs and host tools are present. Guest compatibility, boot, Click install, confinement and UI are NOT verified.'
    print 'No guest automation is currently enabled: a supported Lomiri VM/image and safe install, launch, confinement and input protocol must first be verified.'
}

# Never let a successful prerequisite check masquerade as an executed smoke test.
def 'main run' [] {
    error make {msg: 'Lomiri VM smoke test is unavailable: no verified supported VM image or guest automation protocol; no guest was launched'}
}

def main [] { error make {msg: 'choose preflight --arch arm64 --image <file> --image-sha256 <hash> --click <file> --click-sha256 <hash>, or run (currently unavailable)'} }
