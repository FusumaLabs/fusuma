#!/usr/bin/env nu
# Inspect the generator's existing OUT_DIR; never invokes Cargo or modifies it.

const SCRIPT = (path self)
# This parser and the unpadded scalar-field arithmetic are pinned to 7af7fbf's generator and types.
const GENERATOR_SHA256 = 'db7c2e8005ab442946c79f8858b597423923387b49df23e85cf59f003eb5f09f'
const ATLAS_TYPES_SHA256 = '445e1a6ab2e71ad2d4471258f76b5d561d5515414a0529e8967411b1f888c0b2'

def fail [s: string] { error make {msg: $"atlas-cost: ($s)"} }

def number [s: string, lo: int, hi: int, label: string] {
    if $s !~ '^-?\d+$' { fail $"($label): malformed integer" }
    let n = (try { $s | into int } catch { fail $"($label): integer overflow" })
    if $n < $lo or $n > $hi { fail $"($label): out of range" }
    $n
}

# Parse the exact emitted glyph-list grammar and verify that the binary's rows
# occupy a contiguous stream: ceil(width/2) bytes per row, including empty glyphs.
export def glyphs [text: string] {
    let pattern = 'AtlasGlyph \{ ch: (?<ch>\d+), advance: (?<advance>\d+), left: (?<left>-?\d+), top: (?<top>-?\d+), width: (?<width>\d+), height: (?<height>\d+), at: (?<at>\d+) \}, '
    let rows = ($text | parse --regex $pattern)
    let restored = ($rows | each {|g| $"AtlasGlyph { ch: ($g.ch), advance: ($g.advance), left: ($g.left), top: ($g.top), width: ($g.width), height: ($g.height), at: ($g.at) }, " } | str join '')
    if $restored != $text or ($rows | is-empty) { fail 'malformed or empty glyph list' }
    mut offset = 0
    mut last = -1
    for g in $rows {
        let ch = (number $g.ch 0 1114111 'codepoint')
        if $ch <= $last or ($ch >= 55296 and $ch <= 57343) { fail 'unsorted, repeated, or invalid codepoint' }
        number $g.advance 0 65535 'advance' | ignore
        number $g.left -128 127 'left' | ignore
        number $g.top -128 127 'top' | ignore
        let w = (number $g.width 0 255 'width')
        let h = (number $g.height 0 255 'height')
        if (number $g.at 0 4294967295 'offset') != $offset { fail 'noncontiguous coverage offsets' }
        $offset = $offset + ((($w + 1) // 2) * $h)
        $last = $ch
    }
    {glyph_count: ($rows | length), coverage_bytes: $offset, codepoints_sha256: ($rows | get ch | str join ',' | hash sha256)}
}

# Kerning arrays are generated once per face, not once per strike.
export def pairs [text: string] {
    if ($text | is-empty) { return 0 }
    let rows = ($text | parse --regex '\((?<key>\d+), (?<value>-?\d+)\), ')
    let restored = ($rows | each {|r| $"\(($r.key), ($r.value)\), " } | str join '')
    if $restored != $text { fail 'malformed kerning list' }
    mut previous = -1
    for r in $rows {
        let key = (number $r.key 0 4294967295 'kerning key')
        let value = (number $r.value -32768 32767 'kerning value')
        if $key <= $previous or $value == 0 { fail 'unsorted, duplicate, or zero kerning pair' }
        $previous = $key
    }
    $rows | length
}

export def parse-atlas [source: string] {
    let lines = ($source | lines)
    let entries = ($lines | where {|x| $x | str starts-with 'pub const ' })
    let kern_lines = ($entries | where {|x| $x | str contains ': Kerning = Kerning {' })
    let atlas_lines = ($entries | where {|x| $x | str contains ': Atlas = Atlas {' })
    let list_lines = ($entries | where {|x| $x | str starts-with 'pub const ATLASES:' })
    if (($entries | length) != (($kern_lines | length) + ($atlas_lines | length) + ($list_lines | length))) or (($list_lines | length) != 1) or ($atlas_lines | is-empty) { fail 'missing or unknown generated declarations' }
    mut kerns = []
    for line in $kern_lines {
        let parsed = ($line | parse --regex '^pub const (?<name>KERN_[A-Z0-9_]+): Kerning = Kerning \{ upm: (?<upm>\d+), pairs: &\[(?<pairs>.*)\] \};$')
        if ($parsed | length) != 1 { fail 'malformed kerning declaration' }
        let k = $parsed.0
        number $k.upm 1 65535 'units per em' | ignore
        if $k.name in ($kerns | get -o name | default []) { fail 'duplicate kerning declaration' }
        let count = (pairs $k.pairs)
        $kerns = ($kerns | append {name: $k.name, upm: ($k.upm | into int), pair_count: $count, pair_field_width_sum_bytes: ($count * 6), declaration_sha256: ($line | hash sha256)})
    }
    mut atlases = []
    let pattern = '^pub const (?<name>[A-Z0-9_]+): Atlas = Atlas \{ family: "(?<family>[a-z0-9-]+)", bold: (?<bold>true|false), line: (?<line>\d+), baseline: (?<baseline>\d+), em64: (?<em64>\d+), kern: &(?<kern>KERN_[A-Z0-9_]+), glyphs: &\[(?<glyphs>.*)\], coverage: include_bytes!\(concat!\(env!\("OUT_DIR"\), "/(?<bin>[A-Z0-9_]+\.bin)"\)\) \};$'
    for line in $atlas_lines {
        let parsed = ($line | parse --regex $pattern)
        if ($parsed | length) != 1 { fail 'malformed atlas declaration' }
        let a = $parsed.0
        let size = (number $a.line 6 96 'line height')
        number $a.baseline 0 65535 'baseline' | ignore
        number $a.em64 0 65535 'em64' | ignore
        let face = ($a.family | str uppercase | str replace --all '-' '_')
        let weight = (if $a.bold == 'true' { 'BOLD' } else { 'REGULAR' })
        let expected = $"($face)_($weight)_($size)"
        if $a.name != $expected or $a.kern != $"KERN_($face)_($weight)" or $a.bin != $"($expected).bin" { fail 'inconsistent atlas identifiers' }
        if ($a.name in ($atlases | get -o name | default [])) or ($a.kern not-in ($kerns | get name)) { fail 'duplicate atlas or missing kerning' }
        let g = (glyphs $a.glyphs)
        $atlases = ($atlases | append {name: $a.name, family: $a.family, weight: ($weight | str lowercase), size: $size, bin: $a.bin, kern: $a.kern, glyph_count: $g.glyph_count, codepoints_sha256: $g.codepoints_sha256, glyph_field_width_sum_bytes: ($g.glyph_count * 14), coverage_bytes: $g.coverage_bytes, declaration_sha256: ($line | hash sha256)})
    }
    let list = ($list_lines.0 | parse --regex '^pub const ATLASES: &\[Atlas\] = &\[(?<names>.*)\];$')
    if ($list | length) != 1 { fail 'malformed ATLASES declaration' }
    let names = ($list.0.names | split row ', ')
    if (($names | sort) != ($atlases | get name | sort)) { fail 'ATLASES does not match declarations' }
    if (($kerns | get name | sort) != ($atlases | get kern | uniq | sort)) { fail 'unreferenced kerning' }
    let faces = ($atlases | select family weight | uniq)
    let first = $faces.0
    let all_sizes = ($atlases | where family == $first.family | where weight == $first.weight | get size | sort)
    for face in $faces {
        let strikes = ($atlases | where family == $face.family | where weight == $face.weight)
        if (($strikes | get size | sort) != $all_sizes) or (($strikes | get codepoints_sha256 | uniq | length) != 1) { fail 'inconsistent size matrix or face coverage' }
    }
    {atlases: $atlases, kerning: $kerns}
}

export def selection [label: string, sizes: list<int>, data: record] {
    if ($sizes | is-empty) or (($sizes | uniq | length) != ($sizes | length)) { fail $"($label): missing or duplicated sizes" }
    let faces = ($data.atlases | select family weight | uniq)
    mut totals = []
    for face in $faces {
        let candidates = ($data.atlases | where family == $face.family | where weight == $face.weight)
        let selected = ($candidates | where {|a| $a.size in $sizes })
        if (($selected | get size | sort) != ($sizes | sort)) { fail $"($label): some sizes not generated for ($face.family) ($face.weight)" }
        $totals = ($totals | append {family: $face.family, weight: $face.weight, coverage_bytes: ($selected | get coverage_bytes | math sum), glyph_entries: ($selected | get glyph_count | math sum), glyph_field_width_sum_bytes: ($selected | get glyph_field_width_sum_bytes | math sum), kerning_entries_shared_once: (($data.kerning | where name == $selected.0.kern | get 0.pair_count))})
    }
    {sizes: ($sizes | sort), faces: $totals, coverage_bytes: ($totals | get coverage_bytes | math sum), glyph_entries: ($totals | get glyph_entries | math sum), glyph_field_width_sum_bytes: ($totals | get glyph_field_width_sum_bytes | math sum), kerning_entries_shared_once: ($totals | get kerning_entries_shared_once | math sum)}
}

def sizes [s: string] {
    if ($s | is-empty) { fail 'specify both --a and --b sizes, comma-separated' }
    $s | split row ',' | each {|v| number ($v | str trim) 6 96 'size' }
}

def file-hash [p: string] { open --raw $p | hash sha256 }

export def coverage-file [atlas: record, bytes: binary] {
    let actual = ($bytes | bytes length)
    if $actual != $atlas.coverage_bytes { fail $"coverage length mismatch: ($atlas.bin)" }
    {name: $atlas.bin, bytes: $actual, sha256: ($bytes | hash sha256)}
}

# No output file is created; redirect stdout deliberately if a record is needed.
def main [out_dir: path, source_root: path, --a: string = '', --b: string = ''] {
    let root = ($source_root | path expand)
    let out = ($out_dir | path expand)
    let generated = ($out | path join 'atlas.rs')
    let generator_hash = (file-hash ($root | path join 'crates/fusuma-fonts/build.rs'))
    let types_hash = (file-hash ($root | path join 'crates/fusuma-atlas/src/lib.rs'))
    let catalog_hash = (file-hash ($root | path join 'crates/fusuma-fonts/fonts/catalog.toml'))
    let lock_hash = (file-hash ($root | path join 'Cargo.lock'))
    let comparator_hash = (file-hash $SCRIPT)
    if $generator_hash != $GENERATOR_SHA256 or $types_hash != $ATLAS_TYPES_SHA256 { fail 'unsupported generator or atlas type definitions; review the parser and field-width arithmetic' }
    let content = (open --raw $generated)
    let data = (parse-atlas $content)
    let aa = (selection 'A' (sizes $a) $data)
    let bb = (selection 'B' (sizes $b) $data)
    mut bins = []
    for atlas in $data.atlases {
        let path = ($out | path join $atlas.bin)
        let bytes = (open --raw $path | into binary)
        $bins = ($bins | append (coverage-file $atlas $bytes))
    }
    let faces = ($data.atlases | select family weight | uniq)
    let fonts = ($faces | each {|f|
        let file = $"crates/fusuma-fonts/fonts/($f.family)/($f.weight).ttf"
        {file: $file, sha256: (file-hash ($root | path join $file))}
    })
    if (file-hash $generated) != ($content | hash sha256) { fail 'atlas.rs changed while inspecting' }
    if (file-hash ($root | path join 'crates/fusuma-fonts/build.rs')) != $generator_hash or (file-hash ($root | path join 'crates/fusuma-atlas/src/lib.rs')) != $types_hash or (file-hash ($root | path join 'crates/fusuma-fonts/fonts/catalog.toml')) != $catalog_hash or (file-hash ($root | path join 'Cargo.lock')) != $lock_hash or (file-hash $SCRIPT) != $comparator_hash { fail 'source or comparator changed while inspecting' }
    for font in $fonts {
        if (file-hash ($root | path join $font.file)) != $font.sha256 { fail $"font file changed while inspecting: ($font.file)" }
    }
    for bin in $bins {
        if (file-hash ($out | path join $bin.name)) != $bin.sha256 { fail $"coverage file changed while inspecting: ($bin.name)" }
    }
    {schema: 1, method: 'generated_atlas_coverage_not_linked_flash', output_dir: $out, source_root: $root, provenance: {comparator_sha256: $comparator_hash, generator_sha256: $generator_hash, atlas_types_sha256: $types_hash, catalog_sha256: $catalog_hash, lock_sha256: $lock_hash, generated_atlas_sha256: ($content | hash sha256), font_files: $fonts, generation_link: 'unverified'}, atlases: $data.atlases, kerning: $data.kerning, coverage_files: $bins, a: $aa, b: $bb, b_minus_a_coverage_bytes: ($bb.coverage_bytes - $aa.coverage_bytes), b_minus_a_glyph_entries: ($bb.glyph_entries - $aa.glyph_entries), b_minus_a_glyph_field_width_sum_bytes: ($bb.glyph_field_width_sum_bytes - $aa.glyph_field_width_sum_bytes)} | to json --indent 2
}
