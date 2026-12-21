#!/usr/bin/env nu
# A bounded, manual Docker test of the real Q8 supervisor. Never invokes Cargo or fills host disk.
# Retain the output directory and container for inspection; no other owner's files are touched.

def fail [s: string] { error make {msg: $"Q8 teardown: ($s)"} }

# Exposed for fake controls. A failing df, premature exit, OOM, missing child or survivor is NOT a pass.
export def classify [r: record] {
    if $r.exit != 1 or $r.running or $r.oom or ($r.error | is-not-empty) { return false }
    if $r.low <= 0 or $r.low > 8388608 { return false }
    if not ($r.top | str contains 'q8_teardown_child.nu') { return false }
    if not ($r.stderr | str contains 'disk floor crossed or df failed during command') { return false }
    if $r.escaped or not $r.child_gone { return false }
    true
}

# Fail before creating evidence or starting Docker if the evidence volume cannot meet the Q8 floor.
export def require-space [df: record] {
    if $df.exit_code != 0 { fail 'df failed before teardown test' }
    let free = (try { $df.stdout | lines | last | str trim | into int } catch { fail 'invalid df output before teardown test' })
    if $free < 21474836480 { fail 'need at least 20 GiB on evidence volume before teardown test' }
    $free
}

export def host-child-pid [top: string] {
    let rows = ($top | lines | where {|line| $line | str contains 'q8_teardown_child.nu' })
    if ($rows | length) != 1 { fail 'docker top must identify exactly one descendant before trigger' }
    let pid = (try { $rows | first | str trim | split row --regex '\s+' | first | into int } catch { 0 })
    if $pid <= 1 { fail 'docker top did not return a valid host descendant PID' }
    $pid
}

def command [argv: list<string>, log: string] {
    {argv: $argv} | to json --indent 2 | save --raw $"($log).argv.json"
    let r = (do { ^$argv.0 ...($argv | skip 1) } | complete)
    $r.stdout | save --raw $"($log).stdout"
    $r.stderr | save --raw $"($log).stderr"
    $"($r.exit_code)\n" | save --raw $"($log).status"
    if $r.exit_code != 0 { fail $"command failed: ($argv | str join ' ')" }
    $r.stdout
}

def main [--repo: string, --tool-rev: string, --image-id: string, --out: string] {
    if $tool_rev !~ '^[0-9a-f]{40}$' or $image_id !~ '^sha256:[0-9a-f]{64}$' { fail 'expected full tool commit and local image ID' }
    let repo = ($repo | path expand --strict)
    let out = ($out | path expand --no-symlink)
    let parent = ($out | path dirname)
    if ($repo | str contains ':') or ($out | str contains ':') { fail 'mount paths cannot contain colons' }
    if $parent != ($parent | path expand --strict) or $out == $repo or ($out | str starts-with $"($repo)/") { fail 'evidence parent must be canonical, outside the checkout' }
    let head = (do { ^git -C $repo rev-parse HEAD } | complete)
    let main = (do { ^git -C $repo rev-parse --verify refs/heads/main } | complete)
    let status = (do { ^git -C $repo status --porcelain=v1 --untracked-files=all } | complete)
    if $head.exit_code != 0 or ($head.stdout | str trim) != $tool_rev or $main.exit_code != 0 or ($main.stdout | str trim) != $tool_rev or $status.exit_code != 0 or ($status.stdout | str trim | is-not-empty) { fail 'checkout and local main must be clean at reviewed tool commit' }
    let disk = (do { ^df --output=avail -B1 -- $parent } | complete)
    let free = (require-space $disk)
    mkdir --fail-if-exists $out
    {argv: [df --output=avail -B1 -- $parent], exit_code: $disk.exit_code, stdout: $disk.stdout, stderr: $disk.stderr, free_bytes: $free} | to json --indent 2 | save --raw ($out | path join disk-preflight.json)
    let inspect = (command [docker image inspect $image_id] ($out | path join image))
    if (($inspect | from json | first | get Id) != $image_id) { fail 'local image ID mismatch' }
    let uid = (command [id -u] ($out | path join uid) | str trim)
    let gid = (command [id -g] ($out | path join gid) | str trim)
    let name = $"q8-teardown-(random uuid)"
    let args = [docker run --pull=never --detach --network=none --read-only --init=false --entrypoint nu
        --cap-drop=ALL --security-opt=no-new-privileges --pids-limit=64
        --user $"($uid):($gid)" --env PATH=/opt/cargo/bin:/usr/bin:/bin
        --volume $"($repo):/repo:ro" --volume $"($out):/q8-evidence:rw"
        --tmpfs /q8-low:rw,size=8m --name $name $image_id --no-config-file /repo/scripts/ci/q8_teardown_probe.nu]
    let container = (command $args ($out | path join start) | str trim)
    if $container !~ '^[0-9a-f]{64}$' { fail 'Docker returned an invalid container ID' }
    for _ in 1..100 {
        if (($out | path join child-ready.txt) | path exists) { break }
        sleep 100ms
    }
    if not (($out | path join child-ready.txt) | path exists) { fail $"child did not start; inspect owned container ($container)" }
    let top = (command [docker top $container -eo pid,ppid,args] ($out | path join top))
    let child_pid = (host-child-pid $top)
    $"($child_pid)\n" | save --raw ($out | path join child-host-pid.txt)
    'trigger' | save --raw ($out | path join trigger.txt)
    let waited = (command [timeout 25s docker wait $container] ($out | path join wait) | str trim | into int)
    let state = (command [docker inspect $container] ($out | path join container) | from json | first | get State)
    let logs = (do { ^docker logs $container } | complete)
    $logs.stdout | save --raw ($out | path join container.stdout)
    $logs.stderr | save --raw ($out | path join container.stderr)
    $"($logs.exit_code)\n" | save --raw ($out | path join container-logs.status)
    if $logs.exit_code != 0 { fail 'cannot collect container logs' }
    # The child would write the escape marker 15s after readiness; wait longer than that before checking.
    sleep 17sec
    # `docker top` reported the host PID. A still-existing or reused PID conservatively fails.
    let ps = (do { ^ps -p $child_pid -o pid= } | complete)
    $ps.stdout | save --raw ($out | path join child-ps.stdout)
    $ps.stderr | save --raw ($out | path join child-ps.stderr)
    $"($ps.exit_code)\n" | save --raw ($out | path join child-ps.status)
    let child_gone = ($ps.exit_code == 1 and ($ps.stdout | str trim | is-empty) and ($ps.stderr | str trim | is-empty))
    let guard = (open --raw ($out | path join guard.log) | decode utf-8 | lines | last)
    let low = (try { $guard | split row ' ' | last | into int } catch { 0 })
    let report = {exit: $state.ExitCode, running: $state.Running, oom: $state.OOMKilled,
        error: $state.Error, low: $low, top: $top, stderr: $logs.stderr, child_gone: $child_gone,
        escaped: (($out | path join descendant-escaped.txt) | path exists), waited: $waited}
    $report | to json --indent 2 | save --raw ($out | path join report.json)
    if $waited != $state.ExitCode or not (classify $report) { fail 'teardown criteria failed; retain all evidence' }
    print $"Q8 Docker teardown check passed; retain ($out), container ($container)"
}
