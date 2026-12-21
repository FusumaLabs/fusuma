# Independent mathematical check of the four original PNG texels, not Sumie's code.
let em = 3200.0 / 121.0
let s = $em / 16.0
let pixels = [
    [[255 0 0 255] [0 255 0 128]]
    [[0 0 255 0] [0 0 255 255]]
]
for case in [
    {name: CBDT, x: 0.0, y: (0.0 - 2.0 * $s), left: 0, top: -4}
    {name: sbix, x: (0.1 * $em), y: (0.0 - 0.25 * $em - 2.0 * $s), left: 2, top: -10}
] {
    mut alpha = []
    mut colors = []
    for y in 0..3 {
        for x in 0..3 {
            let fx = (($case.left + $x + 0.5 - $case.x) / $s) - 0.5
            let fy = (($case.top + $y + 0.5 - $case.y) / $s) - 0.5
            let ix = ($fx | math floor | into int)
            let iy = ($fy | math floor | into int)
            let tx = $fx - $ix
            let ty = $fy - $iy
            let samples = [
                {x: 0, y: 0, w: ((1.0 - $tx) * (1.0 - $ty))}
                {x: 1, y: 0, w: ($tx * (1.0 - $ty))}
                {x: 0, y: 1, w: ((1.0 - $tx) * $ty)}
                {x: 1, y: 1, w: ($tx * $ty)}
            ]
            mut r = 0.0; mut g = 0.0; mut b = 0.0; mut a = 0.0
            for sample in $samples {
                let xx = $ix + $sample.x
                let yy = $iy + $sample.y
                if $xx >= 0 and $xx < 2 and $yy >= 0 and $yy < 2 {
                    let p = ($pixels | get $yy | get $xx)
                    let pa = ($p | get 3) * $sample.w
                    $a = $a + $pa
                    $r = $r + ($p | get 0) * $pa
                    $g = $g + ($p | get 1) * $pa
                    $b = $b + ($p | get 2) * $pa
                }
            }
            $alpha = ($alpha | append ($a | math round | into int))
            $colors = ($colors | append [(if $a > 0.0 { [($r / $a | math round | into int), ($g / $a | math round | into int), ($b / $a | math round | into int)] } else { [0 0 0] })])
        }
    }
    print $'($case.name) alpha=($alpha | to nuon)'
    print $'($case.name) colors=($colors | to nuon)'
}
