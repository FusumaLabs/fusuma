#!/usr/bin/env nu
# Fusuma — the app icon (assets/icon)
# ──────────────────────────────────────────────────────────────────────────────
# One master, assets/icon/fusuma-icon.svg (two doors, one ball: a blueprint on the dark door, rendered on the cream one;
# the same file is the favicon of fusuma.org). This builds what the platforms ask for from it. Needs `resvg` and
# ImageMagick (`magick`); the .icns needs macOS (`iconutil`). Everything built is committed, so a build needs none of them.
#
#   nu scripts/icon.nu build
#
# Built: fusuma-icon-1024.png (store listings, the org avatar at 500), fusuma.ico (Windows), fusuma.icns (macOS bundles),
# icon-128.rgba (raw RGBA, what the desktop window takes with no image decoder).
# ──────────────────────────────────────────────────────────────────────────────

const DIR = path self ../assets/icon

# The sizes of a Windows .ico.
export const ICO_SIZES = [16 24 32 48 64 128 256]

# The files of a macOS .iconset: `icon_16x16.png`, `icon_16x16@2x.png` ... `icon_512x512@2x.png`, as {name, px}.
export def iconset []: nothing -> list<record<name: string, px: int>> {
    [16 32 128 256 512] | each {|s|
        [{name: $"icon_($s)x($s).png", px: $s} {name: $"icon_($s)x($s)@2x.png", px: ($s * 2)}]
    } | flatten
}

def svg [px: int, out: string] { ^resvg -w $px ($DIR | path join fusuma-icon.svg) $out }

def "main build" [] {
    svg 1024 ($DIR | path join fusuma-icon-1024.png)

    let tmp = (mktemp --directory -t fusuma-icon.XXXXXX)
    for s in $ICO_SIZES { svg $s ($tmp | path join $"($s).png") }
    ^magick ...($ICO_SIZES | each {|s| $tmp | path join $"($s).png" }) ($DIR | path join fusuma.ico)

    svg 128 ($tmp | path join 128.png)
    ^magick ($tmp | path join 128.png) -depth 8 $"rgba:($DIR | path join icon-128.rgba)"

    if (which iconutil | is-not-empty) {
        let set = ($tmp | path join fusuma.iconset)
        mkdir $set
        for i in (iconset) { svg $i.px ($set | path join $i.name) }
        ^iconutil -c icns $set -o ($DIR | path join fusuma.icns)
    } else {
        print -e "iconutil not found: fusuma.icns not rebuilt (macOS only)"
    }
    rm --recursive --force $tmp
    print $"built the icon files in ($DIR)"
}

def main [] { help main }
