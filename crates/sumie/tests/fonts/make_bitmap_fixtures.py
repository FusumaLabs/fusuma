#!/usr/bin/env python3
"""Recreate bitmap_sbix.ttf and bitmap_cbdt.ttf from the adjacent Apache-2.0 colr_1.ttf.

Uses only the Python standard library. The source glyph is U+F0100 (glyph 8); its original
COLR/CPAL tables are removed so the embedded bitmap is the only color representation.
"""
import pathlib
import struct
import zlib

root = pathlib.Path(__file__).resolve().parent
original = (root / "colr_1.ttf").read_bytes()
num_tables = struct.unpack_from(">H", original, 4)[0]
tables = {}
color_tables = {}
for i in range(num_tables):
    tag, _, offset, length = struct.unpack_from(">4sIII", original, 12 + 16 * i)
    dest = color_tables if tag in (b"COLR", b"CPAL") else tables
    dest[tag] = original[offset : offset + length]


def chunk(tag, data):
    return (struct.pack(">I", len(data)) + tag + data
            + struct.pack(">I", zlib.crc32(tag + data)))


# A 2x2 RGBA image: opaque red, half-green, transparent blue, opaque blue.
rows = bytes([0, 255, 0, 0, 255, 0, 255, 0, 128,
              0, 0, 0, 255, 0, 0, 0, 255, 255])
image = (b"\x89PNG\r\n\x1a\n"
         + chunk(b"IHDR", struct.pack(">IIBBBBB", 2, 2, 8, 6, 0, 0, 0))
         + chunk(b"IDAT", zlib.compress(rows, 9)) + chunk(b"IEND", b""))
num_glyphs = struct.unpack_from(">H", tables[b"maxp"], 4)[0]
payload = struct.pack(">hh4s", 0, 0, b"png ") + image
def sbix_strike(ppem, glyph_payload):
    start = 4 + 4 * (num_glyphs + 1)
    offsets = [start if i <= 8 else start + len(glyph_payload) for i in range(num_glyphs + 1)]
    return (struct.pack(">HH", ppem, 72)
            + b"".join(struct.pack(">I", value) for value in offsets) + glyph_payload)


strike = sbix_strike(16, payload)
sbix = struct.pack(">HHII", 1, 0, 1, 12) + strike
# Nearest strike is malformed, while a larger one is usable. The test asks
# at 16 ppem and must recover to the 32 ppem image, not the glyph outline.
invalid_payload = payload[:8] + bytes([0]) + payload[9:]
invalid_strike = sbix_strike(16, invalid_payload)
valid_strike = sbix_strike(32, payload)
sbix_fallback = (struct.pack(">HHIII", 1, 0, 2, 16, 16 + len(invalid_strike))
                 + invalid_strike + valid_strike)

# CBDT format 17 contains small metrics, PNG length and data. A single
# CBLC format-1 index subtable maps glyph 8 to its data in that strike.
data = bytes([2, 2, 0, 2, 3]) + struct.pack(">I", len(image)) + image
cbdt = struct.pack(">HH", 3, 0) + data
size = (struct.pack(">IIII", 56, 24, 1, 0) + bytes(24)
        + struct.pack(">HHBBBb", 8, 8, 16, 16, 32, 1))
assert len(size) == 48
cblc = (struct.pack(">HHI", 3, 0, 1) + size + struct.pack(">HHI", 8, 8, 8)
        + struct.pack(">HHIII", 1, 17, 4, 0, len(data)))


def font(extra):
    all_tables = tables | extra
    tags = sorted(all_tables)
    count = len(tags)
    power = 1 << (count.bit_length() - 1)
    header = struct.pack(">IHHHH", 0x00010000, count, power * 16,
                         power.bit_length() - 1, count * 16 - power * 16)
    records, body = [], bytearray()
    offset = 12 + 16 * count
    for tag in tags:
        data = bytearray(all_tables[tag])
        if tag == b"head":
            data[8:12] = bytes(4)
        padded = data + bytes(-len(data) % 4)
        checksum = sum(struct.unpack(">" + str(len(padded) // 4) + "I", padded)) & 0xFFFFFFFF
        records.append(struct.pack(">4sIII", tag, checksum, offset, len(data)))
        body.extend(padded)
        offset += len(padded)
    result = bytearray(header + b"".join(records) + body)
    head = tags.index(b"head")
    head_offset = struct.unpack_from(">I", result, 12 + head * 16 + 8)[0]
    checksum = sum(struct.unpack(">" + str(len(result) // 4) + "I", result)) & 0xFFFFFFFF
    struct.pack_into(">I", result, head_offset + 8, (0xB1B0AFBA - checksum) & 0xFFFFFFFF)
    return result


(root / "bitmap_sbix.ttf").write_bytes(font({b"sbix": sbix}))
(root / "fallback_sbix.ttf").write_bytes(font({b"sbix": sbix_fallback}))
(root / "bitmap_cbdt.ttf").write_bytes(font({b"CBLC": cblc, b"CBDT": cbdt}))
# Paired fonts retain both COLR and a PNG strike for the same glyph. They test
# precedence, not whether the selected bitmap matches the COLR image.
(root / "hybrid_sbix.ttf").write_bytes(font(color_tables | {b"sbix": sbix}))
(root / "hybrid_cbdt.ttf").write_bytes(font(color_tables | {b"CBLC": cblc, b"CBDT": cbdt}))
