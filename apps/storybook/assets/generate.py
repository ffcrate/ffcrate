"""Create the original Storybook artwork and the tiny display font using Python's standard library."""
from math import hypot, sin
from pathlib import Path
from struct import pack, pack_into, unpack
from zlib import compress, crc32

ROOT = Path(__file__).resolve().parent


def png_chunk(kind, data):
    return pack(">I", len(data)) + kind + data + pack(">I", crc32(kind + data))


def artwork():
    width, height = 704, 380
    pixels = bytearray()
    for y in range(height):
        pixels.append(0)
        for x in range(width):
            fx, fy = x / width, y / height
            shine = max(0, 1 - hypot((fx - 0.74) * 1.25, (fy - 0.56) * 1.1))
            base = [16 + 22 * shine, 22 + 19 * shine, 38 + 36 * shine]
            phase = (x + y * 0.42) % 52
            if phase < 1 and (x + y * 2) % 31 < 17:
                base = [c + 12 for c in base]
            for center_x, center_y, radius, color, angle in [
                (438, 198, 139, (247, 126, 88), 0.19),
                (438, 198, 100, (243, 180, 117), 0.18),
                (510, 226, 93, (118, 222, 196), 0.16),
                (352, 163, 72, (121, 141, 239), 0.14),
            ]:
                radius_at_pixel = hypot(x - center_x, (y - center_y) * 1.24)
                band = abs(radius_at_pixel - radius)
                if band < 10:
                    light = (10 - band) / 10 * (0.80 + 0.20 * sin((x - y) * angle / 10))
                    base = [before * (1 - light) + target * light for before, target in zip(base, color)]
            if (x % 46 < 2 and y % 44 < 2) or (112 < x < 177 and abs(y - 95 - (x - 112) * 0.7) < 1):
                base = [min(255, c + 23) for c in base]
            grain = ((x * 127 + y * 131 + x * y * 13) % 30) / 10.0 - 1.5
            pixels.extend(int(max(0, min(255, c + grain))) for c in base)
    header = pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)
    (ROOT / "press.png").write_bytes(b"\x89PNG\r\n\x1a\n" + png_chunk(b"IHDR", header)
        + png_chunk(b"IDAT", compress(pixels, 8)) + png_chunk(b"IEND", b""))


GLYPHS = {
    "F": ["11111","10000","10000","11110","10000","10000","10000"],
    "G": ["01111","10000","10000","10111","10001","10001","01110"],
    "U": ["10001","10001","10001","10001","10001","10001","01110"],
    "I": ["11111","00100","00100","00100","00100","00100","11111"],
    "0": ["01110","10001","10011","10101","11001","10001","01110"],
    "1": ["00100","01100","00100","00100","00100","00100","01110"],
    "2": ["01110","10001","00001","00110","01000","10000","11111"],
    "3": ["11110","00001","00001","01110","00001","00001","11110"],
    "4": ["00010","00110","01010","10010","11111","00010","00010"],
    "5": ["11111","10000","10000","11110","00001","00001","11110"],
    "6": ["01110","10000","10000","11110","10001","10001","01110"],
    "7": ["11111","00001","00010","00100","01000","01000","01000"],
    "8": ["01110","10001","10001","01110","10001","10001","01110"],
    "9": ["01110","10001","10001","01111","00001","00001","01110"],
}


def glyph(rows):
    points = []
    ends = []
    for row, pixels in enumerate(rows):
        for column, pixel in enumerate(pixels):
            if pixel == "1":
                x, y = column * 107 + 15, (6 - row) * 100
                points.extend([(x, y), (x, y + 88), (x + 93, y + 88), (x + 93, y)])
                ends.append(len(points) - 1)
    if not points:
        return b""
    result = pack(">hhhhh", len(ends), min(p[0] for p in points), min(p[1] for p in points),
        max(p[0] for p in points), max(p[1] for p in points))
    result += b"".join(pack(">H", end) for end in ends) + b"\x00\x00" + b"\x01" * len(points)
    for dimension in (0, 1):
        last = 0
        for point in points:
            result += pack(">h", point[dimension] - last)
            last = point[dimension]
    return result + b"\0" * (-len(result) % 4)


def checksum(data):
    padded = data + b"\0" * (-len(data) % 4)
    return sum(unpack(">" + "I" * (len(padded) // 4), padded)) & 0xffffffff


def search_fields(count, unit):
    power = 1 << (count.bit_length() - 1)
    return power * unit, power.bit_length() - 1, count * unit - power * unit


def font():
    chars = sorted([" ", *GLYPHS])
    outlines = [b""] + [glyph(GLYPHS.get(ch, [])) for ch in chars]
    locations = [0]
    for data in outlines:
        locations.append(locations[-1] + len(data))
    codes = [ord(ch) for ch in chars] + [0xffff]
    deltas = [(index + 1 - code) & 0xffff for index, code in enumerate(codes[:-1])] + [1]
    n = len(codes)
    subtable = pack(">7H", 4, 16 + 8 * n, 0, n * 2, *search_fields(n, 2))
    subtable += pack(">" + "H" * (4 * n + 1), *codes, 0, *codes, *deltas, *([0] * n))

    name = bytearray()
    names = bytearray()
    ids = [(1, "FFCrate Display"), (2, "Regular"), (4, "FFCrate Display"),
        (6, "FFCrateDisplay-Regular"), (5, "Version 1.0"), (3, "FFCrate Display 1.0")]
    for name_id, value in sorted(ids):
        data = value.encode("utf-16-be")
        name += pack(">6H", 3, 1, 0x409, name_id, len(data), len(names))
        names += data

    os2 = bytearray(78)
    pack_into(">HhHHH", os2, 0, 0, 610, 400, 5, 0)
    pack_into(">I", os2, 42, 1)
    os2[58:62] = b"FFCR"
    pack_into(">HHHhhhHH", os2, 62, 64, 32, max(codes[:-1]), 800, -200, 80, 800, 200)
    num_glyphs = len(outlines)
    tables = {
        b"cmap": pack(">HHHHIHHI", 0, 2, 0, 3, 20, 3, 1, 20) + subtable,
        b"glyf": b"".join(outlines),
        b"head": pack(">IIIIHHqqhhhhHHhhh", 0x10000, 0x10000, 0, 0x5f0f3cf5, 3, 1000,
            0, 0, 0, 0, 550, 700, 0, 8, 2, 1, 0),
        b"hhea": pack(">IhhhH11hH", 0x10000, 800, -200, 80, 610,
            0, 60, 548, 1, 0, 0, 0, 0, 0, 0, 0, num_glyphs),
        b"hmtx": pack(">Hh", 610, 0) + b"".join(pack(">Hh", 330 if char == " " else 610, 0 if char == " " else 15) for char in chars),
        b"loca": pack(">" + "I" * len(locations), *locations),
        b"maxp": pack(">IH13H", 0x10000, num_glyphs, 140, 35, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0),
        b"name": pack(">3H", 0, len(ids), 6 + len(name)) + name + names,
        b"OS/2": os2,
        b"post": pack(">Iihh5I", 0x30000, 0, -100, 40, 0, 0, 0, 0, 0),
    }
    index = pack(">I4H", 0x10000, len(tables), *search_fields(len(tables), 16))
    offset = len(index) + 16 * len(tables)
    payload = bytearray()
    head = 0
    for tag, table in sorted(tables.items()):
        index += pack(">4sIII", tag, checksum(table), offset, len(table))
        if tag == b"head":
            head = offset
        part = table + b"\0" * (-len(table) % 4)
        payload += part
        offset += len(part)
    result = bytearray(index) + payload
    pack_into(">I", result, head + 8, (0xb1b0afba - checksum(result)) & 0xffffffff)
    (ROOT / "ffcrate-display.ttf").write_bytes(result)


if __name__ == "__main__":
    artwork()
    font()
