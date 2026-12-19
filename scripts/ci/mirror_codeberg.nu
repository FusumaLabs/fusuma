#!/usr/bin/env nu
# ──────────────────────────────────────────────────────────────────────────────
# Fusuma — Mirror the default branch and the tags to Codeberg
# ──────────────────────────────────────────────────────────────────────────────
# Codeberg is a read-only mirror: the default branch and the tags are pushed there after every push to GitHub (fast-forward only).
# Without CODEBERG_TOKEN (a Codeberg access token with write:repository) it only prints a notice.
#
# Usage: CODEBERG_TOKEN=... BRANCH=main GITHUB_REPOSITORY=owner/repo nu scripts/ci/mirror_codeberg.nu
# ──────────────────────────────────────────────────────────────────────────────

# The Basic authorization header value for `user` and `token`.
export def basic [user: string, token: string]: nothing -> string {
    $"($user):($token)" | encode base64
}

def main [] {
    let token = ($env.CODEBERG_TOKEN? | default "")
    if ($token | is-empty) {
        print "::notice::CODEBERG_TOKEN is not set: nothing mirrored"
        return
    }
    let branch = $env.BRANCH
    let auth = (basic ($env.CODEBERG_USER? | default "sorinirimies") $token)
    print $"::add-mask::($auth)"
    $env.GIT_LFS_SKIP_PUSH = "1"
    let url = $"https://codeberg.org/($env.GITHUB_REPOSITORY).git"
    let hdr = $"http.extraheader=Authorization: Basic ($auth)"
    # The branch: fast-forward only. A failure here is a real problem.
    git -c $hdr push $url $"refs/remotes/origin/($branch):refs/heads/($branch)"
    # Tags one by one, only the ones Codeberg lacks. A tag that exists there (or was moved on GitHub)
    # is reported, never an error: a mirror must not fail a release on a tag.
    let remote = (git -c $hdr ls-remote --tags $url | lines | each {|l| $l | split row "\t" | get 1 } | where {|r| not ($r | str ends-with "^{}") })
    for t in (git tag --list | lines) {
        if $"refs/tags/($t)" in $remote { continue }
        let r = (do { git -c $hdr push $url $"refs/tags/($t):refs/tags/($t)" } | complete)
        if $r.exit_code != 0 { print $"::warning::tag ($t) not mirrored: ($r.stderr | str trim)" }
    }
}
