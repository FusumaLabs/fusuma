#!/usr/bin/env nu
# Tells the fusuma-website repository that this one changed (event `fusuma-updated`), so it syncs the pictures, specs,
# tokens and guides from this commit. Without the token it only prints a notice.
#
# Usage: TOKEN=... SHA=... nu scripts/ci/website_dispatch.nu

def main [] {
    let token = $env.TOKEN? | default ""
    if ($token | is-empty) {
        print "::notice::FUSUMA_WEBSITE_DISPATCH_TOKEN is not set: the website was not told"
        return
    }
    let sha = $env.SHA? | default ""
    # In parentheses: a Nushell command ends at the end of its line otherwise.
    (http post --content-type application/json
        --headers [Authorization $"Bearer ($token)" Accept "application/vnd.github+json"]
        https://api.github.com/repos/FusumaLabs/fusuma-website/dispatches
        { event_type: "fusuma-updated", client_payload: { sha: $sha } }) | ignore
}
