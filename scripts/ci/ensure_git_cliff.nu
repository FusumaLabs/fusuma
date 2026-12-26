#!/usr/bin/env nu
# CI prerequisite for the mandatory release changelog preview regression.
# Install only on disposable CI runners; local developers can install the same
# pinned version independently. A failed install or wrong executable fails CI.
export const REQUIRED = 'git-cliff 2.14.2'

export def matches [version: string] { ($version | str trim) == $REQUIRED }

def version [] {
    if (which git-cliff | is-empty) { return '' }
    let r = (do { ^git-cliff --version } | complete)
    if $r.exit_code != 0 { return '' }
    $r.stdout
}

def main [] {
    if not (matches (version)) {
        let install = (do { ^cargo install git-cliff --version '=2.14.2' --locked --force } | complete)
        if $install.exit_code != 0 { error make {msg: $'git-cliff install failed: ($install.stderr)'} }
    }
    if not (matches (version)) { error make {msg: $'required ($REQUIRED) is not on PATH'} }
    print $REQUIRED
}
