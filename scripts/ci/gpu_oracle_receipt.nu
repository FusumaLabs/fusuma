#!/usr/bin/env nu
# One prebuilt gpu_pages test invocation per new, exclusively-created receipt directory.

# Reject relative paths, dot aliases and symlinked ancestors. The final path may be absent only for a receipt.
def canonical_path [path: string, existing: bool] {
    if $existing and ($path | path type) != 'file' {
        error make {msg: 'The prebuilt executable must be an existing regular file'}
    }
    let normalized = ($path | path expand --no-symlink)
    if $path != $normalized { error make {msg: 'Use an absolute normalized path without aliases'} }
    let parent = ($normalized | path dirname)
    let resolved = (try { $parent | path expand --strict } catch { error make {msg: 'Parent directory must exist'} })
    if $parent != $resolved { error make {msg: 'Symlinked path components are not accepted'} }
    if $existing {
        let actual = ($normalized | path expand --strict)
        if $actual != $normalized { error make {msg: 'Symlinked executables are not accepted'} }
    }
    $normalized
}

# Match the adapter fields actually printed by each renderer; no job label is evidence.
# Intentionally reject ambiguous, escaped, or duplicate field spellings.
export def adapter-matches [line: string, engine: string, backend: string, kind: string, name: string] {
    if not ($line | str starts-with $'FUSUMA_ORACLE_ADAPTER_($engine)=AdapterInfo {') or not ($line | str ends-with ' }') { return false }
    let names = ($line | parse -r '\bname: "(?<value>[^"\\]*)"')
    let kinds = ($line | parse -r '\bdevice_type: (?<value>[A-Za-z0-9]+)\b')
    let backends = ($line | parse -r '\bbackend: (?<value>[A-Za-z0-9]+)\b')
    ($names | length) == 1 and ($kinds | length) == 1 and ($backends | length) == 1 and ($names | first | get value) == $name and ($kinds | first | get value) == $kind and ($backends | first | get value) == $backend
}

# A successful process is not enough: only one exact result marker and genuine adapter metadata count.
export def classify [exit_code: int, stderr: string, required: bool] {
    let lines = ($stderr | lines)
    let results = ($lines | where {|line| $line | str starts-with 'FUSUMA_ORACLE_RESULT=' })
    let sumie = ($lines | where {|line| $line | str starts-with 'FUSUMA_ORACLE_ADAPTER_SUMIE=' })
    let vello = ($lines | where {|line| $line | str starts-with 'FUSUMA_ORACLE_ADAPTER_VELLO=' })
    let unknown = ($lines | where {|line| ($line | str starts-with 'FUSUMA_ORACLE_') and not (($line | str starts-with 'FUSUMA_ORACLE_RESULT=') or ($line | str starts-with 'FUSUMA_ORACLE_ADAPTER_SUMIE=') or ($line | str starts-with 'FUSUMA_ORACLE_ADAPTER_VELLO=')) })
    let malformed_whitespace = ($lines | where {|line| ($line != ($line | str trim)) and (($line | str trim) | str starts-with 'FUSUMA_ORACLE_') })
    let valid_info = {|values| ($values | length) <= 1 and ($values | all {|line| ($line =~ '^FUSUMA_ORACLE_ADAPTER_(SUMIE|VELLO)=AdapterInfo \{ .+ \}$') and ($line | str contains 'name: ') and ($line | str contains 'device_type: ') and ($line | str contains 'driver: ') and ($line | str contains 'driver_info: ') and ($line | str contains 'backend: ') }) }
    if $exit_code != 0 or ($results | length) != 1 or ($unknown | is-not-empty) or ($malformed_whitespace | is-not-empty) or not (do $valid_info $sumie) or not (do $valid_info $vello) { return 'FAIL' }
    match ($results | first) {
        'FUSUMA_ORACLE_RESULT=PASS' => {
            if ($sumie | length) == 1 and ($vello | length) == 1 and (($sumie.0 | str replace 'FUSUMA_ORACLE_ADAPTER_SUMIE=' '') == ($vello.0 | str replace 'FUSUMA_ORACLE_ADAPTER_VELLO=' '')) { 'PASS' } else { 'FAIL' }
        }
        'FUSUMA_ORACLE_RESULT=SKIP' => { if $required or ($vello | is-not-empty) { 'FAIL' } else { 'SKIP' } }
        _ => 'FAIL'
    }
}

def main [binary: string, receipt: string, --sweep, --required, --expect-backend: string, --expect-device-type: string, --expect-name: string] {
    let executable = (canonical_path $binary true)
    let destination = (canonical_path $receipt false)
    let required = ($required or ('SUMIE_GPU_REQUIRED' in ($env | columns)))
    let expected = [$expect_backend $expect_device_type $expect_name]
    let selected = ($expected | where {|x| $x != null })
    if ($selected | is-not-empty) and (($selected | length) != 3 or not $required or ($selected | any {|x| ($x | str trim | is-empty) or $x != ($x | str trim) or ($x =~ '[\r\n]') }) or $expect_backend not-in [Vulkan Metal Dx12 Gl] or $expect_device_type not-in [Cpu IntegratedGpu DiscreteGpu VirtualGpu Other]) { error make {msg: 'Expected adapter requires --required and all three valid exact fields'} }
    let test = if $sweep { 'sumie_on_the_gpu_against_vello_on_the_gpu' } else { 'regression_gpu_translucent_alpha_matches_on_solid_regions' }
    let args = ([$test '--exact' '--nocapture'] | append (if $sweep { ['--ignored'] } else { [] }))
    let hash = (open --raw $executable | hash sha256)
    # mkdir is the create-new primitive; never reuse an existing receipt, even a failed one.
    mkdir --fail-if-exists $destination
    let result = (try {
        if $required {
            with-env {SUMIE_GPU_REQUIRED: '1'} { ^$executable ...$args | complete }
        } else {
            ^$executable ...$args | complete
        }
    } catch {|err| {stdout: '', stderr: $"runner launch error: ($err.msg)", exit_code: -1} })
    let stdout_markers = ($result.stdout | lines | where {|line| ($line | str trim) | str starts-with 'FUSUMA_ORACLE_' })
    let classified = if ($stdout_markers | is-not-empty) { 'FAIL' } else { classify $result.exit_code $result.stderr $required }
    let adapter_lines = ($result.stderr | lines | where {|line| ($line | str starts-with 'FUSUMA_ORACLE_ADAPTER_SUMIE=') or ($line | str starts-with 'FUSUMA_ORACLE_ADAPTER_VELLO=') })
    let matched = if ($selected | is-empty) { null } else {
        let sumie = ($adapter_lines | where {|line| $line | str starts-with 'FUSUMA_ORACLE_ADAPTER_SUMIE=' })
        let vello = ($adapter_lines | where {|line| $line | str starts-with 'FUSUMA_ORACLE_ADAPTER_VELLO=' })
        ($sumie | length) == 1 and ($vello | length) == 1 and (adapter-matches $sumie.0 SUMIE $expect_backend $expect_device_type $expect_name) and (adapter-matches $vello.0 VELLO $expect_backend $expect_device_type $expect_name)
    }
    let status = if $classified == 'PASS' and $matched == false { 'FAIL' } else { $classified }
    let receipt_data = {
        schema: 'fusuma-gpu-oracle-receipt-v1'
        scope: (if $sweep { 'gallery-sweep' } else { 'translucent-alpha' })
        asserted_thresholds: (if $sweep { {rgb_page_mean_lt: 2.0, rgb_tile_mean_lte: 16.0, rgb_pixels_above_10_fraction_lte: 0.02, alpha_exact_opaque: true} } else { {alpha_expected_inside: 128, alpha_expected_outside: 0, alpha_exact: true} })
        command: ([$executable] | append $args)
        working_directory: $env.PWD
        executable_sha256: $hash
        required_adapter: $required
        expected_adapter: (if ($selected | is-empty) { null } else { {backend: $expect_backend, device_type: $expect_device_type, name: $expect_name, matched: $matched} })
        observed_at: (date now | format date '%Y-%m-%dT%H:%M:%S%:z')
        environment: {
            wgpu_backend: ($env.WGPU_BACKEND? | default null)
            vk_driver_files: ($env.VK_DRIVER_FILES? | default null)
            vk_icd_filenames: ($env.VK_ICD_FILENAMES? | default null)
        }
        exit_code: $result.exit_code
        status: $status
        adapter_lines: $adapter_lines
        stdout: $result.stdout
        stderr: $result.stderr
        note: 'One invocation only; adapter metadata is reported by the test. Not a hardware calibration.'
    }
    $receipt_data | to json --indent 2 | save ($destination | path join 'receipt.json')
    print $"GPU oracle ($status): ($destination)"
    let summary = ($env.GITHUB_STEP_SUMMARY? | default '')
    if not ($summary | is-empty) {
        $"### GPU oracle: ($status)\n\nScope: ($receipt_data.scope). See the retained receipt for adapter metadata and threshold details.\n\n" | save --append $summary
    }
    if $status == 'FAIL' { exit 1 }
}
