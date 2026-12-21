#!/usr/bin/env nu
# Read-only Git attribution bound to the exact receipt validated by receipt.nu.
use receipt.nu [strict-json verify-input recheck-input assert-fresh-output]
use ../project.nu [PUBLISH]
const THIS_FILE = (path self)

# Exclude ambient repository/object/config overrides and dynamic-loader hooks.
# Git itself and the checkout metadata must still be trusted. No shell is used.
def git [source: path, ...args: string] {
    let tool = if ('/usr/bin/git' | path exists) { '/usr/bin/git' } else if ('/bin/git' | path exists) { '/bin/git' } else {
        error make {msg: 'trusted system git not found'}
    }
    let result = (with-env {} {
        let unsafe = ($env | columns | where {|name|
            let upper = ($name | str uppercase)
            ($upper | str starts-with 'GIT_') or ($upper | str starts-with 'LD_') or ($upper | str starts-with 'DYLD_')
        })
        for name in $unsafe { hide-env $name }
        with-env {GIT_NO_REPLACE_OBJECTS: '1', GIT_GRAFT_FILE: '/dev/null', GIT_CONFIG_NOSYSTEM: '1', GIT_CONFIG_GLOBAL: '/dev/null', GIT_CONFIG_SYSTEM: '/dev/null', GIT_TERMINAL_PROMPT: '0', GIT_OPTIONAL_LOCKS: '0'} {
            do { ^$tool -C $source -c core.fsmonitor=false -c core.hooksPath=/dev/null ...$args } | complete
        }
    })
    if $result.exit_code != 0 { error make {msg: $'git attribution command failed: ($args | first)'} }
    $result.stdout
}

def check-source [source: path, input: record] {
    let approval = (strict-json $input.receipt.bytes).value
    if $approval != $input.receipt.value { error make {msg: 'parsed approval differs from retained receipt bytes'} }
    let root = ($source | path expand --strict)
    if ($root | path type) != 'dir' { error make {msg: 'source must be a checkout root'} }
    assert-fresh-output $input.output $root | ignore
    let git_root = (git $root -- rev-parse --show-toplevel | str trim | path expand --strict)
    if $git_root != $root { error make {msg: 'source must be the checkout root'} }
    let revision = $approval.source_revision
    if (git $root -- rev-parse --verify 'HEAD^{commit}' | str trim) != $revision {
        error make {msg: 'checkout HEAD differs from approved revision'}
    }
    if not (git $root -- status --porcelain --untracked-files=all --ignore-submodules=none | is-empty) {
        error make {msg: 'source checkout must be clean'}
    }
    # Git status can hide modified tracked files with either index flag.
    let index = (git $root -- ls-files -v | lines)
    if ($index | any {|line| not ($line | str starts-with 'H ') }) {
        error make {msg: 'source index has hidden or abnormal tracked entries'}
    }
    for commit in $approval.accepted_commits {
        if (git $root -- cat-file -t $commit | str trim) != 'commit' {
            error make {msg: 'accepted object must be a commit'}
        }
        git $root -- merge-base --is-ancestor $commit $revision | ignore
    }
    let manifest = (git $root -- cat-file blob $'($revision):Cargo.toml' | from toml)
    if ($manifest | get -o workspace.package.version) != $approval.version {
        error make {msg: 'approved version differs from committed workspace version'}
    }
    # Bind the imported trusted PUBLISH list to the committed release script.
    # A different version of that script requires a matching verifier checkout.
    let project = ($THIS_FILE | path dirname | path join '../project.nu')
    if (git $root -- cat-file blob $'($revision):scripts/project.nu') != (open --raw $project) {
        error make {msg: 'committed release list source differs from verifier'}
    }
    for name in $PUBLISH {
        let crate = (git $root -- cat-file blob $'($revision):crates/($name)/Cargo.toml' | from toml)
        let version = ($crate | get -o package.version)
        if ($crate | get -o package.name) != $name or ($version != $approval.version and $version != {workspace: true}) {
            error make {msg: $'committed crate name or version differs from approval: ($name)'}
        }
    }
    $root
}

# The receipt is parsed and validated exactly once, then its retained bytes are
# rechecked after Git. No result or output directory is written by this slice.
export def verify-attribution [receipt_path: path, registry: path, output: path, source: path, revision: string, version: string] {
    let input = (verify-input $receipt_path $registry $output $revision $version)
    let root = (check-source $source $input)
    recheck-input $input | ignore
    {input: $input, source: $root}
}

# Recheck both the exact original bytes/output and the live checkout identity.
export def recheck-attribution [verified: record] {
    recheck-input $verified.input | ignore
    check-source $verified.source $verified.input | ignore
    recheck-input $verified.input | ignore
    $verified
}

# This deliberately does not inspect archives or invoke Cargo.
def main [--receipt: path, --registry: path, --output: path, --source: path, --revision: string, --version: string] {
    if $receipt == null or $registry == null or $output == null or $source == null or $revision == null or $version == null {
        error make {msg: 'required: --receipt --registry --output --source --revision --version'}
    }
    let verified = (verify-attribution $receipt $registry $output $source $revision $version)
    recheck-attribution $verified | ignore
    print 'PASS receipt, fresh-output and Git attribution preflight only; archives, Cargo and adapter are not verified'
}
