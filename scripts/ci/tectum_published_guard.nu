#!/usr/bin/env nu
# Evaluate only caller-supplied audited files; this script never invokes Cargo.
use ../registry/receipt.nu [strict-json]
use ../registry/tectum_published_guard.nu [check-tectum-published]

def bytes [path: string] { open --raw $path | into binary }

def main [spec: path] {
    let input = (bytes ($spec | path expand))
    if ($input | bytes length) > 1048576 { error make {msg: 'oversized spec'} }
    let s = (strict-json $input).value
    if (($s | columns | sort) != ['allowed' 'configs' 'lock' 'manifests' 'metadata' 'version']) { error make {msg: 'unexpected spec fields'} }
    let manifests = ($s.manifests | each {|p| {path: $p, bytes: (bytes $p)} })
    let configs = ($s.configs | each {|p| {path: $p, bytes: (bytes $p)} })
    check-tectum-published $s.version $s.allowed (bytes $s.lock) (bytes $s.metadata) $manifests $configs | to json --indent 2
}
