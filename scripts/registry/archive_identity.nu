#!/usr/bin/env nu
# Read-only archive identity checks. This is not a registry resolver.
use receipt.nu [strict-json recheck-receipt]
use git_attribution.nu [verify-attribution recheck-attribution]
use ../project.nu [PUBLISH]

# Use system tar without ambient tar/gzip or dynamic-loader options. Archives,
# Git metadata and these tools must be trusted, bounded and stable during use.
def tar [...args: string] {
    let tool = if ('/usr/bin/tar' | path exists) { '/usr/bin/tar' } else if ('/bin/tar' | path exists) { '/bin/tar' } else {
        error make {msg: 'trusted system tar not found'}
    }
    let result = (with-env {} {
        let unsafe = ($env | columns | where {|name|
            let upper = ($name | str uppercase)
            ($upper | str starts-with 'LD_') or ($upper | str starts-with 'DYLD_') or ($upper in ['TAR_OPTIONS' 'GZIP' 'GZIP_OPT' 'POSIXLY_CORRECT'])
        })
        for name in $unsafe { hide-env $name }
        do { ^$tool ...$args } | complete
    })
    if $result.exit_code != 0 { error make {msg: 'archive tar inspection failed'} }
    $result.stdout
}

def check-archive [path: path, name: string, version: string, revision: string, digest: string] {
    let root = $'($name)-($version)'
    if (open --raw $path | hash sha256) != $digest { error make {msg: $'archive checksum mismatch: ($name)'} }
    let names = (tar -- -tzf $path | lines)
    let details = (tar -- -tvzf $path | lines)
    if ($names | is-empty) or ($names | length) != ($details | length) { error make {msg: $'invalid archive listing: ($name)'} }
    mut seen = []
    for i in 0..<($names | length) {
        let member = ($names | get $i)
        let normalized = ($member | str trim --right --char '/')
        if not ($member =~ '^[^\x00-\x1f\x7f\\]+$') or not ($member | str starts-with $'($root)/') {
            error make {msg: $'unsafe archive member: ($name)'}
        }
        if ($normalized | split row '/' | any {|p| $p == '.' or $p == '..' or $p == '' }) or $normalized in $seen {
            error make {msg: $'duplicate or unsafe archive member: ($name)'}
        }
        $seen = ($seen | append $normalized)
        let detail = ($details | get $i)
        if not ($detail | str starts-with '-') and not ($detail | str starts-with 'd') {
            error make {msg: $'non-regular archive member: ($name)'}
        }
    }
    for required in [$'($root)/Cargo.toml' $'($root)/.cargo_vcs_info.json'] {
        let at = ($names | enumerate | where item == $required | get index)
        if ($at | length) != 1 or not (($details | get $at.0) | str starts-with '-') {
            error make {msg: $'missing or non-regular archive identity member: ($name)'}
        }
    }
    let cargo = (tar -- -xOzf $path -- $'($root)/Cargo.toml' | from toml)
    if ($cargo | get -o package.name) != $name or ($cargo | get -o package.version) != $version {
        error make {msg: $'embedded package identity mismatch: ($name)'}
    }
    let vcs_bytes = (tar -- -xOzf $path -- $'($root)/.cargo_vcs_info.json' | into binary)
    let vcs = (strict-json $vcs_bytes).value
    let git = ($vcs | get -o git)
    if not (($git | describe) | str starts-with 'record') { error make {msg: $'invalid embedded VCS identity: ($name)'} }
    let dirty = if 'dirty' in ($git | columns) { $git.dirty } else { false }
    if ($git | get -o sha1) != $revision or $dirty != false or ($vcs | get -o path_in_vcs) != $'crates/($name)' {
        error make {msg: $'embedded VCS identity mismatch: ($name)'}
    }
    if (open --raw $path | hash sha256) != $digest { error make {msg: $'archive changed during inspection: ($name)'} }
}

def check-inventory [att: record, manifest: record] {
    let parsed = (strict-json $manifest.bytes).value
    if $parsed != $manifest.value { error make {msg: 'parsed inventory differs from retained bytes'} }
    let receipt = (strict-json $att.input.receipt.bytes).value
    if ($parsed | get -o source_revision) != $receipt.source_revision or ($parsed | get -o version) != $receipt.version {
        error make {msg: 'archive inventory differs from approved revision or version'}
    }
    let packages = ($parsed | get -o packages)
    if not (($packages | describe) | str starts-with 'record') { error make {msg: 'archive inventory packages must be a record'} }
    if (($packages | columns | sort) != ($PUBLISH | sort)) { error make {msg: 'archive inventory must name exactly the committed publish set'} }
    let expected = ($PUBLISH | each {|name| $'($name)-($receipt.version).crate'} | sort)
    let entries = (ls -a $att.input.registry | where {|it| $it.name | str lowercase | str ends-with '.crate' })
    let found = ($entries | each {|it| $it.name | path basename } | sort)
    if $found != $expected { error make {msg: 'archive directory does not contain exactly the expected crate files'} }
    if ($entries | any {|it| $it.type != 'file' }) { error make {msg: 'archive files must be regular files, not symlinks'} }
    for name in $PUBLISH {
        let digest = ($packages | get $name)
        if ($digest | describe) != 'string' or not ($digest =~ '^[0-9a-f]{64}$') { error make {msg: $'invalid archive digest: ($name)'} }
        let path = ($att.input.registry | path join $'($name)-($receipt.version).crate')
        check-archive $path $name $receipt.version $receipt.source_revision $digest
    }
}

# `att` must be returned by verify-attribution; it is rechecked before and
# after archive inspection. Only validated manifest bytes are retained.
export def verify-archives [att: record, manifest_path: path] {
    recheck-attribution $att | ignore
    let path = ($manifest_path | path expand --strict)
    let raw = (open --raw $path | into binary)
    let manifest = (strict-json $raw)
    check-inventory $att $manifest
    recheck-receipt $manifest (open --raw $path | into binary) | ignore
    recheck-attribution $att | ignore
    {attribution: $att, manifest: $manifest, manifest_path: $path}
}

export def recheck-archives [verified: record] {
    recheck-attribution $verified.attribution | ignore
    recheck-receipt $verified.manifest (open --raw $verified.manifest_path | into binary) | ignore
    check-inventory $verified.attribution $verified.manifest
    recheck-receipt $verified.manifest (open --raw $verified.manifest_path | into binary) | ignore
    recheck-attribution $verified.attribution | ignore
    $verified
}

# Read-only standalone entry point; no Cargo, index or dependency resolution.
def main [--receipt: path, --registry: path, --output: path, --source: path, --revision: string, --version: string, --manifest: path] {
    if $receipt == null or $registry == null or $output == null or $source == null or $revision == null or $version == null or $manifest == null {
        error make {msg: 'required: --receipt --registry --output --source --revision --version --manifest'}
    }
    let att = (verify-attribution $receipt $registry $output $source $revision $version)
    let checked = (verify-archives $att $manifest)
    recheck-archives $checked | ignore
    print 'PASS archive and attribution identity only; signatures, index, resolution and Cargo are not verified'
}
