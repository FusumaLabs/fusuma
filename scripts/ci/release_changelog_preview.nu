#!/usr/bin/env nu
# Local, deterministic preview; stdout only, no tags, edits or network.
def git [root: path, ...args: string] {
    let r = (do { cd $root; ^git ...$args } | complete)
    if $r.exit_code != 0 { error make {msg: $'git failed: ($args | str join " ")'} }
    $r.stdout | str trim
}

# base is the clean pre-bump commit; its timestamp becomes the virtual release
# date. Require exact tag identity so a changed local tag cannot change output.
export def preview [root: path, base: string, previous_tag: string, previous_sha: string] {
    if not ($base =~ '^[0-9a-f]{40}$') or not ($previous_sha =~ '^[0-9a-f]{40}$') { error make {msg: 'full lowercase commit SHA required'} }
    if (git $root rev-parse "--show-toplevel" | path expand) != ($root | path expand --strict) or (git $root rev-parse HEAD) != $base or (git $root status "--porcelain" "--untracked-files=all" | is-not-empty) { error make {msg: 'clean exact base checkout required'} }
    if (git $root rev-parse $'($previous_tag)^{commit}') != $previous_sha { error make {msg: 'previous tag identity mismatch'} }
    let ancestor = (do { cd $root; ^git merge-base --is-ancestor $previous_sha $base } | complete)
    if $ancestor.exit_code != 0 { error make {msg: 'previous release is not an ancestor'} }
    if (git $root tag "--list" 'v0.5.0' | is-not-empty) { error make {msg: 'v0.5.0 already exists locally'} }
    if (do { ^git-cliff --version } | str trim) != 'git-cliff 2.14.2' { error make {msg: 'git-cliff 2.14.2 required'} }
    let timestamp = (git $root show '-s' '--format=%ct' $base | into int)
    let rendered = (with-env {} {
        for name in ($env | columns) { if ($name | str uppercase | str starts-with 'GIT_CLIFF_') { hide-env $name } }
        cd $root
        let context = (do { ^git-cliff --offline --no-exec --use-branch-tags --tag v0.5.0 --context } | complete)
        if $context.exit_code != 0 { error make {msg: 'git-cliff context failed'} }
        let parsed = ($context.stdout | from json)
        if ($parsed | length) == 0 or $parsed.0.version != 'v0.5.0' { error make {msg: 'virtual release context missing'} }
        let pinned = ($parsed | update 0.timestamp $timestamp | to json --raw)
        let output = (do { $pinned | ^git-cliff --offline --no-exec --from-context - } | complete)
        if $output.exit_code != 0 { error make {msg: 'git-cliff render failed'} }
        $output.stdout
    })
    if (git $root rev-parse HEAD) != $base or (git $root status "--porcelain" "--untracked-files=all" | is-not-empty) or (git $root rev-parse $'($previous_tag)^{commit}') != $previous_sha { error make {msg: 'checkout or previous tag changed during preview'} }
    $rendered
}

def main [--root: path, --base-sha: string] {
    if $root == null or $base_sha == null { error make {msg: 'required: --root <checkout> --base-sha <full SHA>'} }
    preview $root $base_sha 'v0.4.0' 'b84b9cf2686fcb0e0c762a10c4be5ef4b611dcc9' | print --no-newline
}
