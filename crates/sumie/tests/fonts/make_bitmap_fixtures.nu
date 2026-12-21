#!/usr/bin/env nu
# Rebuild the CBDT/sbix test fonts from Apache-2.0 colr_1.ttf with Nushell only.
# The embedded 2x2 PNG is byte-for-byte identical to the former zlib output:
# opaque red, half-alpha green, transparent blue, opaque blue (row-major).
# Pinning its bytes avoids relying on external compression tools or versions.

const SOURCE_SHA256 = '0441303144c314d46ee12cf9742f1dd3fcbcb42700e7c51dba7b1b689c1dd1d7'
# An 8x8 PNG with 4x4 blocks of the same four texels; integration tests need opaque interiors.
const BLOCK_IMAGE_HEX = '89504E470D0A1A0A0000000D4948445200000008000000080806000000C40FBE8B00000113494441547801010801F7FE00FF0000FFFF0000FFFF0000FFFF0000FF00FF008000FF008000FF008000FF008000FF0000FFFF0000FFFF0000FFFF0000FF00FF008000FF008000FF008000FF008000FF0000FFFF0000FFFF0000FFFF0000FF00FF008000FF008000FF008000FF008000FF0000FFFF0000FFFF0000FFFF0000FF00FF008000FF008000FF008000FF0080000000FF000000FF000000FF000000FF000000FFFF0000FFFF0000FFFF0000FFFF000000FF000000FF000000FF000000FF000000FFFF0000FFFF0000FFFF0000FFFF000000FF000000FF000000FF000000FF000000FFFF0000FFFF0000FFFF0000FFFF000000FF000000FF000000FF000000FF000000FFFF0000FFFF0000FFFF0000FFFF16E167A1DB30BB470000000049454E44AE426082'

const IMAGE_HEX = '89504E470D0A1A0A0000000D494844520000000200000002080600000072B60D24000000154944415478DA63F8CFC0F01F081B18403410FF070038DE067B4C1422450000000049454E44AE426082'

def u16 [n: int]: nothing -> binary { $n | into binary -e big | bytes at 6..7 }
def u32 [n: int]: nothing -> binary { $n | into binary -e big | bytes at 4..7 }
def read16 [data: binary, at: int]: nothing -> int { $data | bytes at $at..($at + 1) | into int -e big }
def read32 [data: binary, at: int]: nothing -> int { $data | bytes at $at..($at + 3) | into int -e big }
def pad [data: binary]: nothing -> binary {
    let n = (($data | bytes length) mod 4)
    if $n == 0 { $data } else { bytes build $data (0x[000000] | bytes at 0..(3 - $n)) }
}
def checksum [data: binary]: nothing -> int {
    let bytes = (pad $data)
    let count = (($bytes | bytes length) // 4)
    if $count == 0 { return 0 }
    let sum = (0..($count - 1) | each {|i| read32 $bytes ($i * 4) } | math sum)
    $sum mod 0x100000000
}
def strike [ppem: int, n: int, payload: binary]: nothing -> binary {
    let start = 4 + 4 * ($n + 1)
    let end = $start + ($payload | bytes length)
    let offsets = (0..$n | each {|i| u32 (if $i <= 8 { $start } else { $end }) } | bytes collect)
    bytes build (u16 $ppem) (u16 72) $offsets $payload
}
def ttf-table [tag: string, data: binary]: nothing -> record {
    {tag: $tag, data: $data, checksum: (checksum $data)}
}
def make-font [tables: list<record>]: nothing -> binary {
    let all = ($tables | sort-by tag)
    let count = ($all | length)
    mut power = 1
    mut selector = 0
    while ($power * 2) <= $count { $power = $power * 2; $selector = $selector + 1 }
    let header = (bytes build (u32 0x00010000) (u16 $count) (u16 ($power * 16)) (u16 $selector) (u16 ($count * 16 - $power * 16)))
    mut offset = 12 + 16 * $count
    mut records = []
    mut bodies = []
    mut head_offset = 0
    for t in $all {
        if $t.tag == 'head' { $head_offset = $offset }
        $records = ($records | append (bytes build ($t.tag | into binary) (u32 $t.checksum) (u32 $offset) (u32 ($t.data | bytes length))))
        let body = (pad $t.data)
        $bodies = ($bodies | append $body)
        $offset = $offset + ($body | bytes length)
    }
    let directory = (bytes build $header ($records | bytes collect))
    let sum = ((checksum $directory) + ($all | get checksum | math sum)) mod 0x100000000
    let adjustment = (0xB1B0AFBA - $sum) mod 0x100000000
    let result = (bytes build $directory ($bodies | bytes collect))
    bytes build ($result | bytes at 0..($head_offset + 7)) (u32 $adjustment) ($result | bytes at ($head_offset + 12)..)
}

def main [--source: path, --output: path] {
    let source = ($source | default ($env.FILE_PWD | path join 'colr_1.ttf'))
    let output = ($output | default $env.FILE_PWD)
    let original = (open --raw $source)
    if ($original | hash sha256) != $SOURCE_SHA256 { error make {msg: 'unexpected colr_1.ttf checksum'} }
    let n = (read16 $original 4)
    let tables = (0..($n - 1) | each {|i|
        let at = 12 + 16 * $i
        let tag = ($original | bytes at $at..($at + 3) | decode utf-8)
        let start = (read32 $original ($at + 8))
        let len = (read32 $original ($at + 12))
        let raw = ($original | bytes at $start..($start + $len - 1))
        let data = if $tag == 'head' { bytes build ($raw | bytes at 0..7) 0x[00000000] ($raw | bytes at 12..) } else { $raw }
        let expected = (read32 $original ($at + 4))
        if (checksum $data) != $expected { error make {msg: $'bad checksum for ($tag)'} }
        {tag: $tag, data: $data, checksum: $expected}
    })
    let core = ($tables | where tag not-in [COLR CPAL])
    let color = ($tables | where tag in [COLR CPAL])
    let maxp = ($tables | where tag == maxp | first | get data)
    let glyphs = (read16 $maxp 4)
    let image = ($IMAGE_HEX | decode hex)
    let payload = (bytes build 0x[00000000706e6720] $image)
    let one = (strike 16 $glyphs $payload)
    let sbix = (bytes build (u16 1) (u16 0) (u32 1) (u32 12) $one)
    let bad_payload = (bytes build ($payload | bytes at 0..7) 0x[00] ($payload | bytes at 9..))
    let bad = (strike 16 $glyphs $bad_payload)
    let good = (strike 32 $glyphs $payload)
    let fallback = (bytes build (u16 1) (u16 0) (u32 2) (u32 16) (u32 (16 + ($bad | bytes length))) $bad $good)
    let data = (bytes build 0x[0202000203] (u32 ($image | bytes length)) $image)
    let cbdt = (bytes build (u16 3) (u16 0) $data)
    let size = (bytes build (u32 56) (u32 24) (u32 1) (u32 0) 0x[000000000000000000000000000000000000000000000000] (u16 8) (u16 8) 0x[10102001])
    let cblc = (bytes build (u16 3) (u16 0) (u32 1) $size (u16 8) (u16 8) (u32 8) (u16 1) (u16 17) (u32 4) (u32 0) (u32 ($data | bytes length)))
    let sbix_table = (ttf-table sbix $sbix)
    let cbdt_tables = [(ttf-table CBLC $cblc) (ttf-table CBDT $cbdt)]
    # Separate large-block fixtures preserve strict near-opaque integration assertions while
    # the original 2x2 fonts remain the interpolation and exact-texel test inputs.
    let block_image = ($BLOCK_IMAGE_HEX | decode hex)
    let block_payload = (bytes build 0x[00000000706e6720] $block_image)
    let block_sbix = (bytes build (u16 1) (u16 0) (u32 1) (u32 12) (strike 16 $glyphs $block_payload))
    let block_data = (bytes build 0x[0808000809] (u32 ($block_image | bytes length)) $block_image)
    let block_cbdt = (bytes build (u16 3) (u16 0) $block_data)
    let block_cblc = (bytes build (u16 3) (u16 0) (u32 1) $size (u16 8) (u16 8) (u32 8) (u16 1) (u16 17) (u32 4) (u32 0) (u32 ($block_data | bytes length)))
    mkdir $output
    let cases = [
        {name: blocks_sbix.ttf, tables: ($core | append (ttf-table sbix $block_sbix))}
        {name: blocks_cbdt.ttf, tables: ($core | append [(ttf-table CBLC $block_cblc) (ttf-table CBDT $block_cbdt)])}
        {name: bitmap_sbix.ttf, tables: ($core | append $sbix_table)}
        {name: fallback_sbix.ttf, tables: ($core | append (ttf-table sbix $fallback))}
        {name: bitmap_cbdt.ttf, tables: ($core | append $cbdt_tables)}
        {name: hybrid_sbix.ttf, tables: ($core | append $color | append $sbix_table)}
        {name: hybrid_cbdt.ttf, tables: ($core | append $color | append $cbdt_tables)}
    ]
    for c in $cases {
        let bytes = (make-font $c.tables)
        $bytes | save --force ($output | path join $c.name)
        print $'($c.name)  ($bytes | hash sha256)'
    }
}
