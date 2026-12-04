use std/assert
use ../icon.nu [iconset ICO_SIZES]

let set = (iconset)
assert equal ($set | length) 10
assert equal ($set | first) {name: "icon_16x16.png", px: 16}
assert ($set | any {|i| $i.name == "icon_512x512@2x.png" and $i.px == 1024 })
assert equal ($set | get name | uniq | length) 10
assert equal ($ICO_SIZES | last) 256
