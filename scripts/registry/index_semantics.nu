#!/usr/bin/env nu
# Opt-in, pure checks on already snapshotted registry bytes and an already
# inspected package manifest. Does not verify provenance, resolve features,
# contact endpoints, inspect archives, or authorize a Cargo invocation.
use receipt.nu [strict-json]
use index_identity.nu [index-path]

def record-like [x: any] { ($x | describe) | str starts-with 'record' }
def list-like [x: any] { let t = ($x | describe); ($t | str starts-with 'list<') or ($t | str starts-with 'table<') }

def valid-text [x: any, max: int] {
    ($x | describe) == 'string' and not ($x | is-empty) and ($x | str length) <= $max and not ($x =~ '[\x00-\x1f\x7f]')
}

# Compare literal approved config, without interpreting a URL as a trusted
# endpoint. Extra keys and auth-enabled configurations are outside this subset.
export def check-index-config [bytes: binary, expected_dl: string, expected_api: any] {
    let config = (strict-json $bytes).value
    if not (record-like $config) { error make {msg: 'index config is not an object'} }
    let columns = ($config | columns)
    if ($columns | any {|k| $k not-in ['dl' 'api' 'auth-required'] }) { error make {msg: 'unsupported index config field'} }
    if not (valid-text $expected_dl 2048) or not ($expected_dl | str starts-with 'https://') or ($config | get -o dl) != $expected_dl { error make {msg: 'index download template does not match approval'} }
    if $expected_api != null and (not (valid-text $expected_api 2048) or not ($expected_api | str starts-with 'https://')) { error make {msg: 'invalid expected API endpoint'} }
    if ('api' in $columns and not (valid-text $config.api 2048)) or ($config | get -o api) != $expected_api { error make {msg: 'index API does not match approval'} }
    if 'auth-required' in $columns and ($config | get 'auth-required') != false { error make {msg: 'authenticated or malformed registry unsupported'} }
    {sha256: ($bytes | hash sha256), outcome: 'literal-config-match-only'}
}

# A sorted table makes equality independent of object/list ordering. Feature
# expressions are compared literally, never interpreted as resolver output.
def feature-rows [value: any] {
    if not (record-like $value) { error make {msg: 'features must be an object/table'} }
    mut out = []
    for key in ($value | columns | sort) {
        if not (valid-text $key 256) or not ($key =~ '^[A-Za-z0-9_][A-Za-z0-9_.+\-]*$') { error make {msg: 'invalid feature name'} }
        let values = ($value | get $key)
        if not (list-like $values) { error make {msg: 'feature values must be a list'} }
        for item in $values {
            if not (valid-text $item 512) { error make {msg: 'invalid feature expression'} }
        }
        if ($values | uniq | length) != ($values | length) { error make {msg: 'duplicate feature expression'} }
        $out = ($out | append {name: $key, values: ($values | sort)})
    }
    $out
}

# Cargo index schema v2 separates newer expressions into features2. This only
# accepts explicit definitions that are an exact partition of the manifest;
# generated or implicit additions can cause conservative false rejections.
export def compare-published-features [manifest: record, row: record] {
    let package = ($manifest | get -o package)
    if not (record-like $package) { error make {msg: 'manifest package missing'} }
    if not (valid-text ($package | get -o name) 128) or not (valid-text ($package | get -o version) 128) or ($package | get -o name) != ($row | get -o name) or ($package | get -o version) != ($row | get -o vers) { error make {msg: 'package/index identity mismatch'} }
    let links = ($package | get -o links)
    if $links != null and not (valid-text $links 256) { error make {msg: 'invalid manifest links'} }
    if ($row | get -o links) != $links { error make {msg: 'package/index links mismatch'} }
    let version = if 'v' in ($row | columns) { $row.v } else { 1 }
    if ($version | describe) != 'int' or $version not-in [1 2] { error make {msg: 'unsupported index schema'} }
    let original = ($manifest | get -o features)
    let expected = (feature-rows (if $original == null { {} } else { $original }))
    let primary = (feature-rows ($row | get -o features))
    let secondary_value = ($row | get -o features2)
    if 'features2' in ($row | columns) and ($version == 1 or $secondary_value == null) { error make {msg: 'features2 requires an object in index schema v2'} }
    let secondary = (feature-rows (if $secondary_value == null { {} } else { $secondary_value }))
    let secondary_names = ($secondary | each {|feature| $feature.name })
    if ($primary | any {|feature| $feature.name in $secondary_names }) { error make {msg: 'feature key appears in both index fields'} }
    let actual = ($primary | append $secondary | sort-by name)
    if $actual != $expected { error make {msg: 'archive/index feature definitions differ'} }
    {outcome: 'literal-feature-and-links-match-only', schema: $version}
}

# Caller must pass the exact snapshot from verify-index/recheck-index and an
# independently bound archive manifest. Identity and rechecks are not redone.
export def check-snapshot-semantics [snapshot: list, manifest: record, expected_dl: string, expected_api: any] {
    let configs = ($snapshot | where path == 'config.json')
    if ($configs | length) != 1 { error make {msg: 'missing or duplicate index config'} }
    let checked = (check-index-config $configs.0.bytes $expected_dl $expected_api)
    let name = ($manifest | get -o package.name)
    let version = ($manifest | get -o package.version)
    if not (valid-text $name 128) or not (valid-text $version 128) { error make {msg: 'manifest identity missing'} }
    let paths = ($snapshot | where path == (index-path $name))
    if ($paths | length) != 1 { error make {msg: 'missing or duplicate index file'} }
    let bytes = $paths.0.bytes
    let text = ($bytes | decode utf-8)
    if ($text | into binary) != $bytes { error make {msg: 'invalid index UTF-8'} }
    let lines = ($text | split row "\n")
    mut found = []
    for line in $lines {
        if ($line | is-empty) { continue }
        let row = (strict-json ($line | into binary)).value
        if ($row | get -o name) == $name and ($row | get -o vers) == $version { $found = ($found | append $row) }
    }
    if ($found | length) != 1 { error make {msg: 'matching index row is not unique'} }
    let feature_check = (compare-published-features $manifest $found.0)
    {outcome: 'snapshot-literal-consistency-only', config: $checked, index_sha256: ($bytes | hash sha256), features: $feature_check}
}
