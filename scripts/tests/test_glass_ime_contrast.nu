#!/usr/bin/env nu
# Dark Glass selected IME composition: primary ink on the raised selection.
use std/assert
use runner.nu *

def rgb [hex: string]: nothing -> list<int> {
    let c = ($hex | str replace '#' '')
    [0 2 4] | each {|i|
        let end = ($i + 2)
        let h = ($c | str substring $i..<$end)
        $'0x($h)' | into int
    }
}

# WCAG relative luminance of an opaque sRGB colour, with no rounding of the ratio.
def luminance [channels: list<int>]: nothing -> float {
    let linear = ($channels | each {|v|
        let v = ($v / 255.0)
        if $v <= 0.04045 { $v / 12.92 } else { (($v + 0.055) / 1.055) ** 2.4 }
    })
    0.2126 * $linear.0 + 0.7152 * $linear.1 + 0.0722 * $linear.2
}

def contrast-rgb [fg: list<int>, bg: list<int>]: nothing -> float {
    let a = (luminance $fg)
    let b = (luminance $bg)
    (([$a $b] | math max) + 0.05) / (([$a $b] | math min) + 0.05)
}

def contrast [fg: string, bg: string]: nothing -> float {
    contrast-rgb (rgb $fg) (rgb $bg)
}

# Glass selected rows use primary at alpha 70; blend over a known opaque surface.
def over [fg: list<int>, bg: list<int>, alpha: int]: nothing -> list<int> {
    0..2 | each {|i| (($fg | get $i) * $alpha + ($bg | get $i) * (255 - $alpha) + 127) // 255 }
}

def "test glass IME: luminance and regression witness" [] {
    assert ((contrast '#000000' '#ffffff') > 20.999)
    assert ((contrast '#8080ff' '#2c2866') < 4.5)
    assert ((contrast '#8c8cff' '#2c2866') >= 4.5)
}

def "test glass IME: palette selected text and primary button contrast" [] {
    let c = (open design/palettes/glass/glass.tokens.json | get color)
    let fg = ($c.primary | get '$value')
    for bg in [background surface surface-raised] {
        assert ((contrast $fg ($c | get $bg | get '$value')) >= 4.5)
    }
    for bg in [primary primary-hover primary-active] {
        assert ((contrast ($c.on-primary | get '$value') ($c | get $bg | get '$value')) >= 4.5)
    }
    # The same accent supplies translucent selected-row/tab fill. Check three
    # explicit opaque surfaces, not arbitrary photographs or a frosted backdrop.
    let text = (rgb ($c.text | get '$value'))
    for bg in [background surface surface-raised] {
        let mixed = (over (rgb $fg) (rgb ($c | get $bg | get '$value')) 70)
        assert ((contrast-rgb $text $mixed) >= 4.5)
    }
}

def main [] { run-tests }
