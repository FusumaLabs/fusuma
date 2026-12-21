#!/usr/bin/env nu
# Offline recipe checks; full reproduction needs a separately obtained pinned archive.
use std/assert
use ../inter-weights.nu [check-hash check-coverage check-version subset-args check-notice output-path]
use runner.nu *

const ROOT = path self ../..
const RECIPE = path self ../inter-weights.nu
const COVERAGE = 'U+0020-007E,U+00A0-017F,U+0218-021B,U+2013-2014,U+2018-201E,U+2022,U+2026,U+20AC,U+2190-2193,U+2212'

def "test inter weights: catalogue coverage is pinned and rejects change" [] {
    let coverage = (open ($ROOT | path join crates fusuma-fonts fonts catalog.toml)).defaults.coverage
    check-coverage $coverage
    check-coverage ($COVERAGE | str replace --all ',' ', ')
    assert error { check-coverage 'U+0020-007E' }
    assert error { check-coverage $"($COVERAGE),U+2213" }
}

def "test inter weights: tool version and every axis and subsetting argument are pinned" [] {
    check-version 'hb-subset (HarfBuzz) 15.0.0'
    assert error { check-version 'hb-subset (HarfBuzz) 15.1.0' }
    assert error { check-version 'not hb-subset (HarfBuzz) 15.0.0' }
    assert equal (subset-args 'master.ttf' 'medium.ttf' 500) [
        'master.ttf' $"--unicodes=($COVERAGE)" '--layout-features=*' '--variations=opsz=14 wght=500' '--output-file=medium.ttf'
    ]
    assert equal ((subset-args 'master.ttf' 'semibold.ttf' 600) | get 3) '--variations=opsz=14 wght=600'
    assert error { subset-args 'master.ttf' 'bad.ttf' 700 }
}

def "test inter weights: shipped licence must contain all source licence text" [] {
    check-notice "prefix\nline one  \r\nline two\nend" "line one\nline two\n"
    assert error { check-notice 'SIL OPEN FONT LICENSE Version 1.1' 'SIL OPEN FONT LICENSE Version 1.1\nfull required terms' }
    assert error { check-notice 'anything' '' }
}

def "test inter weights: committed outputs match the pinned byte hashes" [] {
    let fonts = ($ROOT | path join crates fusuma-fonts fonts inter)
    check-hash ($fonts | path join medium.ttf) '5c15d14818b649df391af8a3462f085c4765c06ac23702559b88d60d3d0db3a6' 'medium'
    check-hash ($fonts | path join semibold.ttf) '1579fda8585619fa4a7c98c330e8abc6e1b1dbb266c56626551d697a7a0bfb91' 'semibold'
    assert error { check-hash ($fonts | path join medium.ttf) '1579fda8585619fa4a7c98c330e8abc6e1b1dbb266c56626551d697a7a0bfb91' 'medium' }
}

def "test inter weights: output cannot overwrite an existing path or live in repo via symlink" [] {
    let temp = (^mktemp -d | str trim)
    try {
        assert equal (output-path ($temp | path join new) $ROOT) ($temp | path expand --strict | path join new)
        assert error { output-path $temp $ROOT }
        assert error { output-path ($ROOT | path join not-created) $ROOT }
        ^ln -s $ROOT ($temp | path join alias)
        assert error { output-path ($temp | path join alias not-created) $ROOT }
    } finally { rm -rf $temp }
}

def "test inter weights: wrong archive fails before making an output directory" [] {
    let temp = (^mktemp -d | str trim)
    try {
        let archive = ($temp | path join fake.crate)
        'not a crate' | save $archive
        let dest = ($temp | path join output)
        let result = (do { ^nu $RECIPE $archive --output $dest } | complete)
        assert ($result.exit_code != 0)
        assert ($result.stderr | str contains 'cosmic-text archive: SHA-256 mismatch')
        assert (not ($dest | path exists))
    } finally { rm -rf $temp }
}

def main [] { run-tests }
