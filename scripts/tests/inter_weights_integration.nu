#!/usr/bin/env nu
# Integration/negative tests for the pinned real archive; offline and no Cargo.
use std/assert
use ../inter-weights.nu [check-hash]

const ROOT = path self ../..
const RECIPE = path self ../inter-weights.nu
const MEDIUM = '5c15d14818b649df391af8a3462f085c4765c06ac23702559b88d60d3d0db3a6'
const SEMIBOLD = '1579fda8585619fa4a7c98c330e8abc6e1b1dbb266c56626551d697a7a0bfb91'

# An explicit archive argument ensures the real reproduction cannot silently skip.
def main [archive: path] {
    let archive = ($archive | path expand --strict)
    let temp = (^mktemp -d | str trim)
    try {
        let copy = ($temp | path join repo)
        mkdir ($copy | path join scripts) ($copy | path join crates fusuma-fonts fonts inter)
        cp $RECIPE ($copy | path join scripts inter-weights.nu)
        cp ($ROOT | path join crates fusuma-fonts fonts catalog.toml) ($copy | path join crates fusuma-fonts fonts catalog.toml)
        for name in ['medium.ttf' 'semibold.ttf' 'OFL.txt'] {
            cp ($ROOT | path join crates fusuma-fonts fonts inter $name) ($copy | path join crates fusuma-fonts fonts inter $name)
        }
        let recipe = ($copy | path join scripts inter-weights.nu)
        let fonts = ($copy | path join crates fusuma-fonts fonts inter)
        let output = ($temp | path join reproduced)
        let good = (do { ^nu $recipe $archive --output $output } | complete)
        assert equal $good.exit_code 0 $good.stderr
        assert ($good.stdout | str contains 'reproduce the committed bytes')
        check-hash ($output | path join medium.ttf) $MEDIUM 'reproduced medium'
        check-hash ($output | path join semibold.ttf) $SEMIBOLD 'reproduced semibold'
        # Reusing an existing output directory fails and leaves both files intact.
        let existing = (do { ^nu $recipe $archive --output $output } | complete)
        assert ($existing.exit_code != 0)
        assert ($existing.stderr | str contains 'output path already exists')
        check-hash ($output | path join medium.ttf) $MEDIUM 'existing medium'
        check-hash ($output | path join semibold.ttf) $SEMIBOLD 'existing semibold'
        print 'PASS: byte-identical real reproduction and no overwrite'

        let damaged = ($fonts | path join medium.ttf)
        'wrong face' | save -f $damaged
        let forbidden = ($temp | path join damaged-output)
        let bad = (do { ^nu $recipe $archive --output $forbidden } | complete)
        assert ($bad.exit_code != 0)
        assert ($bad.stderr | str contains 'committed medium: SHA-256 mismatch')
        assert (not ($forbidden | path exists))
        cp -f ($ROOT | path join crates fusuma-fonts fonts inter medium.ttf) $damaged
        print 'PASS: altered committed font rejected without output'

        let notice = ($fonts | path join OFL.txt)
        'SIL OPEN FONT LICENSE Version 1.1' | save -f $notice
        let forbidden = ($temp | path join no-licence-output)
        let bad = (do { ^nu $recipe $archive --output $forbidden } | complete)
        assert ($bad.exit_code != 0)
        assert ($bad.stderr | str contains 'does not include the full source licence')
        assert (not ($forbidden | path exists))
        print 'PASS: incomplete shipped licence rejected without output'
        cp -f ($ROOT | path join crates fusuma-fonts fonts inter OFL.txt) $notice

        let bin = ($temp | path join bin)
        mkdir $bin
        let fake = ($bin | path join hb-subset)
        '#!/bin/sh
if [ "$1" = "--version" ]; then echo "hb-subset (HarfBuzz) 15.0.0"; exit 0; fi
for arg in "$@"; do case "$arg" in --output-file=*) printf bad > "${arg#--output-file=}";; esac; done
' | save $fake
        ^chmod +x $fake
        let forbidden = ($temp | path join mismatched-output)
        let bad = (with-env { PATH: ([$bin] | append $env.PATH) } { do { ^nu $recipe $archive --output $forbidden } | complete })
        assert ($bad.exit_code != 0)
        assert ($bad.stderr | str contains 'generated medium: SHA-256 mismatch')
        assert (not ($forbidden | path exists))
        print 'PASS: incorrect generated medium rejected without output'

        # First face is correct, second is wrong: nothing may be published after
        # only a partial reproduction.
        '#!/bin/sh
if [ "$1" = "--version" ]; then echo "hb-subset (HarfBuzz) 15.0.0"; exit 0; fi
for arg in "$@"; do case "$arg" in --output-file=*) out="${arg#--output-file=}";; esac; done
cp "$FUSUMA_TEST_MEDIUM" "$out"
' | save -f $fake
        let forbidden = ($temp | path join second-mismatched-output)
        let bad = (with-env { PATH: ([$bin] | append $env.PATH), FUSUMA_TEST_MEDIUM: $damaged } { do { ^nu $recipe $archive --output $forbidden } | complete })
        assert ($bad.exit_code != 0)
        assert ($bad.stderr | str contains 'generated semibold: SHA-256 mismatch')
        assert (not ($forbidden | path exists))
        print 'PASS: incorrect generated semibold rejected before either copy'

        '#!/bin/sh
echo "hb-subset (HarfBuzz) 16.0.0"
' | save -f $fake
        let forbidden = ($temp | path join version-output)
        let bad = (with-env { PATH: ([$bin] | append $env.PATH) } { do { ^nu $recipe $archive --output $forbidden } | complete })
        assert ($bad.exit_code != 0)
        assert ($bad.stderr | str contains 'hb-subset version mismatch')
        assert (not ($forbidden | path exists))
        print 'PASS: unexpected hb-subset version rejected without output'

        let catalog = ($copy | path join crates fusuma-fonts fonts catalog.toml)
        open --raw $catalog | decode utf-8 | str replace 'U+0020-007E' 'U+0021-007E' | save -f $catalog
        let forbidden = ($temp | path join coverage-output)
        let bad = (do { ^nu $recipe $archive --output $forbidden } | complete)
        assert ($bad.exit_code != 0)
        assert ($bad.stderr | str contains 'catalog coverage differs')
        assert (not ($forbidden | path exists))
        print 'PASS: catalog coverage drift rejected without output'
    } finally { rm -rf $temp }
}
