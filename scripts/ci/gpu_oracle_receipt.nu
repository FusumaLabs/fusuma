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
        'FUSUMA_ORACLE_RESULT=PASS' => { if ($sumie | length) == 1 and ($vello | length) == 1 { 'PASS' } else { 'FAIL' } }
        'FUSUMA_ORACLE_RESULT=SKIP' => { if $required or ($vello | is-not-empty) { 'FAIL' } else { 'SKIP' } }
        _ => 'FAIL'
    }
}

def main [binary: string, receipt: string, --sweep, --required] {
    let executable = (canonical_path $binary true)
    let destination = (canonical_path $receipt false)
    let required = ($required or ('SUMIE_GPU_REQUIRED' in ($env | columns)))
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
    let status = if ($stdout_markers | is-not-empty) { 'FAIL' } else { classify $result.exit_code $result.stderr $required }
    let adapter_lines = ($result.stderr | lines | where {|line| ($line | str starts-with 'FUSUMA_ORACLE_ADAPTER_SUMIE=') or ($line | str starts-with 'FUSUMA_ORACLE_ADAPTER_VELLO=') })
    let receipt_data = {
        schema: 'fusuma-gpu-oracle-receipt-v1'
        scope: (if $sweep { 'gallery-sweep' } else { 'translucent-alpha' })
        command: ([$executable] | append $args)
        working_directory: $env.PWD
        executable_sha256: $hash
        required_adapter: $required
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
    if $status == 'FAIL' { exit 1 }
}
