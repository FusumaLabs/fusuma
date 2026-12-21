#!/usr/bin/env nu
use std/assert
use ../atlas_cost.nu [glyphs pairs parse-atlas selection coverage-file]

def rejects [f: closure] {
    let rejected = (try { do $f; false } catch { true })
    assert $rejected
}

def fixture [] {
    let g = 'AtlasGlyph { ch: 32, advance: 20, left: 0, top: 0, width: 0, height: 0, at: 0 }, AtlasGlyph { ch: 65, advance: 40, left: -1, top: 2, width: 3, height: 2, at: 0 }, '
    let k = 'pub const KERN_TEST_REGULAR: Kerning = Kerning { upm: 1000, pairs: &[(1, -3), (2, 4), ] };'
    let a = $"pub const TEST_REGULAR_10: Atlas = Atlas { family: \"test\", bold: false, line: 10, baseline: 8, em64: 529, kern: &KERN_TEST_REGULAR, glyphs: &[($g)], coverage: include_bytes!\(concat!\(env!\(\"OUT_DIR\"\), \"/TEST_REGULAR_10.bin\"\)\) };"
    let b = $"pub const TEST_REGULAR_15: Atlas = Atlas { family: \"test\", bold: false, line: 15, baseline: 12, em64: 793, kern: &KERN_TEST_REGULAR, glyphs: &[($g)], coverage: include_bytes!\(concat!\(env!\(\"OUT_DIR\"\), \"/TEST_REGULAR_15.bin\"\)\) };"
    let all = 'pub const ATLASES: &[Atlas] = &[TEST_REGULAR_10, TEST_REGULAR_15];'
    [$k $a $b $all] | str join "\n"
}

def main [] {
    # Tiny synthetic records test arithmetic and rejection paths, not target flash or device measurements.
    let g = 'AtlasGlyph { ch: 32, advance: 20, left: 0, top: 0, width: 0, height: 0, at: 0 }, AtlasGlyph { ch: 65, advance: 40, left: -1, top: 2, width: 3, height: 2, at: 0 }, '
    let gm = (glyphs $g)
    assert equal [$gm.glyph_count $gm.coverage_bytes] [2 4]
    rejects { glyphs ($g | str replace 'at: 0 }, ' 'at: 1 }, ') | ignore }
    rejects { glyphs ($g | str replace 'ch: 65' 'ch: 32') | ignore }
    rejects { glyphs ($g | str replace 'width: 3' 'width: 256') | ignore }
    rejects { glyphs ($g + 'junk') | ignore }
    assert equal (pairs '(1, -3), (2, 4), ') 2
    assert equal (pairs '') 0
    rejects { pairs '(1, 0), ' | ignore }
    rejects { pairs '(2, -3), (1, 4), ' | ignore }
    rejects { pairs '(1, 2), junk' | ignore }
    let data = (parse-atlas (fixture))
    assert equal ($data.atlases | length) 2
    assert equal ($data.kerning.0.pair_count) 2
    let a = (selection 'A' [10] $data)
    let b = (selection 'B' [10 15] $data)
    assert equal [$a.coverage_bytes $b.coverage_bytes $a.glyph_entries $b.glyph_entries $a.kerning_entries_shared_once $b.kerning_entries_shared_once] [4 8 2 4 2 2]
    assert equal [$a.glyph_field_width_sum_bytes $b.glyph_field_width_sum_bytes $data.kerning.0.pair_field_width_sum_bytes] [28 56 12]
    rejects { selection 'A' [10 10] $data | ignore }
    rejects { selection 'A' [20] $data | ignore }
    rejects { parse-atlas ((fixture) | str replace 'KERN_TEST_REGULAR, glyphs' 'KERN_OTHER, glyphs') | ignore }
    rejects { parse-atlas ((fixture) | str replace 'ch: 65' 'ch: 66') | ignore }
    rejects { parse-atlas ((fixture) | str replace 'TEST_REGULAR_10, TEST_REGULAR_15];' 'TEST_REGULAR_10, TEST_REGULAR_10];') | ignore }
    rejects { parse-atlas $"((fixture))\npub const EXTRA: usize = 1;" | ignore }
    assert equal ((coverage-file {bin: 'x.bin', coverage_bytes: 4} 0x[01020304]).bytes) 4
    rejects { coverage-file {bin: 'x.bin', coverage_bytes: 4} 0x[010203] | ignore }
    print 'Atlas comparator synthetic validation tests: pass'
}
