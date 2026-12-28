"""Check each LCD message against the bytes in the assembled BX."""
import re

import build


def verify():
    rows = []
    assemble = build.assemble

    def trace(source, buffer, labels, scope, refs):
        for line in source.splitlines():
            start = len(buffer)
            assemble(line, buffer, labels, scope, refs)
            if line.strip().startswith(('.msg "', '.lcd "')):
                row = line.split('"')[1].encode('ascii')
                if line.strip().startswith('.lcd '):
                    row = re.sub(rb'  +', lambda m: bytes([128 + m.end()]), row)
                rows.append((row, start, len(buffer)))

    labels = {}
    build.assemble = trace
    try:
        rom = build.image(symbols=labels)
    finally:
        build.assemble = assemble
    assert rom == (build.ROOT / 'dist/GTDVI.BX').read_bytes(), "Rebuild the BX first"
    index = labels['CRT_LCD_OFFSETS']
    base = labels['CRT_LCD_WORDS']
    long_base = labels['CRT_LCD_LONG']
    first_long = sum(len(w) <= 5 for w in build.LCD_PHRASES)
    assert long_base == base + sum(map(len, build.LCD_PHRASES[:first_long]))
    used = set()
    for row, start, end in rows:
        plain = bytearray()
        for byte in rom[start:end]:
            if byte <= 168:
                plain.append(byte)
                continue
            used.add(byte)
            j = 255 - byte
            assert j < len(build.LCD_PHRASES)
            if j < first_long:
                p = base + sum(map(len, build.LCD_PHRASES[:j]))
            else:
                p = long_base + rom[index + j - first_long]
            while True:
                plain.append(rom[p] & 127)
                if rom[p] & 128:
                    break
                p += 1
        assert plain == row, (row, plain)
    print(f"Verified {len(rows)} LCD messages using {len(used)} phrase codes")


if __name__ == "__main__":
    verify()
