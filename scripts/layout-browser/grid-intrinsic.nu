#!/usr/bin/env nu
# Generates inputs only. Captures must be made independently; nothing launches a browser or Cargo.
use driver.nu [compare validate-records]
const DIR = (path self | path dirname)
const TEMPLATE = ($DIR | path join '..' '..' 'crates' 'fusuma-platform-web' 'tests' 'host-browser' 'grid-intrinsic-template.html')

def fail [s: string] { error make {msg: $'UNVERIFIED: ($s)'} }

# The columns a case names one by one: `auto`, `fixed:<px>`, `minmax:<min>:<max>`
# or `fill:<fr>`. A named-track case has no `fixed`/`fr1`/`fr2`/`last_auto`; those
# only spell a three-column grid whose second and third columns are fractions.
const TRACK_SPEC = '^(?:auto|fixed:(?:[0-9]|[1-9][0-9]{0,2})|minmax:(?:[0-9]|[1-9][0-9]{0,2}):(?:[0-9]|[1-9][0-9]{0,2})|fill:[1-9][0-9]{0,2})$'
const NAMED_FIELDS = [child_width gap id margin_left margin_right span tracks]
const LEGACY_FIELDS = [child_width fixed fr1 fr2 gap id last_auto margin_left margin_right span]
const OPTIONAL_FIELDS = [intrinsic_height logical percent_height second]

export def validate-tracks [tracks: any] {
    if (($tracks | describe) !~ '^list') or ($tracks | length) < 2 or ($tracks | length) > 4 { fail 'invalid tracks' }
    for t in $tracks {
        if (($t | describe) != 'string') or ($t !~ $TRACK_SPEC) { fail 'invalid track spec' }
        let parts = ($t | split row ':')
        if $parts.0 == 'minmax' {
            let low = ($parts.1 | into int)
            let high = ($parts.2 | into int)
            # The compact track packs each bound in seven bits, and the minimum wins above the maximum.
            if $low > 127 or $high > 127 or $low > $high { fail 'invalid track bounds' }
        } else if $parts.0 == 'fixed' {
            if ($parts.1 | into int) > 255 { fail 'invalid track bounds' }
        } else if $parts.0 == 'fill' {
            if ($parts.1 | into int) > 255 { fail 'invalid track bounds' }
        }
    }
}
export def manifest [path: path] {
    validate-manifest (open $path)
}
export def validate-manifest [m: record] {
    if (($m | columns | sort) != [cases description schema]) or $m.schema != 1 or ($m.cases | is-empty) { fail 'manifest shape' }
    mut ids = []
    for c in $m.cases {
        let fields = ($c | columns | sort)
        let named = ('tracks' in $fields)
        let required = (if $named { $NAMED_FIELDS } else { $LEGACY_FIELDS })
        if not (($required | all {|k| $k in $fields })) or not (($fields | all {|k| $k in ($required | append $OPTIONAL_FIELDS) })) { fail 'case fields' }
        let columns = (if $named { $c.tracks | length } else { 3 })
        if $named {
            validate-tracks $c.tracks
            # The percentage-height mode is a single fixed column with no other input.
            if 'percent_height' in $fields { fail 'case fields' }
        }
        if 'second' in $fields {
            if (($c.second | describe) !~ '^record') or (($c.second | columns | sort) != [child_width margin_left margin_right span]) { fail 'second child fields' }
            for key in [child_width margin_left margin_right] {
                let n = ($c.second | get $key)
                if (($n | describe) != 'int') or $n < 0 or $n > 255 { fail $'invalid second ($key)' }
            }
            if (($c.second.span | describe) != 'int') or $c.second.span < 1 or $c.second.span > $columns { fail 'invalid second span' }
        }
        if 'percent_height' in $fields {
            for key in [percent_height intrinsic_height] {
                let n = ($c | get $key)
                if (($n | describe) != 'int') or $n < 1 or $n > 100 { fail $'invalid ($key)' }
            }
            # This mode is a single fixed column with one in-flow child and no margin/gap.
            if $c.span != 1 or $c.last_auto != 1 or $c.gap != 0 or $c.margin_left != 0 or $c.margin_right != 0 or ('second' in $fields) { fail 'invalid auto-row case' }
        }
        let logical = ($c | get -o logical | default 0)
        if (($logical | describe) != 'int') or ($logical not-in [0 1]) { fail 'invalid logical selector' }
        if (($c.id | describe) != 'string') or ($c.id !~ '^[a-z][a-z0-9_]*$') or ($c.id in $ids) { fail 'case id' }
        $ids = ($ids | append $c.id)
        let numbers = (if $named { [child_width gap margin_left margin_right] } else { [fixed fr1 fr2 child_width gap margin_left margin_right] })
        for key in $numbers {
            let n = ($c | get $key)
            if (($n | describe) != 'int') or $n < 0 or $n > 255 { fail $'invalid ($key)' }
        }
        if not $named and ($c.fr1 == 0 or $c.fr2 == 0) { fail 'zero fraction' }
        if (($c.span | describe) != 'int') or $c.span < 1 or $c.span > $columns { fail 'invalid span' }
        if not $named and ((($c.last_auto | describe) != 'int') or ($c.last_auto not-in [0 1])) { fail 'invalid auto selector' }
    }
    $m
}
export def generated [m: record] {
    let lines = ($m.cases | each {|c| [$c.id ($c | get -o fixed | default 0) ($c | get -o fr1 | default 0) ($c | get -o fr2 | default 0) $c.child_width $c.gap $c.margin_left $c.margin_right $c.span ($c | get -o last_auto | default 0) ($c | get -o logical | default 0) ($c | get -o percent_height | default 0) ($c | get -o intrinsic_height | default 0) ($c | get -o second.child_width | default 0) ($c | get -o second.margin_left | default 0) ($c | get -o second.margin_right | default 0) ($c | get -o second.span | default 0) (if 'tracks' in ($c | columns) { $c.tracks | str join '|' } else { '-' })] | each {|x| $x | into string } | str join "\t" })
    let tsv = (($lines | str join "\n") + "\n")
    let cases = ($m.cases | to json -r | str replace -a '<' '\u003c')
    let html = (open --raw $TEMPLATE | str replace '__CASES__' $cases)
    {tsv: $tsv, html: $html}
}
def comparison-manifest [m: record] {
    {cases: ($m.cases | each {|c| {id: $c.id, children: (if ('percent_height' in ($c | columns)) or ('second' in ($c | columns)) { [null null null] } else { [null null] })} })}
}
export def capture [manifest_path: path, provenance_path: path] {
    let m = (manifest $manifest_path)
    if not ($provenance_path | path exists) { fail 'capture provenance absent' }
    let p = (open $provenance_path)
    if $p.schema != 1 or $p.kind != 'local_chromium_capture' { fail 'capture provenance' }
    if ((open --raw $manifest_path | hash sha256) != $p.manifest_sha256) { fail 'manifest hash mismatch' }
    if (($p.browser_file | path basename) != $p.browser_file) { fail 'browser_file must be a basename' }
    let bp = ($provenance_path | path dirname | path join $p.browser_file)
    if not ($bp | path exists) { fail 'browser result absent' }
    if ((open --raw $bp | hash sha256) != $p.browser_sha256) { fail 'browser output hash mismatch' }
    let b = (open $bp)
    if $b.user_agent != $p.browser_user_agent or $b.device_pixel_ratio != $p.device_pixel_ratio { fail 'browser UA or DPR mismatch' }
    let gen = (generated $m)
    if ($gen.tsv | hash sha256) != $p.generated_tsv_sha256 or ($gen.html | hash sha256) != $p.generated_html_sha256 { fail 'generated input hash mismatch' }
    validate-records (comparison-manifest $m) $b 'browser'
    {manifest: $m, provenance: $p, browser: $b, tsv: $gen.tsv}
}
export def grid-compare [m: record, browser: record, walks: record, mode: string, tsv: string] {
    compare (comparison-manifest $m) $browser $walks $mode $tsv
}
def main [] { print 'Generate or compare uncaptured intrinsic grid fixtures; see --help.' }
def 'main generate' [manifest_path: path, out: path] {
    let g = (generated (manifest $manifest_path)); mkdir $out
    $g.tsv | save --force --raw ($out | path join 'cases.tsv')
    $g.html | save --force --raw ($out | path join 'index.html')
}
def 'main capture-check' [manifest_path: path, provenance_path: path] {
    let c = (capture $manifest_path $provenance_path)
    print $'CAPTURE ONLY: ($c.manifest.cases | length) cases; both Rust walks and browser parity remain unverified'
}
def 'main compare' [manifest_path: path, provenance_path: path, walks_path: path, mode: string, out: path] {
    let c = (capture $manifest_path $provenance_path); let walks = (open $walks_path)
    let differences = (grid-compare $c.manifest $c.browser $walks $mode $c.tsv)
    {schema: 1, feature_mode: $mode, capture_provenance: $c.provenance, differences: $differences, browser: $c.browser, walks: $walks} | to json --indent 2 | save --force $out
    if not ($differences | is-empty) { fail $'($differences | length) coordinate differences: ($differences | to json -r)' }
    print $'($mode): 0 coordinate differences beyond established limits'
}
