#!/usr/bin/env nu
# Additional, opt-in archive content checks. This never stages or runs Cargo.
use receipt.nu [strict-json]
use index_identity.nu [index-path]
use third_party_adapter.nu [recheck-third-party]
use ../project.nu [PUBLISH]

# Trusted system tar, with ambient tar/gzip and dynamic-loader hooks removed.
# Like archive_identity.nu this assumes bounded trusted input, system tools and
# a filesystem not concurrently mutated between or during checks.
def tar [...args: string] {
    let tool = if ('/usr/bin/tar' | path exists) { '/usr/bin/tar' } else if ('/bin/tar' | path exists) { '/bin/tar' } else { error make {msg: 'trusted system tar not found'} }
    let result = (with-env {} {
        let unsafe = ($env | columns | where {|name|
            let upper = ($name | str uppercase)
            ($upper | str starts-with 'LD_') or ($upper | str starts-with 'DYLD_') or $upper in ['TAR_OPTIONS' 'GZIP' 'GZIP_OPT' 'POSIXLY_CORRECT']
        })
        for name in $unsafe { hide-env $name }
        do { ^$tool ...$args } | complete
    })
    if $result.exit_code != 0 or ($result.stdout | describe) != 'string' { error make {msg: 'tar inspection failed or returned non-text output'} }
    $result.stdout
}

def valid-name [name: any] { ($name | describe) == 'string' and ($name =~ '^[A-Za-z0-9_-]+$') and ($name | str length) <= 128 }

def features [value: any] {
    let xs = if $value == null { [] } else { $value }
    if not (($xs | describe) | str starts-with 'list<') or ($xs | any {|x| ($x | describe) != 'string' }) or ($xs | uniq | length) != ($xs | length) { error make {msg: 'invalid dependency feature list'} }
    $xs | sort
}

# Compare canonical JSON strings instead of sorting records containing nulls.
def dep-key [alias: any, package: any, req: any, kind: any, target: any, optional: any, default_features: any, feature_list: any] {
    if not (valid-name $alias) or not (valid-name $package) or ($req | describe) != 'string' or ($req | is-empty) or ($req | str length) > 256 or ($req =~ '[\r\n\x00]') or $kind not-in ['normal' 'dev' 'build'] or ($target != null and ($target | describe) != 'string') or ($optional | describe) != 'bool' or ($default_features | describe) != 'bool' {
        error make {msg: 'invalid dependency declaration'}
    }
    {alias: $alias, package: $package, req: $req, kind: $kind, target: $target, optional: $optional, default_features: $default_features, features: (features $feature_list)} | to json --raw
}

def manifest-section [container: record, section: string, kind: string, target: any] {
    let deps = ($container | get -o $section)
    if $deps == null { return [] }
    if not (($deps | describe) | str starts-with 'record') { error make {msg: 'manifest dependency section must be a table'} }
    mut out = []
    for alias in ($deps | columns) {
        let value = ($deps | get $alias)
        let spec = if ($value | describe) == 'string' { {version: $value} } else { $value }
        if not (($spec | describe) | str starts-with 'record') { error make {msg: 'unsupported manifest dependency'} }
        let columns = ($spec | columns)
        if ($columns | any {|k| $k not-in ['version' 'package' 'features' 'optional' 'default-features' 'default_features'] }) or ('default-features' in $columns and 'default_features' in $columns) {
            error make {msg: 'unsupported manifest dependency source or field'}
        }
        let package = if 'package' in $columns { $spec.package } else { $alias }
        let optional = if 'optional' in $columns { $spec.optional } else { false }
        let defaults = if 'default-features' in $columns { $spec | get 'default-features' } else if 'default_features' in $columns { $spec.default_features } else { true }
        $out = ($out | append (dep-key $alias $package ($spec | get -o version) $kind $target $optional $defaults ($spec | get -o features)))
    }
    $out
}

# Public pure comparison helper. Exact spelling is deliberately conservative:
# semantically equivalent but differently written version requirements fail.
export def compare-dependencies [manifest: record, index_deps: list] {
    if ($manifest | columns | any {|k| $k in ['patch' 'replace' 'workspace' 'dev_dependencies' 'build_dependencies'] }) { error make {msg: 'unsupported manifest workspace, override or legacy dependency section'} }
    mut expected = []
    for pair in [[dependencies normal] [dev-dependencies dev] [build-dependencies build]] {
        $expected = ($expected | append (manifest-section $manifest $pair.0 $pair.1 null))
    }
    let targets = ($manifest | get -o target)
    if $targets != null {
        if not (($targets | describe) | str starts-with 'record') { error make {msg: 'manifest target must be a table'} }
        for target in ($targets | columns) {
            let container = ($targets | get $target)
            if not (($container | describe) | str starts-with 'record') { error make {msg: 'target entry must be a table'} }
            if ($container | columns | any {|k| $k in ['dev_dependencies' 'build_dependencies'] }) { error make {msg: 'unsupported legacy target dependency section'} }
            for pair in [[dependencies normal] [dev-dependencies dev] [build-dependencies build]] {
                $expected = ($expected | append (manifest-section $container $pair.0 $pair.1 $target))
            }
        }
    }
    mut found = []
    for dep in $index_deps {
        let alias = ($dep | get -o name)
        let package = if ($dep | get -o package) == null { $alias } else { $dep.package }
        let kind = if ($dep | get -o kind) == null { 'normal' } else { $dep.kind }
        let registry = ($dep | get -o registry)
        if $registry != null and $registry != 'https://github.com/rust-lang/crates.io-index' { error make {msg: 'unsupported index registry'} }
        if ($dep | get -o features) == null { error make {msg: 'index dependency features missing'} }
        $found = ($found | append (dep-key $alias $package ($dep | get -o req) $kind ($dep | get -o target) ($dep | get -o optional) ($dep | get -o default_features) ($dep | get -o features)))
    }
    if ($expected | uniq | length) != ($expected | length) or ($found | uniq | length) != ($found | length) or ($expected | sort) != ($found | sort) {
        error make {msg: 'archive manifest and index dependency declarations differ'}
    }
}

# Read-only content check of one already identity-selected archive. The caller
# must independently bind row and checksum to an index and approval.
export def inspect-archive-content [path: path, name: string, version: string, checksum: string, index_deps: list] {
    if not (valid-name $name) or not ($version =~ '^[0-9][0-9A-Za-z.+-]*$') or ($version | str length) > 128 or not ($checksum =~ '^[0-9a-f]{64}$') { error make {msg: 'invalid archive identity'} }
    let entry = (ls --all --directory $path | first)
    if $entry.type != 'file' or (open --raw $path | hash sha256) != $checksum { error make {msg: 'archive file or checksum mismatch'} }
    let root = $'($name)-($version)'
    let names = (tar -- -tzf $path | lines)
    let details = (tar -- -tvzf $path | lines)
    if ($names | is-empty) or ($names | length) != ($details | length) { error make {msg: 'invalid archive listing'} }
    mut seen = []
    for i in 0..<($names | length) {
        let member = ($names | get $i)
        let normalized = ($member | str trim --right --char '/')
        if not ($member =~ '^[^\x00-\x1f\x7f\\]+$') or not ($member | str starts-with $'($root)/') or ($normalized | split row '/' | any {|p| $p in ['' '.' '..'] }) or $normalized in $seen {
            error make {msg: 'unsafe or duplicate archive member'}
        }
        let detail = ($details | get $i)
        if not ($detail | str starts-with '-') and not ($detail | str starts-with 'd') { error make {msg: 'archive contains non-regular member'} }
        $seen = ($seen | append $normalized)
    }
    let manifest = $'($root)/Cargo.toml'
    let at = ($names | enumerate | where item == $manifest | get index)
    if ($at | length) != 1 or not (($details | get $at.0) | str starts-with '-') { error make {msg: 'missing regular archive manifest'} }
    let text = (tar -- -xOzf $path -- $manifest)
    let cargo = ($text | from toml)
    if ($cargo | get -o package.name) != $name or ($cargo | get -o package.version) != $version { error make {msg: 'embedded package identity mismatch'} }
    compare-dependencies $cargo $index_deps
    if (open --raw $path | hash sha256) != $checksum { error make {msg: 'archive changed during content inspection'} }
    {name: $name, version: $version, checksum: $checksum, manifest_sha256: ($text | hash sha256)}
}

def candidate-deps [snapshot: list, name: string, version: string] {
    let file = ($snapshot | where path == (index-path $name))
    if ($file | length) != 1 { error make {msg: 'candidate index file missing'} }
    let lines = ($file.0.bytes | decode utf-8 | lines | where {|line| not ($line | str trim | is-empty) })
    if ($lines | length) != 1 { error make {msg: 'candidate index row not unique'} }
    let row = (strict-json ($lines.0 | into binary)).value
    if ($row | get -o name) != $name or ($row | get -o vers) != $version { error make {msg: 'candidate index identity mismatch'} }
    let deps = ($row | get -o deps)
    let typ = ($deps | describe)
    if not (($typ | str starts-with 'list<') or ($typ | str starts-with 'table<')) { error make {msg: 'candidate index dependencies missing'} }
    $deps
}

# Optional stronger evidence; it does not change the existing inventory API.
export def verify-archive-contents [inventory: record] {
    recheck-third-party $inventory | ignore
    let archives = $inventory.index.archives
    let version = $archives.manifest.value.version
    let registry = $archives.attribution.input.registry
    mut contents = []
    for name in $PUBLISH {
        let path = ($registry | path join $'($name)-($version).crate')
        let deps = (candidate-deps $inventory.index.snapshot $name $version)
        $contents = ($contents | append (inspect-archive-content $path $name $version ($archives.manifest.value.packages | get $name) $deps))
    }
    for package in $inventory.inventory {
        let path = ($inventory.directory | path join $'($package.name)-($package.version).crate')
        $contents = ($contents | append (inspect-archive-content $path $package.name $package.version $package.checksum $package.deps))
    }
    recheck-third-party $inventory | ignore
    {inventory: $inventory, contents: $contents, outcome: 'content-consistency-only'}
}

export def recheck-archive-contents [verified: record] {
    let current = (verify-archive-contents $verified.inventory)
    if $current != $verified { error make {msg: 'archive contents evidence changed'} }
    $verified
}
