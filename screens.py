"""Pinned upstream inputs and a small independent reference for these files."""
import hashlib
from pathlib import Path
import re
import subprocess
import sys
import unicodedata
from urllib.parse import quote

BBS = "https://raw.githubusercontent.com/NuSkooler/enigma-bbs/fe221bc31420049595a3fd17ad78f98cb32314da/art/general/"
ART = "https://raw.githubusercontent.com/PhMajerus/ANSI-art/4a071ceb23048ff67403574a0f18649e8f13778e/"
FILES = {
    "WELCOME1.ANS": "0d8c5c9261e2ffafc96cd384ed84fe49af4560f5abe911fe6ae0bec5957e5710",
    "WELCOME2.ANS": "53cc10745e514df06ea2b21ab2ebcba185cd11faefc81773eb32b3f90d38360a",
    "NEWUSER1.ANS": "769a2223cfebc79c9667f9e1f2ca484819feb1bcf7716d90852b2fd3ff6e1792",
    "PRELOGAD.ANS": "0780f4d19c1c113ca5c375086edbdf96042ea637df5f60ab2163ab3a5e81cb16",
    "MS-DOS boot.ans": "5dbae5fba9a7d530aa044180d160b4d9ddd23c1f833a42edc39aab24399c874b",
    "Apple II (80x25).ans": "2fbde8507bebadc3c29cfb66f0db7ed607201963c6156880d18e096bace0c566",
    "Commodore 64 (80x25).ans": "b5453df7a3c575e83c7f046e3747fd027a4bfddbc952385bf8108e340b9053ca",
    "IBM PC (80x25).ans": "0e770f2500c38926c04838cc3a0ea2db67e59b1e33b473393a3d462d7d25e426",
    "Apple Macintosh.ans": "550d610aa6101da6bf53b15994d6465797bcb26974a5d2471b7e03d6c67f287a",
}

# Expected codes ordered by CP437 input, independent of the linked ROM.
CP437 = bytes.fromhex("""
a2 b8 bb c0 b6 a1 61 a2 c1 c6 bd c7 c2 69 b1 41
d7 61 41 c3 b7 6f c4 bc 79 b2 b3 b4 a3 b0 50 bf
c8 c9 ca cb cd 4e 61 6f 3f 3f 3f ae ac 21 3c 3e
8c ff 8c f5 f9 f9 f9 f2 f2 f9 f5 f2 f7 f7 f7 f2
f6 f8 f3 f4 f1 fa f4 f4 f6 f0 f8 f3 f4 f1 fa f8
f8 f3 f3 f6 f6 f0 f0 fa fa f7 f0 ef e8 e9 ea e7
61 b9 72 70 8b 73 a5 74 4f 4f 91 64 38 6f 45 6e
3d 8d 3e 3c 89 89 2f 8c a6 2e 2e 89 6e 32 85 20
""")
assert len(CP437) == 128


def check_joins(font):
    """Verify every single, double and mixed join against the actual DVI font."""
    for code in range(0xb3, 0xdb):
        name = unicodedata.name(bytes([code]).decode("cp437"))
        offset = CP437[code - 128] * 8
        rows = font[offset:offset + 8]
        edges = [bool(rows[0]), bool(rows[7]),
                 any(v & 128 for v in rows), any(v & 1 for v in rows)]
        expected = [side in name or axis in name for side, axis in
                    (("UP", "VERTICAL"), ("DOWN", "VERTICAL"),
                     ("LEFT", "HORIZONTAL"), ("RIGHT", "HORIZONTAL"))]
        if edges != expected:
            raise ValueError(f"Wrong DVI joins for {name}")


def reference(data):
    cells = bytearray(b" " * 2000)
    attrs = bytearray([1] * 2000)
    row = col = pos = 0
    bold = dark = paper = reverse = False
    while pos < len(data):
        byte = data[pos]
        pos += 1
        if byte == 27:
            # Hyperlink metadata occupies no cells.
            if data[pos:pos+1] == b"]":
                pos = data.index(7, pos) + 1
                continue
            seq = re.match(rb"\[([;0-9]*)([mC])", data[pos:])
            if not seq:
                raise ValueError(data[pos:pos+16])
            pos += seq.end()
            args = [int(x or 0) for x in seq[1].split(b";")]
            if seq[2] == b"C":
                col = min(79, min(col, 79) + (args[0] or 1))
                continue
            for n in args:
                if n == 0:
                    bold = dark = paper = reverse = False
                elif n in (1, 22):
                    bold = n == 1
                elif n in (7, 27):
                    reverse = n == 7
                elif 30 <= n <= 37 or n == 39 or 90 <= n <= 97:
                    dark = n in (30, 31, 34, 35, 90)
                elif 40 <= n <= 47 or n == 49 or 100 <= n <= 107:
                    paper = n not in (40, 49)
                elif n not in (4, 5, 6, 24, 25):
                    raise ValueError(n)
        elif byte == 13:
            col = 0
        elif byte == 10:
            row += 1
        else:
            assert byte >= 32 and byte != 127
            if col == 80:
                col = 0
                row += 1
            assert row < 25
            index = 80 * row + col
            cells[index] = byte if byte < 128 else CP437[byte - 128]
            block = 0xb0 <= byte <= 0xb2 or 0xdb <= byte <= 0xdf
            inverse = bool(reverse or paper or (dark and not bold and not block)) ^ (byte == 0xb2)
            attrs[index] = 3 if inverse else 1
            col += 1
    assert row < 25
    return cells + attrs + f"\x1b[{row+1};{min(80,col+1)}R".encode()


def prepare(folder, work=None):
    for name, digest in FILES.items():
        path = folder / name
        bbs = name.endswith(".ANS")
        if work is None and not path.exists():
            url = (BBS if bbs else ART) + quote(name)
            data = subprocess.check_output(["curl", "-fsSL", url])
        else:
            data = path.read_bytes()
        if hashlib.sha256(data).hexdigest() != digest:
            raise ValueError(f"Unexpected content for {name}")
        if work is None:
            if not path.exists():
                path.write_bytes(data)
            continue
        data = data.split(b"\x1a", 1)[0]
        if bbs:
            data = data.replace(b"\r\n", b"\n").replace(b"\n", b"\r\n")
        (work / name).write_bytes(data + b"\x1b[6n")
        (work / (name + ".expected")).write_bytes(reference(data))
    if work:
        (work / "screens.txt").write_text("\n".join(FILES))


def export_frames(source, target):
    """Encode the emulator's native 320 or 640 by 200 pixels with dark paper."""
    import struct
    import zlib

    def chunk(tag, data):
        return (struct.pack(">I", len(data)) + tag + data
                + struct.pack(">I", zlib.crc32(tag + data)))

    target.mkdir(parents=True, exist_ok=True)
    for path in source.iterdir():
        pixels = path.read_bytes()
        assert len(pixels) in (320 * 200, 640 * 200)
        width = len(pixels) // 200
        header = struct.pack(">IIBBBBB", width, 200, 8, 0, 0, 0, 0)
        scanlines = b"".join(b"\0" + bytes(255 if x == 0 else 0 for x in pixels[i:i+width])
                             for i in range(0, len(pixels), width))
        (target / (path.name + ".png")).write_bytes(
            b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header)
            + chunk(b"IDAT", zlib.compress(scanlines)) + chunk(b"IEND", b""))


if __name__ == "__main__":
    target = Path(sys.argv[1])
    target.mkdir(parents=True, exist_ok=True)
    prepare(target)
