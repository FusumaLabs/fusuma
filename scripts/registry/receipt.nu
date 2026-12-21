# Read-only primitives for a future registry verifier. No Cargo or Python invocation.
# Keep validated bytes alongside the parsed decision; consumers must recheck the
# same bytes before using a receipt. The filesystem is assumed not to be mutated
# concurrently between checks and subsequent operations.

# Parse strict JSON while rejecting duplicate keys at every object depth.
# Nushell's `from json --strict` rejects malformed syntax but keeps the last
# duplicate, so scan string tokens separately after syntax validation. Decode
# each key with the JSON parser: escaped and literal spellings then compare as
# the same Unicode string, including escaped surrogate pairs.
export def strict-json [content: binary] {
    let text = ($content | decode utf-8)
    if ($text | into binary) != $content {
        error make {msg: 'receipt is not valid UTF-8'}
    }
    let parsed = ($text | from json --strict)
    let chars = ($text | split chars)
    let count = ($chars | length)
    mut stack = []
    mut i = 0
    while $i < $count {
        let c = ($chars | get $i)
        if $c == '"' {
            let start = $i
            $i = $i + 1
            while $i < $count {
                let ch = ($chars | get $i)
                if $ch == '\\' {
                    $i = $i + 2
                } else if $ch == '"' {
                    break
                } else {
                    $i = $i + 1
                }
            }
            if $i >= $count { error make {msg: 'unterminated JSON string'} }
            let end = $i
            mut next = $i + 1
            while $next < $count and (($chars | get $next) in [' ' "\t" "\r" "\n"]) {
                $next = $next + 1
            }
            if $next < $count and ($chars | get $next) == ':' {
                if ($stack | is-empty) or ($stack | last | get kind) != 'object' {
                    error make {msg: 'JSON key outside object'}
                }
                let token = ($chars | skip $start | take ($end - $start + 1) | str join)
                let key = ($token | from json --strict)
                let index = (($stack | length) - 1)
                let frame = ($stack | get $index)
                if $key in $frame.keys {
                    error make {msg: $'duplicate JSON key: ($key)'}
                }
                $stack = ($stack | update $index ($frame | update keys ($frame.keys | append $key)))
            }
        } else if $c == '{' {
            $stack = ($stack | append {kind: object, keys: []})
        } else if $c == '[' {
            $stack = ($stack | append {kind: array, keys: []})
        } else if $c == '}' or $c == ']' {
            if ($stack | is-empty) { error make {msg: 'unbalanced JSON'} }
            $stack = ($stack | drop)
        }
        $i = $i + 1
    }
    if not ($stack | is-empty) { error make {msg: 'unbalanced JSON'} }
    {value: $parsed, bytes: $content}
}

# Compare the receipt itself, not just parsed JSON or a reread's hash.
export def recheck-receipt [receipt: record, current: binary] {
    if $receipt.bytes != $current { error make {msg: 'receipt changed'} }
    $receipt
}

# `$nu.os-info.name` identifies the OS, while `sys host.name` can identify a
# Linux distribution (for example Ubuntu) instead of the Linux kernel.
export def stat-arguments [os: string] {
    if $os == 'linux' {
        ['-c' '%d:%i' '--']
    } else if $os in ['macos' 'freebsd' 'openbsd' 'netbsd'] {
        ['-f' '%d:%i' '--']
    } else {
        error make {msg: $'unsupported host for filesystem identity: ($os)'}
    }
}

# Use device + inode, not only spelling or inode. Fail closed on hosts without
# a supported stat implementation or when stat cannot establish identity.
def directory-id [path: path] {
    let args = (stat-arguments $nu.os-info.name)
    let tool = if ('/usr/bin/stat' | path exists) {
        '/usr/bin/stat'
    } else if ('/bin/stat' | path exists) {
        '/bin/stat'
    } else {
        error make {msg: 'trusted system stat not found'}
    }
    let result = (do { ^$tool ...$args $path } | complete)
    let value = ($result.stdout | str trim)
    if $result.exit_code != 0 or not ($value =~ '^[0-9]+:[0-9]+$') or (($value | split row ':' | get 1) == '0') {
        error make {msg: $'cannot establish directory identity: ($path)'}
    }
    $value
}

# Check an output is absent and not at/below the input, including aliases via
# symlinks or case-insensitive spelling. This does not create the output and is
# not safe against concurrent filesystem changes between checking and use.
export def assert-fresh-output [output: path, registry: path] {
    if '..' in ($output | path split) {
        error make {msg: 'output must not contain parent traversal'}
    }
    let input = ($registry | path expand --strict)
    if ($input | path type) != 'dir' { error make {msg: 'input registry must be a directory'} }
    let input_id = (directory-id $input)
    let absolute = ($output | path expand --no-symlink)
    if ($absolute | path exists --no-symlink) {
        error make {msg: $'output already exists: ($absolute)'}
    }
    mut anchor = $absolute
    while not ($anchor | path exists --no-symlink) {
        let parent = ($anchor | path dirname)
        if $parent == $anchor { error make {msg: 'cannot find output ancestor'} }
        $anchor = $parent
    }
    if not ($anchor | path exists) {
        error make {msg: $'dangling output ancestor: ($anchor)'}
    }
    mut current = ($anchor | path expand --strict)
    if ($current | path type) != 'dir' {
        error make {msg: $'output ancestor is not a directory: ($current)'}
    }
    loop {
        if (directory-id $current) == $input_id {
            error make {msg: $'output is at or below input registry: ($absolute)'}
        }
        let parent = ($current | path dirname)
        if $parent == $current { break }
        $current = $parent
    }
    $absolute
}

# Read-only orchestration: this slice does not claim to verify the Git checkout
# or any registry archives; those checks belong to the remaining port.
export def verify-input [receipt_path: path, registry: path, output: path, revision: string, version: string] {
    let raw = (open --raw $receipt_path | into binary)
    let receipt = (strict-json $raw)
    let decision = $receipt.value
    if not (($decision | describe) | str starts-with 'record') { error make {msg: 'approval must be a JSON object'} }
    let sha = ($decision | get -o source_revision)
    let approved_version = ($decision | get -o version)
    let commits = ($decision | get -o accepted_commits)
    let owner = ($decision | get -o accepted_by)
    let reference = ($decision | get -o acceptance_reference)
    if ($sha | describe) != 'string' or not ($sha =~ '^[0-9a-f]{40}$') or $sha != $revision {
        error make {msg: 'approval revision is invalid or does not match'}
    }
    if ($approved_version | describe) != 'string' or not ($approved_version =~ '^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)(-[0-9A-Za-z.-]+)?(\+[0-9A-Za-z.-]+)?$') or $approved_version != $version {
        error make {msg: 'approval version is invalid or does not match'}
    }
    if not (($commits | describe) | str starts-with 'list<') or ($commits | is-empty) {
        error make {msg: 'approval needs accepted commit SHAs'}
    }
    for commit in $commits {
        if ($commit | describe) != 'string' or not ($commit =~ '^[0-9a-f]{40}$') {
            error make {msg: 'accepted commit must be a full lowercase SHA'}
        }
    }
    if ($commits | uniq | length) != ($commits | length) {
        error make {msg: 'duplicate accepted commit SHA'}
    }
    if ($owner | describe) != 'string' or ($owner | str trim | is-empty) {
        error make {msg: 'approval needs an owner'}
    }
    if ($reference | describe) != 'string' or ($reference | str trim | is-empty) {
        error make {msg: 'approval needs an acceptance reference'}
    }
    let output_path = (assert-fresh-output $output $registry)
    {receipt: $receipt, receipt_path: ($receipt_path | path expand --strict), registry: $registry, output: $output_path}
}

export def recheck-input [verified: record] {
    let raw = (open --raw $verified.receipt_path | into binary)
    recheck-receipt $verified.receipt $raw | ignore
    assert-fresh-output $verified.output $verified.registry | ignore
    $verified
}

# Standalone preflight; intentionally does not stage a registry or run Cargo.
def main [--receipt: path, --registry: path, --output: path, --revision: string, --version: string] {
    if $receipt == null or $registry == null or $output == null or $revision == null or $version == null {
        error make {msg: 'required: --receipt --registry --output --revision --version'}
    }
    let verified = (verify-input $receipt $registry $output $revision $version)
    recheck-input $verified | ignore
    print 'PASS receipt and fresh-output preflight only; Git, archives, Cargo and adapter are not verified'
}
