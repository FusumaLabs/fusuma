#!/usr/bin/env nu
# Source-linked capture coverage inventory, not visual or behavioral evidence.
use native_gallery_polish.nu [capture-cases images]
const ROOT = (path self | path dirname | path dirname | path dirname)

# Deliberately reviewed mapping: do not infer a theme or viewport from a filename.
# Expanding capture coverage requires updating this mapping after reviewing producers.
export def expected-captures [] {
    [
        {path: 'fusuma/fusuma-dark-Buttons.png', design: Fusuma, mode: dark, state: post-selection, width: 1024, height: 600, producer: 'tests::every_page_draws_in_the_fusuma_design_in_both_modes'}
        {path: 'fusuma/fusuma-light-Buttons.png', design: Fusuma, mode: light, state: post-selection, width: 1024, height: 600, producer: 'tests::every_page_draws_in_the_fusuma_design_in_both_modes'}
        {path: 'cyberdeck/cyberdeck-dark-Buttons.png', design: Cyberdeck, mode: dark, state: post-selection, width: 1024, height: 600, producer: 'tests::every_page_draws_in_the_cyberdeck_design_in_both_modes'}
        {path: 'cyberdeck/cyberdeck-light-Buttons.png', design: Cyberdeck, mode: light, state: post-selection, width: 1024, height: 600, producer: 'tests::every_page_draws_in_the_cyberdeck_design_in_both_modes'}
        {path: 'responsive/r-small-phone-Buttons.png', design: Fusuma, mode: dark, state: post-selection, width: 360, height: 640, producer: 'tests::the_responsive_pictures_are_written_when_asked'}
    ]
}

# Check source declaration and recipe identity, not test semantics or compiled output.
export def inventory [source: string, captures: list, producers: list] {
    let expected = (expected-captures)
    if (($captures | length) != ($expected | length) or ($captures | sort-by path) != ($expected | sort-by path)) {
        error make {msg: 'capture inventory changed: review source and update the state mapping'}
    }
    let names = ($producers | get test)
    if (($names | length) != ($names | uniq | length) or ($names | sort) != ($expected | get producer | uniq | sort)) {
        error make {msg: 'capture producers are missing, extra or duplicated'}
    }
    for name in $names {
        if not ($name | str starts-with 'tests::') { error make {msg: 'producer must be a gallery test'} }
        let short = ($name | str replace 'tests::' '')
        let declaration = ('    fn ' + $short + '() {')
        let source_lines = ($source | lines)
        let occurrences = ($source_lines | enumerate | where {|line| $line.item == $declaration })
        if (($occurrences | length) != 1) {
            error make {msg: $'missing or duplicated source declaration: ($name)'}
        }
        let index = $occurrences.0.index
        if ($index == 0 or ($source_lines | get ($index - 1)) != '    #[test]') {
            error make {msg: $'producer is not declared as a test: ($name)'}
        }
    }
    mut rows = []
    for design in [Fusuma Cyberdeck] {
        for mode in [light dark] {
            for viewport in [wide narrow] {
                for state in [post-selection hover pressed focus disabled] {
                    let size = if $viewport == 'wide' { [1024 600] } else { [360 640] }
                    let hits = ($captures | where {|c| $c.design == $design and $c.mode == $mode and $c.state == $state and $c.width == $size.0 and $c.height == $size.1 })
                    if ($hits | length) > 1 { error make {msg: 'ambiguous capture cell'} }
                    let image = if ($hits | is-empty) { null } else { $hits.0.path }
                    let producer = if ($hits | is-empty) { null } else { $hits.0.producer }
                    $rows = ($rows | append {design: $design, mode: $mode, viewport: $viewport, width: $size.0, height: $size.1, state: $state, status: (if $image == null { 'open' } else { 'recipe-only' }), image: $image, producer: $producer})
                }
            }
        }
    }
    $rows
}

def main [] {
    let source = (open --raw ($ROOT | path join examples gallery src lib.rs))
    {scope: 'native CPU Buttons; recipe inventory only; no capture or visual review', cells: (inventory $source (images) (capture-cases))} | to json
}
