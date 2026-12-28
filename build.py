"""Assemble GTDVI for the 8085. Output is a raw 32 KiB Option ROM."""
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parent
# Instructions used by the switcher and terminal. Operands use Intel syntax.
SIMPLE = {
    "RM": 0xf8, "RNC": 0xd0, "RET": 0xc9, "RZ": 0xc8, "RNZ": 0xc0, "DI": 0xf3, "EI": 0xfb,
    "PUSH H": 0xe5, "POP H": 0xe1, "PUSH B": 0xc5, "POP B": 0xc1,
    "PUSH D": 0xd5, "POP D": 0xd1, "INX H": 0x23, "INX D": 0x13,
    "XCHG": 0xeb, "DAD D": 0x19, "DCR C": 0x0d, "DAD SP": 0x39, "SPHL": 0xf9, "PCHL": 0xe9,
    "LDAX D": 0x1a, "CMP M": 0xbe, "DCR B": 0x05, "ORA A": 0xb7,
    "XRA A": 0xaf, "RST 4": 0xe7,
}
for dst, target in enumerate("BCDEHLMA"):
    for src, source in enumerate("BCDEHLMA"):
        if target != "M" or source != "M":
            SIMPLE[f"MOV {target},{source}"] = 0x40 + 8 * dst + src

BYTE = {"CPI": 0xfe, "ANI": 0xe6, "ORI": 0xf6, "OUT": 0xd3,
        "MVI C,": 0x0e, "MVI B,": 0x06, "MVI L,": 0x2e, "MVI A,": 0x3e}
WORD = {"CNC": 0xd4, "CZ": 0xcc, "CNZ": 0xc4, "JMP": 0xc3, "JPO": 0xe2, "JZ": 0xca, "JNZ": 0xc2, "CALL": 0xcd,
        "LXI H,": 0x21, "LXI D,": 0x11, "LDA": 0x3a, "STA": 0x32,
        "SHLD": 0x22}


SIMPLE.update({"DCX H": 0x2b, "RLC": 0x07, "RRC": 0x0f, "CMA": 0x2f, "ANA M": 0xa6, "ORA M": 0xb6, "STC": 0x37, "RC": 0xd8, "XTHL": 0xe3,
               "PUSH PSW": 0xf5, "POP PSW": 0xf1})
for i, register in enumerate("BCDEHLMA"):
    for opcode, base in (("ANA", 0xa0), ("ADD", 0x80), ("SUB", 0x90), ("CMP", 0xb8),
                         ("INR", 0x04), ("DCR", 0x05)):
        stride = 8 if opcode in ("INR", "DCR") else 1
        SIMPLE[f"{opcode} {register}"] = base + stride * i
    BYTE[f"MVI {register},"] = 0x06 + 8 * i
BYTE.update({"ADI": 0xc6, "SUI": 0xd6})
WORD.update({"JM": 0xfa, "JC": 0xda, "JNC": 0xd2, "LHLD": 0x2a})


SIMPLE.update({"STAX D": 0x12, "DAD B": 0x09, "DCX D": 0x1b,
               "ORA B": 0xb0, "SBB A": 0x9f, "SBB B": 0x98, "ORA E": 0xb3, "SBB H": 0x9c, "SBB D": 0x9a,
               "XRA D": 0xaa, "XRA E": 0xab, "XRA H": 0xac, "XRA L": 0xad, "ORA L": 0xb5, "DAD H": 0x29})
BYTE.update({"XRI": 0xee, "IN": 0xdb})
SIMPLE.update({"RAL": 0x17, "RAR": 0x1f, "ADC D": 0x8a})


SIMPLE.update({"DCX B": 0x0b, "INX B": 0x03, "ORA C": 0xb1})
WORD["LXI B,"] = 0x01
SIMPLE.update({"ADC B": 0x88, "ORA H": 0xb4})


# Model 100 8085 extensions. LHLX/SHLX access a word through DE.
# DSUB subtracts BC from HL. LDHI and LDSI put base + byte into DE.
SIMPLE.update(RIM=0x20, LHLX=0xed, SHLX=0xd9, DSUB=0x08)
BYTE.update(LDHI=0x28, LDSI=0x38)


# Only .msg and .lcd strings use this dictionary. Keep binary data, fixed
# slices, host bytes and switcher strings literal. A9..FF are above all
# LCD padding codes (80h + column) and complement to an index in 0..86.
LCD_PHRASES = (
    b'  ', b' b', b' c', b' d', b' f', b' n',
    b' s', b'00', b'0:', b'1:', b': ', b'CO',
    b'al', b'an', b'at', b'e ', b'ed', b'en',
    b'er', b'es', b'et', b'il', b'in', b'is',
    b'it', b'op', b'or', b'ow', b's ', b' re',
    b'...', b'.DO', b'DVI', b'F1 ', b'F2 ', b'F3 ',
    b'F4 ', b'F5 ', b'F6 ', b'F7 ', b'F8 ', b'New',
    b'RAM', b'ad ', b'age', b'ame', b'iew', b'ing',
    b'ive', b' off', b' or ', b' to ', b'DIAL', b'Echo',
    b'Esc ', b'File', b'Save', b'Send', b'lear', b'lose',
    b' Book', b' TEXT', b' and ', b' full', b'ASCII', b'Block',
    b'Check', b'MENU?', b'MODEM', b'Print', b'creen', b'elete',
    b'print', b'Cancel', b'Enter ', b'Receiv', b'nvalid', b'Discard',
    b'F8 Back', b'History', b' history', b'Transfer', b'topped. ', b'directory',
    b' unavailable', b'e.g. 0:SCREEN', b'Not enough RAM',
)
assert len(LCD_PHRASES) <= 87


def pack_message(row):
    """Use the shortest encoding for each suffix, preferring literal ties."""
    best = [b""] * (len(row) + 1)
    for i in reversed(range(len(row))):
        best[i] = row[i:i+1] + best[i+1]
        for index, phrase in enumerate(LCD_PHRASES):
            if row.startswith(phrase, i) and 1 + len(best[i+len(phrase)]) < len(best[i]):
                best[i] = bytes([255 - index]) + best[i+len(phrase)]
    return best[0]


def append_dictionary(code, labels, scope):
    # The first four groups have constant stride. LCD_WORD walks the
    # boundaries with byte subtraction. Only long phrases need offsets.
    lengths = list(map(len, LCD_PHRASES))
    assert lengths == sorted(lengths)
    for n in range(2, 6):
        labels[scope + f"LCD_N{n}"] = lengths.count(n)
    offsets = bytearray()
    words = bytearray()
    tail = sum(n for n in lengths if n <= 5)
    for word in LCD_PHRASES:
        assert len(word) >= 2 and all(32 <= c < 127 for c in word)
        if len(word) > 5:
            offsets.append(len(words) - tail)
        words.extend(word)
        words[-1] |= 128
    labels[scope + "LCD_OFFSETS"] = len(code)
    code.extend(offsets)
    labels[scope + "LCD_WORDS"] = len(code)
    labels[scope + "LCD_LONG"] = len(code) + tail
    code.extend(words)


def assemble(source, code, labels, scope, references):
    """Separate terminal symbols from the installer and switcher."""
    for line in source.splitlines():
        line = line.split(";", 1)[0].strip()
        if not line:
            continue
        if line.endswith(":"):
            name = scope + line[:-1]
            if name in labels:
                raise ValueError(f"Duplicate label {name}")
            labels[name] = len(code)
        elif line.startswith(".org "):
            gap = int(line[5:], 0) - len(code)
            if gap < 0:
                raise ValueError(f"ROM overlap at {line}")
            code.extend([255] * gap)
        elif line.startswith(".hex "):
            code.extend(bytes.fromhex(line[5:]))
        elif line.startswith(('.lcd "', '.msg "')):
            # A complete LCD line, starting in column 1. The high bit
            # marks a run of spaces ending at a one-based column.
            row = line[6:-1].encode("ascii")
            if not line.endswith('"') or len(row) > 40 or not all(32 <= b < 127 for b in row):
                raise ValueError(f"Invalid LCD row: {line}")
            if line.startswith(".lcd "):
                row = re.sub(b"  +", lambda m: bytes([128 + m.end()]), row)
            code.extend(pack_message(row))
        elif line.startswith('.text "'):
            code.extend(line[7:-1].encode("ascii"))
        elif line == ".version":
            version = (ROOT / "VERSION").read_text().strip()
            if not re.fullmatch(r"(?:0|[1-9][0-9]*)(?:\.(?:0|[1-9][0-9]*)){2}", version):
                raise ValueError("VERSION must contain MAJOR.MINOR.PATCH without leading zeros")
            code.extend(version.rjust(6).encode("ascii"))
        elif line.startswith(".BYTE "):
            code.extend(int(v, 0) for v in line[6:].split(","))
        elif line in SIMPLE:
            code.append(SIMPLE[line])
        else:
            if "," in line:
                op, value = line.split(",")
                op += ","
            else:
                op, value = line.split()
            if op == "RST":
                # Named, single-byte calls into the option ROM vector area.
                references.append((len(code), 0, scope, value))
                code.append(0)
                continue
            if op in BYTE:
                code.append(BYTE[op])
                width = 1
            else:
                if op != ".WORD":
                    code.append(WORD[op])
                width = 2
            references.append((len(code), width, scope, value))
            code.extend(bytes(width))


def image(*, report=False, symbols=None):
    code = bytearray()
    labels = {}
    references = []
    assemble((ROOT / "switch.asm").read_text(), code, labels, "", references)
    assemble((ROOT / "install.asm").read_text(), code, labels, "", references)
    assemble((ROOT / "startup.asm").read_text(), code, labels, "", references)
    assemble((ROOT / "launcher.asm").read_text(), code, labels, "", references)
    # Only the Disk BASIC terminal is linked. The LCD runs its control panel.
    source = "\n".join((ROOT / name).read_text()
                       for name in ("terminal.asm", "ansi.asm", "glyphs.asm", "pet.asm", "vt.asm", "editing.asm", "rendition.asm", "transfer.asm",
                                    "xmodem.asm", "publish.asm", "zmodem.asm"))
    scope, cols, rows = "CRT_", 80, 25
    # Stay below both BASIC and MENU stacks, including direct command frames.
    labels["DIRECT_TOP"] = 0xe000
    base = 0xfd00  # bridge and state in lower half of this page
    # During a terminal session, reuse the 320 bytes of the Model 100
    # alternate LCD buffer (FCC0..FDFF). MENU rebuilds its scratch on
    # return. The on-screen LCD panel uses the separate FE00..FF3F.
    ring_base = base + 128
    labels["SESSION_STACK"] = 256
    labels["DIRECT_LIMIT"] = labels["DIRECT_TOP"] - labels["SESSION_STACK"]
    # Only the first 30 bytes of the PF labels need saving.
    labels["B_CALL_SPACE"] = 208
    labels["B_FRAME_SPACE"] = labels["B_CALL_SPACE"] + 30
    assert labels["B_FRAME_SPACE"] < labels["SESSION_STACK"]
    constants = {"COLS": cols, "ROWS": rows, "COL_LIMIT": cols + 1,
                 "DVI_SHOW": ord("P"), "DVI_HIDE": ord("Q"),
                 "DVI_INVERSE": ord("p"), "DVI_NORMAL": ord("q"),
                 "ROW_LIMIT": rows + 1, "BASE": base, "MODE": base + 96,
                 "OLD_LABELS": base + 97, "BANNER_VISIBLE": base + 98,
                 "PARSER": base + 99, "UNSUPPORTED_CSI": base + 100,
                 "PRIVATE_CSI": base + 101, "PARAM_PTR": base + 102,
                 "PARAMS": base + 104, "SECOND_PARAM": base + 105,
                 "END_PARAMS": base + 111, "SAVED_CURSOR": base + 112,
                 "VT_ROWS": min(rows, 24), "VT_LIMIT": min(rows, 24) + 1,
                 "TABS": base + 76, "REGION_TOP": base + 86, "BOTTOM": base + 87,
                 "LEGACY": base + 88, "APP_KEYS": base + 89,
                 "WRAP": base + 90, "PENDING": base + 91,
                 "VT_Y": base + 92, "DESIGNATE": base + 93,
                 "NEWLINE": base + 94, "ORIGIN": base + 114,
                 "VIDEO": base + 115, "G0": base + 116, "G1": base + 117,
                 "SHIFT": base + 118, "SAVED_STATE": base + 119,
                 "SAVED_WRAP": base + 124}
    # Unused ALTLCD between the call gate and B_ACTIVE. The preference
    # and its staged copy are adjacent pairs for LHLD/SHLD.
    constants.update(ENC=base+52, WIDTH_PREF=base+53,
                     ENC_PICK=base+54, WIDTH_PICK=base+55, UTF_NEED=base+56, UTF_MID=base+57)
    # The first 64 bytes of ALTLCD precede the bridge, terminal state and output ring.
    # Files, Book and Save use 49 bytes without disturbing the live parser.
    x = 0xfcc0
    for offset, key in enumerate(("XDIR", "XCRC", "XBLOCK", "XTRY",
                                  "XCAN", "XSEEN", "XTYPE", "XNUM", "XINV", "XREJECT"), start=8):
        constants[key] = x + offset
    constants.update(XNAME=x, X_EXT=x+6, XDEVICE=x+18, XFIRST=x+19, XSP=x+20,
                     XPTR=x+22, XEND=x+24, XSLOT=x+26,
                     XPREV=x+28, XSTART=x+30, XNEXT=x+32)
    # Sector buffers are allocated above FBB6h only while the disk is in use.
    constants.update(D_PAGE=x+34, D_CLUSTER=x+35, D_INDEX=x+36,
                     D_FIRST=x+37, D_OFFSET=x+38, D_DIRSEC=x+39,
                     D_KIND=x+40, D_STATE=x+41, D_COUNT=x+42, D_COUNT_HI=x+43,
                     D_LENGTH=x+44, D_LINK=x+45, D_LINE=x+46, D_PHASE=x+47,
                     D_CMD=x+48)
    constants.update(X_COMMITTED=x+49, X_ENABLE=x+50, X_FLOW=x+51, X_LABELS=x+53)
    # Keep history out of the two PF slots borrowed by the protocols.
    constants.update(H_CAP=base+125, H_VIEW=base+126, H_MENU=base+127)
    constants.update(H_COUNT=x+54,H_HEAD=x+55,H_BACK=x+56,H_SIZE=x+57,
        H_VISIBLE=x+58,H_LABEL=x+59,H_SP=x+60,H_RING=x+62,
        H_WRITE=0xf7b3,H_READ=0xf7b5,H_ROW=0xf7b7,H_LIMIT=0xf7b8,
        H_CURSOR=0xf7c3,H_STYLE=0xf7c5,H_BUSY=0xf7c6,H_FIFO=0xf7c7,
        H_SLOT=0xf7d3,H_TARGET=0xf7d4,H_TMP=0xf7d5,H_END=0xf7d7,
        H_BAD=0xf7a7, H_COPY_ONLY=0xf7e0, H_SOFT=0xf7e1)
    # Modifier key edge after the F6 label NUL. G0/G1 are DEC font slots.
    constants["GRPH_EDGE"] = 0xf7e2
    constants.update(P_LOCAL=0xf7a8, P_TEXT=0xf7e3, P_CELL_POS=0xf7e5, P_MIRROR=0xf7e7)
    # Byte 9 and later in the F7 label slot are outside both visible widths.
    constants.update(LCD_OFFSET=0xf7f2, GLYPH=0xf7f3, COLOR=0xf7f4, SAVED_COLOR=0xf7f5,
                     SGR_GROUP=0xf7f6, SGR_PENDING=0xf7f7, CSI_EXTRA=0xf7f8,
                     EXT_KIND=base+95, RGB_MASK=0xf808)
    # Reuse completed CSI parameters while editing a row.
    constants.update(E_BUF=base+104,E_START=base+106,E_COUNT=base+107,
                     E_OP=base+108,E_ROW=0xf685)
    # F7 saves two label slots and borrows their first 30 bytes.
    constants.update(W_BASE=0xf789, W_AFTER=0xf7a7, W_LIMIT=0xf789,
        W_PROTO=0xf78b, W_SIZE=0xf78c, W_LAST=0xf78d, W_EXACT=0xf78e,
        W_SRC=0xf78f, W_END=0xf791, Y_PHASE=0xf793, Y_LEFT=0xf794,
        Y_HIGH=0xf796, BATCH_COUNT=0xf797, BATCH_ENTRY=0xf798, Y_TEMP=0xf79a,
        Y_TOP=0xf79c, Y_MID=0xf795, X_EXT2=x+7, BATCH_ACTIVE=0xf79e)
    # Kermit reuses inactive X/Y packet counters and length fields.
    # The batch queue, W_LIMIT, W_EXACT and BATCH_ACTIVE stay live.
    constants.update(K_RLEN=0xf78f, K_LIMIT=0xf7a4, K_QCTL=0xf791,
        K_BIN=0xf792, K_STATE=0xf794, K_EOL=0xf795, K_PAD=0xf796,
        K_PADC=0xf79a, K_REPLY=0xf79b, K_PREV=0xf79c, K_HIGH=0xf79d,
        K_TYPE=0xf79f, K_PAGES=0xf7a6, K_OUT=0xf7a0, K_EXTRA=0xf7a2, K_FMT=0xf7a3)
    # W_SIZE and K_RLEN are words during Kermit. XMODEM counters are idle.
    constants.update(K_CHUNKS=constants["XCAN"], K_SHORT=constants["XSEEN"])
    # Z uses the inactive X/Y replay and length fields, outside the queue.
    constants.update(Z_WIDE=0xf78c, Z_TX=0xf78d, Z_HIGH=0xf78f,
                     Z_HEAD=0xf7a4, Z_TAIL=0xf7a5, Z_MAX=0xf791, Z_NAME_COPY=0xf793)
    constants.update(ZD_COUNT=0xf805, ZD_TICKS=0xf806, ZD_ACCEPT=0xf807)
    # Byte 9 of F3/F4 is beyond both visible label widths. The session
    # clears it on entry and restores the full key table on F8.
    constants.update(PR_ON=0xf7b2, PR_CR=0xf7c2)
    constants.update(S_LEN=0xf803, S_CAP=0xf804)
    constants["P_ACTIVE"] = constants["P_TEXT"] + 1
    # After the NUL in PF3 and PF4. Reclaimed on return to MENU.
    constants.update(UI_PARENT=0xf7ad, B_SOURCE=0xf7ae, B_TOP=0xf7af,
                     B_POS=0xf7b0, B_COUNT=0xf7b1, B_AUTO=0xf7bd,
                     B_DEFAULT=0xf7be, B_RETURN=0xf7bf, B_MORE=0xf7c0,
                     B_SKIP=0xf7c1)
    # The Files exit path clears two runs of five bytes. XCAN and
    # XSEEN are initialized as a word when the shared frame is saved.
    for run in (("UI_PARENT", "B_SOURCE", "B_TOP", "B_POS", "B_COUNT"),
                ("B_AUTO", "B_DEFAULT", "B_RETURN", "B_MORE", "B_SKIP"),
                ("XCAN", "XSEEN")):
        assert all(constants[key] == constants[run[0]] + i for i, key in enumerate(run))
    # The byte between row edits and the file cache is saved by TEXT.
    constants.update(FLOW=constants["E_ROW"]+90, FLOW_PICK=constants["S_CAP"])
    # Files and Book share 20 eight-byte slots in BASIC's input line.
    # Leave the print column at F788h and the function keys untouched.
    constants["B_CACHE"] = 0xf6e0
    # B_CACHE is idle while Mode/Dial draws. Book cancels the redraw before using it.
    constants["PICK_MESSAGE"] = constants["B_CACHE"]
    assert constants["FLOW"] < constants["B_CACHE"] and constants["B_CACHE"] + 20 * 8 <= 0xf788
    assert constants["WIDTH_PICK"] == constants["ENC_PICK"] + 1
    # H_ACTIVE reads both flags in one instruction. INIT_VT initializes
    # pairs with word stores, low byte first.
    for low, high in (("H_VIEW", "H_MENU"), ("GLYPH", "COLOR"), ("LEGACY", "APP_KEYS"),
                      ("G0", "G1"), ("ORIGIN", "VIDEO")):
        assert constants[high] == constants[low] + 1
    # The file browser is idle while a Save filename or retry is open.
    constants["S_ASCII"] = constants["B_SKIP"]
    # No navigation during output. After completion S_LEN and S_CAP are free.
    constants.update(S_PAGE=constants["H_TARGET"], S_STATUS=constants["S_LEN"])
    # Book uses the transfer workspace only while browsing. Each
    # cached record is two pointers, two lengths, a mode and an encoding.
    constants.update(AB_NAME=x, AB_DEST=x+2, AB_NLEN=x+4,
                     AB_LEN=x+5, AB_MODE=x+6, AB_ENC=x+7, AB_PREFIX=x+8,
                     AB_PLEN=x+10, AB_PAGE=x+11, AB_SLOT=x+12,
                     AB_WARN=x+13, AB_FIRST=x+14)
    assert constants["AB_SLOT"] == constants["AB_PAGE"] + 1
    assert constants["AB_ENC"] == constants["AB_MODE"] + 1
    # Manage reuses idle protocol fields and a 29-byte context under XSP.
    stream_bytes = constants["D_CMD"] + 1 - constants["XPTR"]
    assert constants["XFIRST"] == constants["XDEVICE"] + 1
    constants.update(M_STATE_BYTES=stream_bytes, M_RESERVE=65536 - (stream_bytes + 2),
                     M_ACTION=constants["XCRC"], M_DEST=constants["XBLOCK"],
                     M_NAME=constants["W_SRC"], M_PTR=constants["Y_TEMP"],
                     M_END=constants["Y_TOP"], M_LOCAL=253)
    # TEXT owns the system ROM temporarily. Reuse inactive disk fields.
    constants.update(T_END=constants["D_INDEX"],
                     T_LENGTH=constants["D_OFFSET"], T_GET=constants["D_STATE"],
                     T_SNAPSHOT=160, T_IMAGE=928, T_RESERVE=65536 - 1408)
    constants["T_DATA"] = constants["T_IMAGE"] + 243 + 10
    for key, value in constants.items():
        if scope + key in labels:
            raise ValueError(f"Duplicate symbol {scope + key}")
        labels[scope + key] = value
    assemble(source, code, labels, scope, references)
    # Set bit seven of the index to address the upper half of the page.
    assert base & 255 == 0 and ring_base == base + 128
    assert constants["H_RING"] + 2 == base and ring_base + 128 == 0xfe00
    labels[scope + "Q_BUF"] = ring_base
    labels[scope + "Q_SIZE"] = 128
    # TX_POLL loads count and TX_NEXT together. DCR L steps from
    # count to head. DIRECT_CELL switches from H_CAP using only L.
    labels[scope + "B_ACTIVE"] = base + 61
    labels[scope + "Q_HEAD"] = base + 62
    labels[scope + "Q_COUNT"] = base + 63
    labels[scope + "Q_COUNT_LOW"] = (base + 63) & 255
    assert (base + 62) >> 8 == (base + 63) >> 8 == labels[scope + "H_CAP"] >> 8
    # One cursor reply, at most ESC [ rr ; cc R, plus a low-byte pointer.
    labels[scope + "TX_NEXT"] = base + 64
    labels[scope + "TX_BUFFER"] = base + 65
    labels[scope + "TX_PAGE"] = labels[scope + "TX_BUFFER"] >> 8
    assert labels[scope + "TX_PAGE"] == (base + 72) >> 8
    # Burst counter immediately after the reply buffer.
    labels[scope + "RX_BUDGET"] = base + 73
    assert labels[scope + "BRIDGE_END"] - labels[scope + "BRIDGE"] <= constants["ENC"] - base
    labels[scope + "P_POS"] = base + 74
    labels[scope + "P_COLUMN"] = labels[scope + "P_POS"] + 1
    labels[scope + "P_CELL_COLUMN"] = constants["P_CELL_POS"] + 1
    assemble((ROOT / "history.asm").read_text(), code, labels, scope, references)
    assemble((ROOT / "menu.asm").read_text(), code, labels, scope, references)
    assemble((ROOT / "panel.asm").read_text(), code, labels, scope, references)
    assemble((ROOT / "save.asm").read_text(), code, labels, scope, references)
    for module in ("printer.asm", "files.asm", "ascii.asm", "workspace.asm", "ymodem.asm", "kermit.asm", "detect.asm"):
        assemble((ROOT / module).read_text(), code, labels, scope, references)
    assemble((ROOT / "disk.asm").read_text(), code, labels, scope, references)
    assemble((ROOT / "book.asm").read_text(), code, labels, scope, references)
    assemble((ROOT / "browser.asm").read_text(), code, labels, scope, references)
    assemble((ROOT / "manage.asm").read_text(), code, labels, scope, references)
    assemble((ROOT / "text.asm").read_text(), code, labels, scope, references)
    append_dictionary(code, labels, scope)
    for part in ("ROLLBACK", "ENTRY", "RETURN", "KEY", "END"):
        labels[scope + "T_OFFSET_" + part] = labels[scope + "T_RAM_" + part] - labels[scope + "T_RAM_RESET"]
    labels[scope + "T_HOOK_SIZE"] = labels[scope + "T_RAM_ENTRY"] - labels[scope + "T_RAM_HOOK"]
    assert labels[scope + "T_OFFSET_END"] <= constants["T_SNAPSHOT"]
    spans = code[labels[scope + "T_RANGES"]:labels[scope + "T_RANGES_END"]]
    assert len(spans) % 3 == 1 and spans[-1] == 0
    # Reserve 128 bytes above the snapshot for our own calls before SPHL.
    assert constants["T_SNAPSHOT"] + sum(spans[::3]) <= constants["T_IMAGE"]
    assert constants["T_DATA"] + 128 <= 65536 - constants["T_RESERVE"]
    start = labels[scope + "BRIDGE"]
    labels[scope + "SIZE"] = labels[scope + "BRIDGE_END"] - start
    labels[scope + "GATE"] = base + labels[scope + "BRIDGE_GATE"] - start
    labels[scope + "CHAR_GATE"] = base + labels[scope + "BRIDGE_CHAR"] - start
    labels[scope + "CHAR_TARGET"] = labels[scope + "CHAR_GATE"] + 1
    labels[scope + "TARGET"] = base + labels[scope + "BRIDGE_CALL"] - start + 1
    labels.update(CFG_ENC=0xf707, CFG_MODE=0xf700, CFG_STAT=0xf701)
    # One MENU file, no HIMEM reservation. The label table ends immediately
    # before BASIC's saved function-key definitions, which must stay intact.
    base = labels["LAUNCH_BASE"] = 0xf680
    size = labels["LAUNCH_SIZE"] = labels["LAUNCH_END"] - labels["LAUNCH_DATA"]
    for name, address in list(labels.items()):
        if name.startswith("LAUNCH_") and labels["LAUNCH_DATA"] <= address < labels["LAUNCH_END"]:
            labels[name + "_RAM"] = base + address - labels["LAUNCH_DATA"]
    labels["REMOVE_SIZE"] = labels["LAUNCH_TITLE"] - labels["REMOVE_DISK"]
    labels["LAUNCH_LENGTH"] = size + 6
    labels["LAUNCH_TAIL"] = labels["LAUNCH_LENGTH"] - 256
    assert 0 < labels["LAUNCH_TAIL"] < 256
    assert labels["REMOVE_SIZE"] <= 255
    # The direct command must enter the handler five bytes before the
    # aligned restart target. The low byte of the existing jump stays E8.
    arm = str(labels["LAUNCH_ARM_RAM"]).encode("ascii")
    assert code[labels["LAUNCH_OFFLINE"]:labels["LAUNCH_DISK"]].startswith(b":\xb9" + arm + b":")
    assert labels["LAUNCH_COMMIT_RAM"] == 0xf6e8
    assert labels["LAUNCH_OPTIONS_RAM"] == 0xf789
    assert code[labels["LAUNCH_OPTIONS"] - 2:labels["LAUNCH_OPTIONS"]] == bytes(2)
    assert labels["DISK_TOP"] + 5 == labels["DISK_HOOKS"]
    assert labels["DISK_HOOKS"] + 96 == labels["LAUNCH_END"]
    assert base + size <= 0xf809
    marker = code[labels["LAUNCH_MARKER"]:labels["LAUNCH_MARKER"] + 8]
    assert marker == b"GTDVIROM" == code[labels["LAUNCH_ID"]:labels["LAUNCH_ID"] + 8]
    for index, width, scope, value in references:
        if scope + value in labels:
            address = labels[scope + value]
        elif value in labels:
            address = labels[value]
        else:
            address = int(value, 0)
        if width == 0:
            if address not in range(0, 64, 8):
                raise ValueError(f"Invalid restart address for {value}: {address:#x}")
            code[index] = 0xc7 + address
            continue
        code[index:index+width] = address.to_bytes(width, "little")
    for label in ("PUT", "GET", "EXECUTE", "EXECUTE_REMOVE", "LAUNCH_INSERT"):
        assert labels[label + "_END"] - labels[label] <= 48
    # Fixed locations for the ROM header, the direct glyph lookup and bank return.
    assert code[3:8] == b"\xff" * 5 and code[0x40:0x48] == b"  GTDVI "
    assert labels["CP437"] == 0x80 and labels["ENTRY"] == 0x100
    assert labels["RETURN_BANK"] == 0x361
    assert len(code) <= 32768
    if symbols is not None:
        symbols.update(labels)
    if report:
        print(f"MENU launcher: {size + 6} bytes including header")
        print(f"ROM: {len(code):,} bytes used, {32768 - len(code):,} bytes free")
    return code.ljust(32768, b"\xff")


if __name__ == "__main__":
    output = ROOT / "dist"
    output.mkdir(exist_ok=True)
    data = image(report=True)
    for suffix in ("BX", "ROM"):
        path = output / f"GTDVI.{suffix}"
        path.write_bytes(data)
        print(path)
