#!/usr/bin/env nu
# Reproduce the committed Inter runtime instances offline, without modifying them.
# Input: an independently obtained cosmic-text-0.15.0.crate. See fusuma-fonts/README.md.

const ROOT = path self ..
const ARCHIVE_SHA = '173852283a9a57a3cbe365d86e74dc428a09c50421477d5ad6fe9d9509e37737'
const MASTER_SHA = '4989b125924991b90d05b2d16e0e388c48f7d5bb8b30539bbf9c755278d0ccaf'
const LICENCE_SHA = '3c8d13d97ea5eb62868833a377034c6be6a9833e768d32abec2a767a8101e4bc'
const COVERAGE = 'U+0020-007E,U+00A0-017F,U+0218-021B,U+2013-2014,U+2018-201E,U+2022,U+2026,U+20AC,U+2190-2193,U+2212'
const VERSION = 'hb-subset (HarfBuzz) 15.0.0'
const FACES = [
    { name: medium, weight: 500, sha: '5c15d14818b649df391af8a3462f085c4765c06ac23702559b88d60d3d0db3a6' }
    { name: semibold, weight: 600, sha: '1579fda8585619fa4a7c98c330e8abc6e1b1dbb266c56626551d697a7a0bfb91' }
]

export def check-hash [path: string, expected: string, label: string] {
    let actual = (open --raw $path | hash sha256)
    if $actual != $expected { error make { msg: $"($label): SHA-256 mismatch; expected ($expected), got ($actual)" } }
}

export def check-coverage [coverage: string] {
    let normalized = ($coverage | str replace --all ' ' '')
    if $normalized != $COVERAGE { error make { msg: 'catalog coverage differs from the pinned Inter recipe' } }
}

export def check-version [version: string] {
    if $version != $VERSION { error make { msg: $"hb-subset version mismatch: expected ($VERSION), got ($version)" } }
}

export def subset-args [master: string, output: string, weight: int] {
    if $weight not-in [500 600] { error make { msg: 'Inter weight must be 500 or 600' } }
    [$master $"--unicodes=($COVERAGE)" '--layout-features=*' $"--variations=opsz=14 wght=($weight)" $"--output-file=($output)"]
}

# The shipped notice includes the upstream licence with line endings and trailing
# whitespace normalized. Check the entire notice, not just its OFL title.
def normalize-notice [text: string] {
    $text | str replace --all (char cr) '' | lines | each { |line| $line | str trim --right } | str join "\n" | str trim
}

export def check-notice [shipped: string, upstream: string] {
    let got = (normalize-notice $shipped)
    let required = (normalize-notice $upstream)
    if ($required | is-empty) or not ($got | str contains $required) {
        error make { msg: 'shipped Inter OFL notice does not include the full source licence' }
    }
}

# A new destination outside the source tree only. This tool is a verifier and
# never overwrites the checked-in assets (nor any other existing output).
export def output-path [requested: string, root: string] {
    let parent = ($requested | path dirname | path expand --strict)
    let target = ($parent | path join ($requested | path basename))
    let repo = ($root | path expand --strict)
    if ($target == $repo) or ($target | str starts-with $"($repo)/") {
        error make { msg: 'output must be outside the repository' }
    }
    if ($target | path exists) { error make { msg: 'output path already exists' } }
    $target
}

# Pin the archive itself, source font and licence, tool version, coverage and
# both outputs. The extracted archive is local; this command never downloads.
def main [archive: path, --output: path] {
    let archive = ($archive | path expand --strict)
    let fonts = ($ROOT | path join crates fusuma-fonts fonts)
    let dest = if $output == null { null } else { output-path $output $ROOT }
    check-hash $archive $ARCHIVE_SHA 'cosmic-text archive'
    let c = (open ($fonts | path join catalog.toml))
    check-coverage $c.defaults.coverage
    let version = (do { ^hb-subset --version } | complete)
    if $version.exit_code != 0 { error make { msg: $"hb-subset --version failed: ($version.stderr)" } }
    check-version ($version.stdout | lines | first)
    for face in $FACES {
        check-hash ($fonts | path join inter $"($face.name).ttf") $face.sha $"committed ($face.name)"
    }

    let made_temp = (do { ^mktemp -d } | complete)
    if $made_temp.exit_code != 0 { error make { msg: $"cannot create temporary directory: ($made_temp.stderr)" } }
    let temp = ($made_temp.stdout | str trim)
    if ($temp | is-empty) or not ($temp | path exists) { error make { msg: 'mktemp returned no temporary directory' } }
    try {
        let extracted = (do { ^tar -xzf $archive -C $temp 'cosmic-text-0.15.0/fonts/InterVariable.ttf' 'cosmic-text-0.15.0/fonts/Inter-LICENSE' } | complete)
        if $extracted.exit_code != 0 { error make { msg: $"archive extraction failed: ($extracted.stderr)" } }
        let master = ($temp | path join cosmic-text-0.15.0 fonts InterVariable.ttf)
        let licence = ($temp | path join cosmic-text-0.15.0 fonts Inter-LICENSE)
        check-hash $master $MASTER_SHA 'Inter variable master'
        check-hash $licence $LICENCE_SHA 'Inter source licence'
        check-notice (open --raw ($fonts | path join inter OFL.txt) | decode utf-8) (open --raw $licence | decode utf-8)
        for face in $FACES {
            let target = ($temp | path join $"($face.name).ttf")
            let args = (subset-args $master $target $face.weight)
            let subset = (do { ^hb-subset ...$args } | complete)
            if $subset.exit_code != 0 { error make { msg: $"hb-subset ($face.name) failed: ($subset.stderr)" } }
            check-hash $target $face.sha $"generated ($face.name)"
        }
        if $dest != null {
            # External mkdir without -p fails if a racing process created the path.
            let made = (do { ^mkdir -- $dest } | complete)
            if $made.exit_code != 0 { error make { msg: $"cannot create output directory: ($made.stderr)" } }
            for face in $FACES {
                cp --no-clobber ($temp | path join $"($face.name).ttf") ($dest | path join $"($face.name).ttf")
                check-hash ($dest | path join $"($face.name).ttf") $face.sha $"copied ($face.name)"
            }
            print $"verified copies: ($dest)"
        }
        print 'Inter medium and semibold reproduce the committed bytes; source licence is present.'
    } finally {
        rm -rf $temp
    }
}
