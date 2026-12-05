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
    git -c $"http.extraheader=Authorization: Basic ($auth)" push $"https://codeberg.org/($env.GITHUB_REPOSITORY).git" $"refs/remotes/origin/($branch):refs/heads/($branch)" --tags
}
