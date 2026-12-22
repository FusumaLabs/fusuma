#!/usr/bin/env nu
# Explicit opt-in Linux CI smoke on a private Sway/wlroots headless display.
# This exercises the actual showcase/window; it does not claim usable UI, IME,
# compositor-shell integration, accessibility or device acceptance.

const APP_ID = 'org.fusuma.Showcase'

# Pure IPC validation; fixture coverage cannot establish a real compositor run.
export def windows [node: record] {
    let children = (($node.nodes? | default []) ++ ($node.floating_nodes? | default []))
    let here = if ($node.app_id? | default '') == $APP_ID { [$node] } else { [] }
    $children | reduce --fold $here {|child, result| $result ++ (windows $child) }
}

export def observed-window [tree: record, expected_pid: int, width: int, height: int] {
    let found = (windows $tree)
    if ($found | length) != 1 { error make {msg: 'expected exactly one native showcase app_id'} }
    let win = ($found | first)
    if ($win.pid? | default 0) != $expected_pid or $expected_pid <= 0 { error make {msg: 'showcase PID mismatch'} }
    if ($win.id? | default 0) <= 0 { error make {msg: 'missing compositor container id'} }
    let rect = ($win.rect? | default {})
    if ($rect.width? | default 0) != $width or ($rect.height? | default 0) != $height {
        error make {msg: $'wrong observed showcase size, expected ($width)x($height)'}
    }
    {id: $win.id, pid: $win.pid, app_id: $win.app_id, width: $rect.width, height: $rect.height}
}

export def png-header [bytes: binary, width: int, height: int] {
    if ($bytes | length) < 33 or ($bytes | bytes at 0..7) != 0x[89 50 4e 47 0d 0a 1a 0a] or ($bytes | bytes at 12..15) != 0x[49 48 44 52] {
        error make {msg: 'invalid or empty PNG capture'}
    }
    let actual_width = ($bytes | bytes at 16..19 | into int --endian big)
    let actual_height = ($bytes | bytes at 20..23 | into int --endian big)
    if $actual_width != $width or $actual_height != $height { error make {msg: 'capture dimensions do not match output'} }
}

def checked [program: string, ...args: string] {
    let result = (do { run-external $program ...$args } | complete)
    if $result.exit_code != 0 { error make {msg: $'($program) exited ($result.exit_code): ($result.stderr)'} }
    $result.stdout
}

def ipc [socket: string, kind: string] {
    checked swaymsg '-s' $socket '-r' '-t' $kind | from json
}

def command [socket: string, text: string] {
    let result = (checked swaymsg '-s' $socket '-r' $text | from json)
    if ($result | is-empty) or not ($result | all {|r| $r.success? == true }) {
        error make {msg: $'Sway rejected command: ($text)'}
    }
}

def wait-for [description: string, probe: closure] {
    for _ in 0..<100 {
        let result = (try { do $probe } catch { null })
        if $result != null { return $result }
        sleep 100ms
    }
    error make {msg: $'timed out waiting for ($description)'}
}

def socket-file [runtime: string, prefix: string] {
    let paths = (ls -a $runtime | where {|entry| ($entry.name | path basename | str starts-with $prefix) and $entry.type == 'socket' })
    if ($paths | length) != 1 { error make {msg: $'expected one ($prefix) socket'} }
    ($paths | first).name
}

def read-pid [node: record, binary: string] {
    let candidates = (windows $node)
    if ($candidates | length) != 1 { error make {msg: 'showcase not unique'} }
    let pid = (($candidates | first).pid? | default 0)
    if $pid <= 0 { error make {msg: 'showcase pid missing'} }
    let actual = (checked readlink '-f' $'/proc/($pid)/exe' | str trim)
    if $actual != $binary { error make {msg: 'showcase executable mismatch'} }
    $pid
}

def verify-output [outputs: list, width: int, height: int] {
    let out = ($outputs | where name == 'HEADLESS-1')
    if ($out | length) != 1 { error make {msg: 'HEADLESS-1 not unique'} }
    let item = ($out | first)
    if ($item.active? != true) or ($item.rect.width? != $width) or ($item.rect.height? != $height) {
        error make {msg: 'Sway output geometry mismatch'}
    }
}

# Caller supplies an already-built native Linux binary and a NEW artifact folder.
# No package installation, privilege elevation or package build is performed.
def 'main run' [--binary: string, --output: string, --key-probe] {
    if $nu.os-info.name != 'linux' { error make {msg: 'Linux host required'} }
    if ($binary | is-empty) or ($output | is-empty) { error make {msg: '--binary and --output required'} }
    let binary = (checked readlink '-f' $binary | str trim)
    if not ($binary | path exists) or ($binary | path type) != 'file' { error make {msg: 'binary must be a regular file'} }
    if ($output | path exists) { error make {msg: 'artifact directory must not already exist'} }
    mkdir $output
    let out = ($output | path expand)
    let runtime = (checked mktemp '-d' | str trim)
    checked chmod '700' $runtime | ignore
    let conf = ($runtime | path join sway.conf)
    "output HEADLESS-1 mode 390x844\nseat seat0 fallback true\n" | save $conf
    let compositor = (job spawn {
        with-env {XDG_RUNTIME_DIR: $runtime, WLR_BACKENDS: headless, WLR_LIBINPUT_NO_DEVICES: '1', WLR_RENDERER: pixman} {
            ^sway --config $conf out+err> ($out | path join sway.log)
        }
    })
    mut app = -1
    mut socket = ''
    let outcome = (try {
        let sc = (wait-for 'Sway IPC socket' {|| socket-file $runtime 'sway-ipc.' })
        $socket = $sc
        let display = (wait-for 'Wayland socket' {|| socket-file $runtime 'wayland-' })
        wait-for 'initial output' {|| verify-output (ipc $sc 'get_outputs') 390 844; true } | ignore
        $app = (job spawn {
            with-env {XDG_RUNTIME_DIR: $runtime, WAYLAND_DISPLAY: ($display | path basename), WINIT_UNIX_BACKEND: wayland} {
                ^$binary out+err> ($out | path join showcase.log)
            }
        })
        let pid = (wait-for 'native showcase window' {|| read-pid (ipc $sc 'get_tree') $binary })
        let con = ((windows (ipc $sc 'get_tree') | first).id)
        command $sc $'[con_id=($con)] fullscreen enable'
        let portrait = (wait-for 'portrait fullscreen window' {|| observed-window (ipc $sc 'get_tree') $pid 390 844 })
        with-env {XDG_RUNTIME_DIR: $runtime, WAYLAND_DISPLAY: ($display | path basename)} {
            checked grim '-o' 'HEADLESS-1' ($out | path join portrait.png) | ignore
        }
        png-header (open --raw ($out | path join portrait.png)) 390 844
        if $key_probe {
            command $sc $'[con_id=($con)] focus'
            wait-for 'showcase keyboard focus' {||
                let selected = (windows (ipc $sc 'get_tree') | first)
                if $selected.id != $con or $selected.pid != $pid or $selected.focused? != true { error make {msg: 'showcase window not focused'} }
                true
            } | ignore
            with-env {XDG_RUNTIME_DIR: $runtime, WAYLAND_DISPLAY: ($display | path basename)} {
                checked wtype '-k' 'Down' | ignore
            }
        }
        command $sc 'output HEADLESS-1 mode 844x390'
        wait-for 'landscape output' {|| verify-output (ipc $sc 'get_outputs') 844 390; true } | ignore
        let landscape = (wait-for 'landscape fullscreen window' {|| observed-window (ipc $sc 'get_tree') $pid 844 390 })
        with-env {XDG_RUNTIME_DIR: $runtime, WAYLAND_DISPLAY: ($display | path basename)} {
            checked grim '-o' 'HEADLESS-1' ($out | path join landscape.png) | ignore
        }
        png-header (open --raw ($out | path join landscape.png)) 844 390
        {scope: 'headless-sway-window-geometry-only', binary: $binary, compositor: (checked sway '--version' | str trim), portrait: $portrait, landscape: $landscape, key_injection_command_succeeded: $key_probe, input_verified: false, ime_verified: false, shell_verified: false, pixels_visually_inspected: false} | to json | save ($out | path join result.json)
        {ok: true}
    } catch {|err| {ok: false, error: $err.msg} })
    if $socket != '' { try { command $socket 'exit' } catch { } }
    if $app != -1 { try { job kill $app } catch { } }
    try { job kill $compositor } catch { }
    rm -rf $runtime
    if not $outcome.ok { error make {msg: $'headless Sway failed: ($outcome.error); logs in ($out)'} }
    print $'headless Sway geometry smoke passed; captures and result in ($out). No input behavior, shell or IME acceptance is claimed.'
}

def main [] { help main }
