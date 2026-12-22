#!/usr/bin/env nu
# ── Fusuma · test_design.nu ───────────────────────────────────────
# The design-file helpers: counting token leaves and picking a system's default-mode file first.

use std/assert
use runner.nu *
use ../design.nu [leaves system_files flat compact-checked flat-cards glass-decor m3-checked m3-pair-checked font-name role-metrics-checked themes_rs]

def "test design: a token leaf is a node with a value, groups are counted through" [] {
    assert equal (leaves { color: { a: { "$type": "color", "$value": "#000000" }, b: { "$type": "color", "$value": "#ffffff" } }, size: { x: { "$type": "number", "$value": 1 } } }) 3
    assert equal (leaves { "$type": "number", "$value": 4 }) 1
    assert equal (leaves {}) 0
}

def "test design: a system own file comes first and is the default mode" [] {
    let got = (system_files "cyberdeck" ["/d/cyberdeck-light.tokens.json" "/d/cyberdeck.tokens.json" "/d/a.tokens.json"])
    assert equal ($got | first) "/d/cyberdeck.tokens.json"
    assert equal ($got | length) 3
}

def "test design: the checked-in tokens carry the same number of leaves in every mode of a system" [] {
    for d in (ls design/tokens | where type == dir) {
        let counts = (glob $"($d.name | path expand)/*.tokens.json" | each { |f| leaves (open $f) } | uniq)
        assert equal ($counts | length) 1
    }
}

def "test design: flat names a token group/name with its value" [] {
    let got = (flat { color: { a: { "$type": "color", "$value": "#000000" } }, size: { x: { "$type": "number", "$value": 1 } } })
    assert equal $got [{ name: "color/a", value: "#000000" } { name: "size/x", value: 1 }]
}

def "test design: compact density rejects a typo and an unsupported padding step" [] {
    let good = {control_height: 32, row_height: 36, min_target: 24, padding_step: 1}
    assert equal (compact-checked $good "test") $good
    let typo = ($good | reject row_height | insert row_heigth 36)
    let err = (try { compact-checked $typo "test"; "" } catch { |e| $e.msg })
    assert ($err | str contains "density.compact requires exactly control_height, min_target, padding_step, row_height")
    let err = (try { compact-checked ($good | upsert padding_step 2) "test"; "" } catch { |e| $e.msg })
    assert ($err | str contains "density.compact.padding_step must be 1")
}

def "test design: generated typography uses explicit font weights" [] {
    for case in [[name variant]; [sans Sans] [sans-medium SansMedium] [sans-semibold SansSemibold] [sans-bold SansBold] [mono Mono] [bitmap Bitmap] [icons Icons]] {
        assert equal (font-name $case.name) $case.variant
    }
    let bad = (try { font-name sans-semi; false } catch { true })
    assert $bad
    let source = (open design/systems/fusuma.toml)
    let generated = (themes_rs design/systems)
    assert equal $source.text.caption {font_size: 10, line_height: 12, tracking_64: 0}
    assert equal $source.font.title sans-bold
    assert ($generated | str contains 'text: TextSizes { caption: RoleMetrics::new(10, 12, 0), body: RoleMetrics::new(12, 15, 0), title: RoleMetrics::new(17, 20, 0), icon: 20 }')
    assert ($generated | str contains 'fonts: Fonts { body: Font::Sans, title: Font::SansBold, mono: Font::Mono, icons: Font::Icons }')
}

def "test design: text roles reject missing, extra, zero and overflowing values" [] {
    let good = {font_size: 10, line_height: 12, tracking_64: 0}
    assert equal (role-metrics-checked $good 'test') $good
    for bad in [($good | reject font_size) ($good | upsert typo 1) ($good | upsert font_size 0) ($good | upsert line_height 0) ($good | upsert tracking_64 (-1)) ($good | upsert tracking_64 65536) ($good | upsert font_size '10')] {
        let rejected = (try { role-metrics-checked $bad 'test'; false } catch { true })
        assert $rejected
    }
}

def "test design: flat cards requires a boolean" [] {
    assert equal (flat-cards {} "test") false
    assert equal (flat-cards {flat_cards: true} "test") true
    assert equal (flat-cards {flat_cards: false} "test") false
    let err = (try { flat-cards {flat_cards: "true"} "test"; "" } catch { |e| $e.msg })
    assert ($err | str contains "decor.flat_cards must be a boolean")
}

def "test design: glass decor is typed and bounded" [] {
    let defaults = (glass-decor {} 'test')
    assert equal $defaults {backdrop: 'None', panels: false, frost_floor: 0, frost_saturation: 1000, edge_light: 0, frost_blur: 6, frost_tint: 140}
    let good = (glass-decor {backdrop: 'blobs', frost_panels: true, frost_floor: 208, frost_saturation: 1400, edge_light: 90} 'test')
    assert equal $good {backdrop: 'Blobs', panels: true, frost_floor: 208, frost_saturation: 1400, edge_light: 90, frost_blur: 6, frost_tint: 140}
    for bad in [{backdrop: 'blob'} {frost_panels: 'yes'} {frost_floor: -1} {frost_floor: 256} {frost_saturation: 65536} {edge_light: 256} {edge_light: '90'} {frost_saturaton: 1400} {frost_blur: 256}] {
        let err = (try { glass-decor $bad 'test'; '' } catch { |e| $e.msg })
        assert (($err | str contains 'decor.') or ($err | str contains 'unknown decor keys'))
    }
}

def "test design: material roles reject misspellings and invalid values" [] {
    let good = (open design/palettes/material3/material3.tokens.json | get m3)
    assert equal (m3-checked $good 'test') $good
    m3-pair-checked null null 'test'
    m3-pair-checked $good $good 'test'
    let missing = (try { m3-pair-checked $good null 'test'; '' } catch { |e| $e.msg })
    assert equal $missing 'test: m3 must be present in both dark and light modes'
    let typo = ($good | reject secondary | insert secodnary ($good | get secondary))
    let err = (try { m3-checked $typo 'test'; '' } catch { |e| $e.msg })
    assert equal $err 'test: m3 requires exactly the 23 Material role names; check for missing or unknown keys'
    let bad = ($good | update secondary.'$value' '#xyzxyz')
    let err = (try { m3-checked $bad 'test'; '' } catch { |e| $e.msg })
    assert equal $err 'test: m3.secondary must be a color token with a #rrggbb value'
}

def main [] { run-tests }
