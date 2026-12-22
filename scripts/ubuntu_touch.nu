#!/usr/bin/env nu
# Read-only diagnostics. This is intentionally not an app installer or launcher.

# Validate a name resolved relative to XDG_RUNTIME_DIR, not an arbitrary path.
export def valid-display-name [name: string] {
    ($name | is-not-empty) and ($name != '.') and ($name != '..') and not ($name | str contains '/') and not ($name | str contains (char nul))
}

# Socket presence is only a prerequisite; it does not prove confined access or protocol support.
export def assess [os: string, runtime: string, display: string, socket: bool] {
    if $os != 'linux' { return {status: 'blocked', reason: 'run this diagnostic inside a Linux Ubuntu Touch app session'} }
    if ($runtime | is-empty) or (($runtime | path type) != 'dir') or not ($runtime | str starts-with '/') {
        return {status: 'blocked', reason: 'XDG_RUNTIME_DIR must be an existing absolute directory'}
    }
    if not (valid-display-name $display) { return {status: 'blocked', reason: 'WAYLAND_DISPLAY must be a socket name in XDG_RUNTIME_DIR'} }
    if not $socket { return {status: 'blocked', reason: 'Wayland socket is absent or not a Unix socket'} }
    {status: 'blocked', reason: 'socket exists, but confined Wayland, winit and input-method compatibility remain unverified'}
}

# Does not launch anything. Exit status stays non-zero even if a socket exists.
def main [] {
    let os = $nu.os-info.name
    let runtime = ($env.XDG_RUNTIME_DIR? | default '')
    let display = ($env.WAYLAND_DISPLAY? | default '')
    let socket = if $os == 'linux' and (valid-display-name $display) and ($runtime | str starts-with '/') {
        let result = (do { ^test -S ($runtime | path join $display) } | complete)
        $result.exit_code == 0
    } else { false }
    let result = (assess $os $runtime $display $socket)
    print -e $'Ubuntu Touch packaging preflight: ($result.reason). No package or app was launched.'
    exit 1
}
