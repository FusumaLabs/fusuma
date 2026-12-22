#!/usr/bin/env nu
# Checks a self-reported inventory and the bytes it names, not presentation or provenance.
use ../registry/receipt.nu [strict-json]

const SCALES = ['100' '125' '150' '175' '200']
const CASES = ['caption_romanian' 'caption_hello' 'body_overhang' 'body_hello' 'title_accent']

def fail [message: string] { error make {msg: $message} }
def fields [value: any, names: list<string>, context: string] {
    if ($value | describe --detailed | get type) != 'record' or ($value | columns | sort) != ($names | sort) { fail $'($context): missing or unexpected fields' }
}
def text [value: any, context: string] {
    if ($value | describe) != 'string' or ($value | str trim | is-empty) { fail $'($context): nonempty string required' }
}
def digest [value: any, context: string] {
    if ($value | describe) != 'string' or not ($value =~ '^[0-9a-f]{64}$') { fail $'($context): lowercase SHA-256 required' }
}
def positive [value: any, context: string] {
    if ($value | describe) not-in ['int' 'float'] or $value <= 0 { fail $'($context): positive number required' }
}
def dimensions [value: any, context: string] {
    fields $value [width height] $context
    positive $value.width $context
    positive $value.height $context
}
def review [value: any, context: string] {
    fields $value [result reviewer notes] $context
    if $value.result not-in [pass fail not-reviewed] { fail $'($context): invalid review result' }
    text $value.reviewer $context
    text $value.notes $context
}

# Directory traversal and links are refused component by component. This is a
# local operator preflight, not race-safe against concurrent path replacement.
def artifact [root: string, value: any, image: bool, context: string] {
    fields $value [path sha256 description] $context
    text $value.description $context
    digest $value.sha256 $context
    text $value.path $context
    let parts = ($value.path | split row '/')
    if ($parts | any {|part| not ($part =~ '^[A-Za-z0-9_][A-Za-z0-9_.-]*$') or $part in ['.' '..'] }) { fail $'($context): unsafe relative path' }
    mut current = $root
    for item in ($parts | enumerate) {
        $current = ($current | path join $item.item)
        let entry = (ls --all --directory $current | first)
        if $item.index == (($parts | length) - 1) {
            if $entry.type != 'file' { fail $'($context): expected regular file' }
        } else if $entry.type != 'dir' { fail $'($context): expected nonsymlink directory' }
    }
    let bytes = (open --raw $current | into binary)
    if ($bytes | hash sha256) != $value.sha256 { fail $'($context): artifact digest mismatch' }
    if $image and (($bytes | bytes length) < 8 or ($bytes | bytes at 0..7) != (0x[89 50 4e 47 0d 0a 1a 0a])) { fail $'($context): PNG signature required' }
    $value.sha256
}

# expected commit is supplied independently by the operator. lock and executable
# must be separately supplied file paths; a receipt's self-report is never enough.
export def verify [receipt: binary, expected_commit: string, lock: binary, executable: binary, artifact_dir: string] {
    if not ($expected_commit =~ '^[0-9a-f]{40}$') { fail 'expected commit must be a full lowercase SHA' }
    let root_entry = (ls --all --directory $artifact_dir | first)
    if $root_entry.type != 'dir' { fail 'artifact root must be a non-symlink directory' }
    let root = ($artifact_dir | path expand --strict)
    let r = (strict-json $receipt).value
    fields $r [schema_version source_commit lockfile_sha256 executable_sha256 build operator font_configuration display_requests labels] receipt
    if ($r.schema_version | describe) != 'int' or $r.schema_version != 1 or $r.source_commit != $expected_commit { fail 'schema or exact commit mismatch' }
    if ($lock | bytes length) == 0 or ($executable | bytes length) == 0 { fail 'lockfile and executable must be nonempty' }
    digest $r.lockfile_sha256 lock
    digest $r.executable_sha256 executable
    if ($lock | hash sha256) != $r.lockfile_sha256 or ($executable | hash sha256) != $r.executable_sha256 { fail 'lockfile or executable digest mismatch' }
    text $r.operator operator
    text $r.font_configuration font
    fields $r.build [command features toolchain target backend] build
    for key in [command toolchain target backend] { text ($r.build | get $key) $key }
    if not (($r.build.features | describe) | str starts-with 'list') { fail 'features must be an array' }
    for feature in $r.build.features { text $feature feature }
    if ($r.build.features | uniq | length) != ($r.build.features | length) { fail 'duplicate feature' }
    fields $r.display_requests $SCALES display_requests
    fields $r.labels $SCALES labels
    mut open = []
    mut screen_digests = []
    for scale in $SCALES {
        let request = ($r.display_requests | get $scale)
        if ($request | get -o status) == 'unavailable' {
            fields $request [status reason] $'display ($scale)'
            text $request.reason reason
            $open = ($open | append $'display:($scale):unavailable')
        } else {
            fields $request [status observed_winit_scale_factor observed_scale_source os_compositor display_identity physical_display_pixels window_physical_pixels window_logical_size theme_text_scale_percent capture_method stationary_screen moving_screen backing probe_log visual_review capture_time_utc] $'display ($scale)'
            if $request.status != 'captured' { fail 'invalid display status' }
            positive $request.observed_winit_scale_factor scale
            if (($request.observed_winit_scale_factor * 100) - ($scale | into int) | math abs) > 0.000001 { fail $'display ($scale): observed factor differs from requested scale' }
            for key in [observed_scale_source os_compositor display_identity capture_method capture_time_utc] { text ($request | get $key) $key }
            if not ($request.capture_time_utc =~ '^[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}Z$') { fail 'capture timestamp must be UTC seconds' }
            try { $request.capture_time_utc | into datetime | ignore } catch { fail 'invalid capture timestamp' }
            for key in [physical_display_pixels window_physical_pixels window_logical_size] { dimensions ($request | get $key) $key }
            if ($request.theme_text_scale_percent | describe) != 'int' or $request.theme_text_scale_percent < 1 { fail 'invalid text scale' }
            review $request.visual_review visual_review
            let capture_paths = [$request.stationary_screen.path $request.moving_screen.path $request.backing.path $request.probe_log.path]
            if ($capture_paths | uniq | length) != 4 { fail 'capture roles require distinct artifact paths' }
            if $request.visual_review.result != 'pass' { $open = ($open | append $'display:($scale):review') }
            for key in [stationary_screen moving_screen] {
                let hash = (artifact $root ($request | get $key) true $'display ($scale) ($key)')
                if $hash in $screen_digests { fail 'duplicate screen capture bytes across requests or movement states' }
                $screen_digests = ($screen_digests | append $hash)
            }
            artifact $root $request.backing true backing | ignore
            artifact $root $request.probe_log false probe_log | ignore
        }
        let set = ($r.labels | get $scale)
        fields $set $CASES $'labels ($scale)'
        for name in $CASES {
            let case = ($set | get $name)
            if ($case | get -o status) == 'unavailable' {
                fields $case [status reason] $'label ($scale) ($name)'
                text $case.reason reason
                $open = ($open | append $'label:($scale):($name):unavailable')
            } else {
                fields $case [status theme selected_face direct_reference actual_label comparison comparison_method missing_pixels inside_differences review] $'label ($scale) ($name)'
                if $case.status != 'compared' { fail 'invalid label status' }
                for key in [theme selected_face comparison_method] { text ($case | get $key) $key }
                for key in [missing_pixels inside_differences] {
                    let n = ($case | get $key)
                    if ($n | describe) != 'int' or $n < 0 { fail 'invalid pixel count' }
                    if $n != 0 { $open = ($open | append $'label:($scale):($name):($key)') }
                }
                review $case.review label_review
                if $case.review.result != 'pass' { $open = ($open | append $'label:($scale):($name):review') }
                for key in [direct_reference actual_label comparison] { artifact $root ($case | get $key) true $'label ($scale) ($name) ($key)' | ignore }
            }
        }
    }
    {kind: 'self-reported-inventory-only', candidate: $expected_commit, state: (if ($open | is-empty) { 'structurally-complete-unverified' } else { 'incomplete' }), open: $open}
}

def main [receipt: path, expected_commit: string, lock: path, executable: path, artifact_dir: path] {
    verify (open --raw $receipt | into binary) $expected_commit (open --raw $lock | into binary) (open --raw $executable | into binary) $artifact_dir | to json
}
