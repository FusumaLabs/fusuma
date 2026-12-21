#!/usr/bin/env nu
# Offline browser-layout fixture driver. The captured 10-case HTML is the format template;
# expanded manifests never inherit its Chrome results. No browser or Cargo is started here.

const DIR = (path self | path dirname)
const FIXTURE = ($DIR | path join 'fixtures.json')
const TEMPLATE = ($DIR | path join 'captures' 'index.html')

def fail [message: string] { error make {msg: $"UNVERIFIED: ($message)"} }

def integer [x: any, low: int, high: int, label: string] {
    if (($x | describe) != 'int') or $x < $low or $x > $high { fail $"($label): expected integer ($low)..($high)" }
}

export def manifest [file: path] {
    let data = (open $file)
    if (($data | columns | sort) != [cases description excluded schema]) or $data.schema != 1 { fail 'manifest schema/fields' }
    if (($data.cases | describe) !~ '^(list|table)') or ($data.cases | is-empty) { fail 'empty cases' }
    mut seen = []
    for c in $data.cases {
        if (($c | columns | sort) != [children gap height id width wrap]) { fail 'case fields' }
        if (($c.id | describe) != 'string') or ($c.id !~ '^[a-z][a-z0-9_]*$') or ($c.id in $seen) { fail 'invalid or duplicate case id' }
        $seen = ($seen | append $c.id)
        integer $c.width 1 2000 $c.id; integer $c.height 1 2000 $c.id; integer $c.gap 0 100 $c.id
        if (($c.wrap | describe) != 'bool') or (($c.children | length) < 1) or (($c.children | length) > 16) { fail 'wrap/child count' }
        for child in $c.children {
            let keys = ($child | columns)
            if ('width' not-in $keys) or ('height' not-in $keys) or not ($keys | all {|k| $k in [width height grow basis shrink] }) { fail 'child fields' }
            let w = $child.width
            if ($w | describe) == 'int' { integer $w 0 2000 $c.id } else if ($w | describe) != 'string' or ($w !~ '^(?:\d|[1-9]\d|100)(?:\.\d{1,2})?%$') or $c.wrap { fail 'unsupported width/percent wrap' }
            integer $child.height 0 2000 $c.id
            let grow = (if 'grow' in $keys { $child.grow } else { 0 }); let basis = (if 'basis' in $keys { $child.basis } else { 0 }); let shrink = (if 'shrink' in $keys { $child.shrink } else { 0 })
            integer $grow 0 10 $c.id; integer $basis 0 2000 $c.id; integer $shrink 0 10 $c.id
            if ($grow > 0) and (($basis == 0) or (($w | describe) != 'int') or ($basis != $w)) { fail 'grow basis' }
            if ($grow == 0) and ($basis != 0) { fail 'basis requires grow' }
        }
    }
    if ($data.excluded | is-empty) { fail 'missing exclusions' }
    mut excluded = []
    for item in $data.excluded {
        if (($item | columns | sort) != [feature reason]) or (($item.feature | describe) != 'string') or (($item.reason | describe) != 'string') or (($item.feature | str trim | is-empty)) or (($item.reason | str trim | is-empty)) or ($item.feature in $excluded) { fail 'invalid exclusions' }
        $excluded = ($excluded | append $item.feature)
    }
    $data
}

def width [w: any] {
    if ($w | describe) == 'int' { return $"px:($w)" }
    let number = ($w | str replace '%' '' | split row '.')
    let fraction = (if ($number | length) == 1 { '00' } else { $"($number.1)00" | str substring 0..1 })
    $"pc:(($number.0 | into int) * 100 + ($fraction | into int))"
}

export def generated [data: record] {
    mut lines = []
    for c in $data.cases {
        let wrapping = (if $c.wrap {1} else {0})
        $lines = ($lines | append $"case\t($c.id)\t($c.width)\t($c.height)\t($wrapping)\t($c.gap)")
        for x in $c.children {
            let grow = ($x | get -o grow | default 0); let basis = ($x | get -o basis | default 0); let shrink = ($x | get -o shrink | default 0)
            $lines = ($lines | append $"child\t(width $x.width)\t($x.height)\t($grow)\t($basis)\t($shrink)")
        }
        $lines = ($lines | append 'end')
    }
    let tsv = (($lines | str join "\n") + "\n")
    let cases = ($data.cases | to json -r | str replace -a '<' '\u003c')
    let html = (open --raw $TEMPLATE | str replace -r 'const cases=.*;' $"const cases=($cases);")
    {tsv: $tsv, html: $html}
}

export def capture [manifest_path: path, provenance_path: path] {
    let m = (manifest $manifest_path)
    if not ($provenance_path | path exists) { fail 'browser capture provenance absent' }
    let p = (open $provenance_path)
    if $p.schema != 1 or $p.kind != 'local_chromium_capture' { fail 'capture provenance' }
    if ((open --raw $manifest_path | hash sha256) != $p.manifest_sha256) { fail 'manifest hash mismatch' }
    if (($p.browser_file | path basename) != $p.browser_file) { fail 'browser_file must be a basename' }
    let bp = ($provenance_path | path dirname | path join $p.browser_file)
    if not ($bp | path exists) { fail 'browser capture result absent' }
    if ((open --raw $bp | hash sha256) != $p.browser_sha256) { fail 'browser output hash mismatch' }
    let b = (open $bp)
    if $b.user_agent != $p.browser_user_agent or $b.device_pixel_ratio != $p.device_pixel_ratio { fail 'browser UA or DPR mismatch' }
    let gen = (generated $m)
    if (($gen.tsv | hash sha256) != $p.generated_tsv_sha256) { fail 'TSV hash mismatch' }
    if (($gen.html | hash sha256) != $p.generated_html_sha256) { fail 'HTML hash mismatch' }
    validate-records $m $b 'browser'
    {manifest: $m, provenance: $p, browser: $b, tsv: $gen.tsv}
}

export def validate-records [m: record, data: record, label: string] {
    if $data.schema != 1 { fail $"($label): schema" }
    let expected = ($m.cases | get id)
    let ids = ($data.cases | get id)
    if ($ids | length) != ($expected | length) or (($ids | uniq | length) != ($ids | length)) or (($ids | sort) != ($expected | sort)) { fail $"($label): missing, duplicate or unknown case" }
    for c in $m.cases {
        let rects = ($data.cases | where id == $c.id | get 0.rects)
        if ($rects | length) != (($c.children | length) + 1) { fail $"($label): rectangle count for ($c.id)" }
        for r in $rects {
            if ($r | length) != 4 { fail $"($label): rectangle shape for ($c.id)" }
            for x in $r {
                if (($x | describe) not-in [int float]) or not ($x >= -1000000000 and $x <= 1000000000) { fail $"($label): nonfinite or invalid coordinate for ($c.id)" }
            }
        }
    }
}

export def compare [m: record, browser: record, walks: record, mode: string, tsv: string] {
    if $mode not-in ['box-model' 'box-model,alloc'] or $walks.feature_mode != $mode { fail 'feature mode mismatch' }
    if $walks.cases_tsv != $tsv { fail 'case input mismatch' }
    validate-records $m $browser 'browser'; validate-records $m $walks.toolkit 'toolkit'; validate-records $m $walks.tsubo 'tsubo'
    mut diffs = []
    for c in $m.cases {
        let b = ($browser.cases | where id == $c.id | get 0.rects)
        let u = ($walks.toolkit.cases | where id == $c.id | get 0.rects)
        let t = ($walks.tsubo.cases | where id == $c.id | get 0.rects)
        for i in 0..(($b | length) - 1) {
            for axis in 0..3 {
                let a = ([x y width height] | get $axis)
                let x = ($u | get $i | get $axis); let y = ($t | get $i | get $axis); let expected = ($b | get $i | get $axis)
                if $x != $y { $diffs = ($diffs | append {walk: walks, case: $c.id, node: $i, axis: $a, left: $x, right: $y, comparison: toolkit_vs_tsubo}) }
                if (($x - $expected) | math abs) > 1 { $diffs = ($diffs | append {walk: toolkit, case: $c.id, node: $i, axis: $a, left: $expected, right: $x, comparison: browser_vs_walk}) }
                if (($y - $expected) | math abs) > 1 { $diffs = ($diffs | append {walk: tsubo, case: $c.id, node: $i, axis: $a, left: $expected, right: $y, comparison: browser_vs_walk}) }
            }
        }
    }
    $diffs
}

def main [] { print 'Use generate, capture-check, or compare; see --help.' }

def 'main generate' [manifest_path: path, out: path] {
    let data = (generated (manifest $manifest_path)); mkdir $out
    $data.tsv | save --force --raw ($out | path join 'cases.tsv')
    $data.html | save --force --raw ($out | path join 'index.html')
}

def 'main capture-check' [manifest_path: path, provenance_path: path] {
    let c = (capture $manifest_path $provenance_path)
    print $"CAPTURE ONLY: ($c.manifest.cases | length) cases; Rust walks and browser parity remain unverified"
}

def 'main compare' [manifest_path: path, provenance_path: path, walks_path: path, mode: string, out: path] {
    let c = (capture $manifest_path $provenance_path); let walks = (open $walks_path)
    let differences = (compare $c.manifest $c.browser $walks $mode $c.tsv)
    {schema: 1, feature_mode: $mode, tolerance_px: 1, capture_provenance: $c.provenance, browser: $c.browser, walks: $walks, differences: $differences} | to json --indent 2 | save --force $out
    for d in $differences { print $"($mode) ($d.walk) case=($d.case) node=($d.node) ($d.axis): left=($d.left) right=($d.right) ($d.comparison)" }
    if not ($differences | is-empty) { fail $"($differences | length) coordinate differences" }
    print $"($mode): 0 coordinate differences beyond established limits"
}
