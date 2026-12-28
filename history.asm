; F5, DVI only. All history allocations lower SP at the POLL boundary.
; F7 already bounds its workspace against SP. The session gate and
; free-file pointer never move. No pointers survive F8.
H_START:
    LDSI 2
    XCHG
    SHLD H_SP
    MVI A,DVI_SHOW
    STA H_VISIBLE
    XRA A
    STA H_COUNT
    STA H_HEAD
    STA H_BACK
    STA H_BUSY
    RET
H_RELEASE:
    POP D
    LHLD H_SP
    SPHL
    PUSH D
    XRA A
    STA H_CAP
    RET

; A nonzero byte in either adjacent slot reserves the local keys.
; Call before selecting a key handler, with HL available as scratch.
H_ACTIVE:
    LHLD H_VIEW
    MOV A,H
    ORA L
    RET
H_FIVE:
    LDA H_CAP
    ORA A
    JNZ H_ENTER
    MVI A,1
    STA H_MENU
    LXI H,H_CHOICE
    JMP H_MESSAGE
H_KEY:
    JC H_FUNC
    CPI 27
    JZ H_CLOSE
    MOV C,A
    LDA H_VIEW
    ORA A
    MOV A,C
    JNZ H_NAV
    LDA H_CAP
    ORA A
    MOV A,C
    JZ H_UPPER
    ANI 0xdf
    CPI 68
    JZ H_DISABLE
    ORA A
    RET
H_UPPER:
    CPI 115
    JNZ H_SIZE_KEY
    MVI A,83
H_SIZE_KEY:
    MOV C,A
    MVI B,25
    LXI D,63236             ; -(25 * 92), one complete 80x25 screen
    CPI 83
    JZ H_ENABLE
    MVI B,44
    LXI D,61440
    CPI 52
    JZ H_ENABLE
    MVI B,89
    LXI D,57344
    CPI 56
    JZ H_ENABLE
    ORA A
    RET
H_FUNC:
    CPI 0xff
    JZ H_BACK_KEY
    CPI 0xfc
    JZ H_CLOSE
    MOV C,A
    LDA H_VIEW
    ORA A
    MOV A,C
    JNZ H_VIEW_KEY
    LDA H_CAP
    ORA A
    MOV A,C
    JNZ H_DROP_KEY
    SUI 0xf8
    CPI 3
    JNC ASCII_ARROW
    LXI H,H_SIZE_KEYS
    CALL BYTE_AT
    JMP H_SIZE_KEY
H_SIZE_KEYS:
    .text "S48"
H_VIEW_KEY:
    CPI 0xf8
    JZ H_OLDEST
    CPI 0xf9
    JZ H_NEWEST
    CPI 0xfd
    JZ PR_SCREEN
    CPI 0xfe
    JZ S_SCREEN
    CPI 0xfa
    JZ H_CLEAR
H_DROP_KEY:
    CPI 0xfb
    JZ H_DISABLE
    JMP ASCII_ARROW
H_NAV:
    MOV C,A
    ANI 0xdf
    CPI 68
    JZ H_DISABLE
    CPI 67
    JZ H_CLEAR
    MOV A,C
    MVI B,1
    CPI 30
    JZ H_OLDER
    CPI 31
    JZ H_NEWER
    LDA H_LIMIT
    MOV B,A
    MOV A,C
    CPI 29
    JZ H_OLDER
    CPI 28
    JZ H_NEWER
    ORA A
    RET
H_OLDER:
    LDA H_BACK
    ADD B
    MOV D,A
    LDA H_COUNT
    CMP D
    JC H_SEEK
    MOV A,D
    JMP H_SEEK
H_OLDEST:
    LDA H_COUNT
    JMP H_SEEK
H_NEWER:
    LDA H_BACK
    SUB B
    JNC H_SEEK
H_NEWEST:
    XRA A
H_SEEK:
    STA H_TARGET
    JMP H_BROWSE
H_BACK_KEY:
    LDA UI_PARENT
    ORA A
    JZ H_CLOSE
    LDA H_VIEW
    ORA A
    JZ H_BACK_OPEN
    MVI A,2
    STA UI_PARENT
    JMP H_LIVE
H_BACK_OPEN:
    STA H_MENU
    JMP MENU_OPEN
H_CLOSE:
    LDA H_VIEW
    ORA A
    JNZ H_LIVE
    STA H_MENU
    CALL X_BEGIN
    JMP UI_SHOW

; HL = prospective stack top after subtracting the workspace.
H_SPACE:
    LXI B,SESSION_STACK
H_CHECK_SPACE:
    XCHG
    LHLD 0xfbb6
    DAD B
    XCHG
    JMP X_LESS
H_ENABLE:
    MOV A,B
    STA H_CAP
    MOV A,C
    STA H_SIZE
    LHLD H_SP
    DAD D
    JNC H_TOO_BIG
    SHLD H_RING
    CALL H_WORK
    JC H_TOO_BIG
    SPHL
    CALL H_QUEUE
    LDA H_CAP
    CALL H_BUILD_MAP
    XRA A
    STA H_MENU
    STA H_SOFT
    STA H_COUNT
    MVI A,25
    STA H_HEAD
    ; Seed once from the existing CRT, including inverse attributes.
    LHLD 0xf639
    SHLD H_CURSOR
    RST LAST_ROW
    STA H_LIMIT
    MVI B,1
H_SEED:
    PUSH B
    MOV L,B
    MVI H,1
    CALL REAL_CURSOR
    POP B
    PUSH B
    MOV A,B
    CALL H_LINE
    CALL H_READ_ROW
    POP B
    JC H_SEED_ERROR
    INR B
    LDA H_LIMIT
    CMP B
    JNC H_SEED
    CPI 25
    JZ H_SEEDED
    MVI A,25
    CALL H_BLANK_LINE
H_SEEDED:
    LXI H,H_ENABLED
    JMP H_SEED_END
H_SEED_ERROR:
    ; Only a missing first width may start another request. Never send
    ; K on a partial packet, mismatched width, or disconnected interface.
    DCR B
    JNZ H_SEED_FAIL
    CPI 1
    JNZ H_SEED_FAIL
    CALL H_COPY_ALL
    JC H_SEED_FAIL
    MVI A,1
    STA H_SOFT
    LXI H,H_K_MSG
    JMP H_SEED_END
H_SEED_FAIL:
    XRA A
    STA H_CAP
    LXI H,H_SEED_MSG
H_SEED_END:
    PUSH H
    LHLD H_CURSOR
    CALL REAL_CURSOR
    CALL H_FLUSH
    POP D
    LHLD H_RING
    LDA H_CAP
    ORA A
    JNZ H_SEED_OK
    LHLD H_SP
H_SEED_OK:
    SPHL
    XCHG
    JMP H_NOTIFY
; Temporary scratch and serial FIFO, released after seeding / viewing.
H_WORK:
    SHLD H_END
    LXI D,64512
    DAD D
    JNC H_WORK_FAIL
    SHLD H_FIFO
    LXI D,65446
    DAD D
    JNC H_WORK_FAIL
    SHLD H_TMP
    JMP H_SPACE
H_BUILD_MAP:
    LHLD H_RING
    ; First two bytes per slot are a directory of movable row pointers.
    ; Allocate once. Swapping never needs to sort the rows on return.
    MOV B,A
    ADD A
    MOV E,A
    MVI D,0
    PUSH H
    DAD D
    POP D
H_INIT_MAP:
    SHLX
    INX D
    INX D
    PUSH D
    LDHI 90
    XCHG
    POP D
    CALL H_SERVICE
    DCR B
    JNZ H_INIT_MAP
    RET
H_TOO_BIG:
    XRA A
    STA H_CAP
    STA H_MENU
    LXI H,H_SHORT
H_MESSAGE:
    PUSH H
    CALL X_BEGIN
    POP H
    RST X_PRINT
    ORA A
    RET
H_CHOICE:
    .hex 0d 0a
    .msg "Enable history"
    .hex 0d 0a
    .lcd "F1 1 screen     F2 4K     F3 8K"
    .hex 0d 0a
    .hex 01
    .WORD MENU_FOOTER
H_SHORT:
    .hex 0d 0a
    .msg "Not enough RAM"
    .hex 00
H_K_MSG:
    .hex 0d 0a
    .msg "K copy OK. RAM view"
H_ENABLED:
    .hex 0d 0a
    .lcd "Recording history   F5 View"
    .hex 00
H_DISABLED:
    .hex 0d 0a
    .msg "History off"
    .hex 00
H_CLEARED:
    .hex 0d 0a
    .msg "History cleared"
    .hex 00
H_HELP:
    .hex 0d 0a
    .lcd "History frozen    F5 Live    F8 Back"
    .hex 0d 0a
    .lcd "Up/Down Line    Left/Right Page"
    .hex 0d 0a
    .lcd "F1 Oldest  F2 Newest  F3 Clear  F4 Off"
    .hex 0d 0a
    .lcd "F6 Print page   F7 Save page"
    .hex 00
H_SEED_MSG:
H_FAILED:
    .hex 0d 0a
    .msg "DVI read failed"
    .hex 00

; Slots 0..24 are the live screen. Slots 25..cap-1 are a circular
; deque of older rows. Only the pointers rotate during live scrolling.
H_TABLE:
    DCR A
H_MAP:
    ADD A
    MOV E,A
    MVI D,0
    LHLD H_RING
    DAD D
    RET
H_LINE:
    DCR A
H_ADDRESS:
    CALL H_MAP
    XCHG
    LHLX
    RET
H_NEXT:
    INR A
    MOV B,A
    LDA H_CAP
    CMP B
    MOV A,B
    RNZ
    MVI A,25
    RET
H_PREV:
    CPI 25
    JNZ H_DEC
    LDA H_CAP
H_DEC:
    DCR A
    RET
H_CAPTURE:
    LDA H_CAP
    ORA A
    RZ
    LDA REGION_TOP
    CPI 1
    RNZ
    LDA MODE
    ORA A
    JNZ H_DEC_PAGE
    RST LAST_ROW
    MOV E,A
    LDA BOTTOM
    CMP E
    RC
    JMP H_RECORD
H_DEC_PAGE:
    LDA BOTTOM
    CPI VT_ROWS
    RNZ
; Callers save any live registers before scrolling.
H_RECORD:
    LHLD H_CAP             ; H = viewer flag, L = capacity
    MOV A,H
    ORA A
    RNZ
    MOV A,L
    CPI 25
    RZ
    ; Put the old top row in the ring. H_DELETE_A recycles its
    ; replacement, so no live pointer aliases a historical row.
    LDA H_HEAD
    CALL H_MAP
    XCHG
    LHLD H_RING
    CALL H_PAIR_SWAP
    LDA H_HEAD
    CALL H_NEXT
    STA H_HEAD
    LDA H_CAP
    SUI 25
    LXI H,H_COUNT
    CMP M
    JZ H_REC_END
    INR M
H_REC_END:
    RST RX_PENDING
    RET

; DVI screen copy mode 1, lowercase k. Set mode only after the
; preceding display operation was consumed by the Z80.
H_READ_ROW:
    CALL Q_DRAIN
    LXI D,4096
H_READY:
    IN 0x82
    ANI 128
    JNZ H_REQUEST
    DCX D
    MOV A,D
    ORA E
    JNZ H_READY
    JMP H_TIMEOUT
H_REQUEST:
    ; PREPARE_LABELS clears the unused F6 tail once per session.
    ; Zero prefers k. A validated K sets 1 (same result as H_SILENT).
    LDA H_COPY_ONLY
    ORA A
    STC
    RNZ
    MVI A,1
    OUT 0x81
    MVI A,107
    OUT 0x80
    CALL H_IN
    JC H_SILENT
    MOV C,A
    LDA 0xf63c
    CMP C
    JNZ H_TIMEOUT
    MOV B,C
    CALL H_CHARS
    JC H_TIMEOUT
    ; Same 90-byte row in both modes. Attribute bits always start at +80.
    MVI B,10
    LDA 0xf63c
    CPI 40
    JNZ H_ATTR
    ; A seeded CRT row has no source codes. Zero means keep that glyph.
    MVI B,8
    CALL H_ZEROS
    MVI B,5
H_ATTR:
    MVI M,0
    ; At 9600, leave room for a clock interrupt before the UART ISR.
    ; At slower rates keep the full byte loop for fast history paging.
    LDA 0xf65b
    CPI 56
    MVI C,8
    JC H_PACK
    MVI C,4
    CALL H_BITS
    JC H_TIMEOUT
    CALL H_SERVICE
    MVI C,4
H_PACK:
    CALL H_BITS
    JC H_TIMEOUT
    INX H
    CALL H_SERVICE
    DCR B
    JNZ H_ATTR
    XRA A
    OUT 0x81
    RET
H_BITS:
    CALL H_IN
    RC
    RRC                     ; bit 1 is inverse, bit 0 is steady/blink
    ANI 1
    RRC
    ORA M
    RLC
    MOV M,A
    DCR C
    JNZ H_BITS
    ORA A
    RET
H_SILENT:
    CALL H_TIMEOUT
    MVI A,1
    RET
H_TIMEOUT:
    XRA A
    OUT 0x81
    STC
    RET

; Disk BASIC's uppercase K always streams 25 fixed-width rows with a
; CR after each, then NUL. It returns no attributes or PET source codes.
; Consume the entire response even on a bad separator, then reject it.
H_COPY_ALL:
    ; Forget a failed K. Only commit after checking every CR and NUL.
    XRA A
    STA H_COPY_ONLY
    IN 0x82
    ANI 0xa7
    CPI 128
    JNZ H_TIMEOUT
    MVI A,1
    OUT 0x81
    MVI A,75
    OUT 0x80
    LXI B,256               ; B=row 1, C=bad separator flag
H_COPY_LINE:
    PUSH B
    MOV A,B
    CALL H_LINE
    PUSH H
    ; No PETSCII source codes are available for the initial screen.
    ; Clear the entire row, then fill just the reported column count.
    MVI B,18
    CALL H_ZEROS
    POP H
    LDA 0xf63c
    MOV B,A
    CALL H_CHARS
    POP B
    JC H_TIMEOUT
    CALL H_IN
    JC H_TIMEOUT
    CPI 13
    JZ H_COPY_NEXT
    MVI C,1
H_COPY_NEXT:
    INR B
    MOV A,B
    CPI 26
    JC H_COPY_LINE
    CALL H_IN
    JC H_TIMEOUT
    ORA C
    JNZ H_TIMEOUT
    OUT 0x81
    INR A
    STA H_COPY_ONLY
    RET
; Both read commands send one width of glyphs. Yield every eight bytes.
H_CHARS:
    CALL H_IN
    RC
    MOV M,A
    INX H
    MOV A,B
    ANI 7
    CZ H_SERVICE
    DCR B
    JNZ H_CHARS
    ORA A
    RET
H_IN:
    LXI D,2048
H_INPUT:
    IN 0x82
    ANI 32
    JNZ H_GOT
    DCX D
    MOV A,E
    ANI 7                    ; service the UART every eight busy polls
    JNZ H_INPUT
    CALL H_SERVICE
    MOV A,D
    ORA E
    JNZ H_INPUT
    STC
    RET
H_GOT:
    IN 0x80
    ORA A
    RET

; While reading or repainting, drain the ROM FIFO into a temporary
; 1024 byte queue. In ordinary capture check RTS when input is pending.
H_SERVICE:
    ; US ROM 6D6Dh and the gate preserve BC, DE and HL. Only history
    ; buffering needs to save them across its own pointer updates.
    RST RX_PENDING
    RZ
    LDA H_BUSY
    ORA A
    JZ RTS_POLL
    PUSH B
    PUSH D
    PUSH H
    LHLD H_WRITE
    CALL H_QNEXT
    XCHG
    LHLD H_READ
    RST X_EQUAL
    JZ H_IDLE
    PUSH D
    CALL RECEIVE
    POP D
    JC H_IDLE
    LHLD H_WRITE
    MOV M,A
    XCHG
    SHLD H_WRITE
H_IDLE:
    POP H
    POP D
    POP B
    RET
H_QNEXT:
    INX H
    XCHG
    LHLD H_END
    XCHG
    RST X_EQUAL
    RNZ
    LHLD H_FIFO
    RET
H_QUEUE:
    MVI A,1
    STA H_BUSY
    CALL RTS_POLL
    LHLD H_FIFO
    SHLD H_WRITE
    SHLD H_READ
    RET
H_FLUSH:
    CALL H_SERVICE
    LHLD H_WRITE
    XCHG
    LHLD H_READ
    RST X_EQUAL
    JZ H_DRAINED
    MOV A,M
    PUSH PSW
    CALL H_QNEXT
    SHLD H_READ
    CALL CLEAR_BANNER
    POP PSW
    CALL DECODE
    CALL TX_DRAIN
    JMP H_FLUSH
H_DRAINED:
    XRA A
    STA H_BUSY
    JMP RTS_POLL

; Reuse the existing ANSI/DEC parser and its 1-based cursor. Only the
; final display primitives change destinations while browsing.
SET_CURSOR:
    LDA H_VIEW
    ORA A
    JNZ RAM_CURSOR_ONLY
    LDA 0xf646
    ORA A
    JNZ REAL_CURSOR
    ; ESC Y takes row then column, biased by 32 from zero. Let the
    ; UART interrupt between the command and its coordinate pair.
    MVI A,89
    CALL H_ESCAPE
    CALL H_SERVICE
    MOV A,L
    ADI 31
    CALL H_OUT
    MOV A,H
    ADI 31
    CALL H_OUT
    ; Match DIRECT_CELL's print column and Disk BASIC cursor mirrors.
SYNC_CURSOR:
    MOV A,H
    DCR A
    STA 0xf788
    SHLD 0xf642
RAM_CURSOR_ONLY:
    SHLD 0xf639
    RET
H_REFRESH:
    LDA H_VIEW
    ORA A
    RNZ
    JMP DRAW_LABELS
DVI_ESCAPE:
    PUSH PSW
    CPI DVI_SHOW
    JZ H_VIS
    CPI DVI_HIDE
    JNZ H_CHECK_ESC
H_VIS:
    STA H_VISIBLE
H_CHECK_ESC:
    LDA H_CAP
    ORA A
    JZ H_REAL_ESC
    POP PSW
    PUSH PSW
    PUSH B
    PUSH D
    PUSH H
    MOV C,A
    LHLD 0xf639
    PUSH H
    RST LAST_ROW
    STA H_LIMIT
    MOV A,C
    CALL H_COMMAND
    POP H
    LDA H_VIEW
    ORA A
    JNZ H_ESC_DONE
    SHLD 0xf639
H_ESC_DONE:
    POP H
    POP D
    POP B
    JZ H_REAL_ESC
    POP PSW
    RET
H_REAL_ESC:
    POP PSW
    JMP REAL_ESCAPE
H_COMMAND:
    CPI 69
    JZ H_ERASE
    CPI 74
    JZ H_EOS
    CPI 75
    JZ H_EOL
    CPI 76
    JZ H_INSERT
    CPI 77
    JZ H_DELETE
    CPI 73
    JZ H_REVERSE
    RET

H_CHAR:
    MOV C,A
H_PRINT_C:
    LDA H_CAP
    ORA A
    MOV A,C
    JZ SCREEN_OUT
    LDA H_VIEW
    ORA A
    MOV A,C
    JNZ H_MEMORY_CHAR
    ; The ROM advances the physical cursor. Let the mirror use the
    ; same starting position without advancing the ROM cursor twice.
    PUSH B
    LHLD 0xf639
    PUSH H
    RST LAST_ROW
    STA H_LIMIT
    MOV A,C
    CALL H_MEMORY_CHAR
    POP H
    SHLD 0xf639
    POP B
    MOV A,C
    JMP SCREEN_OUT

H_BLANK_LINE:
    CALL H_LINE
H_BLANK:
    CALL H_HALF
    RST RX_PENDING
    CALL H_HALF
    MVI B,2
; B groups of five. All callers clear 10, 40 or 90 bytes.
H_ZEROS:
    XRA A
H_FILL:
    MOV M,A
    INX H
    MOV M,A
    INX H
    MOV M,A
    INX H
    MOV M,A
    INX H
    MOV M,A
    INX H
    DCR B
    JNZ H_FILL
    RET
H_HALF:
    MVI B,8
    MVI A,32
    JMP H_FILL
H_ERASE:
    LXI H,0x0101
    SHLD 0xf639
H_EOS:
    CALL H_EOL
    LDA 0xf639
H_BLANK_NEXT:
    MOV C,A
    LDA H_LIMIT
    CMP C
    RZ
    RC
    INR C
    MOV A,C
    CALL H_BLANK_LINE
    RST RX_PENDING
    MOV A,C
    JMP H_BLANK_NEXT
H_EOL:
    LHLD 0xf639
    MOV A,H
    CPI 1
    JNZ H_PARTIAL
    MOV A,L
    CALL H_BLANK_LINE
    JMP H_SERVICE
H_PARTIAL:
    PUSH H
    MOV C,H
H_EOL_CELL:
    PUSH B
    MVI C,32
    XRA A
    CALL H_PUT
    POP B
    INR C
    LDA 0xf63c
    CMP C
    JC H_EOL_DONE
    MOV A,C
    STA 0xf63a
    ANI 7
    JNZ H_EOL_CELL
    RST RX_PENDING
    JMP H_EOL_CELL
H_EOL_DONE:
    POP H
    SHLD 0xf639
    RET

H_INSERT:
    LDA 0xf639
    JMP H_INSERT_A
H_DELETE:
    LDA 0xf639
    JMP H_DELETE_A
; During frozen scrollback SET_CURSOR and DVI_ESCAPE never switch banks.
; Give the UART interrupt time every eight row pointers and halfway
; through clearing a row. DE follows the slot, the recycled row is
; saved once on the stack, and each pair is moved as a word.
; 6D6Dh preserves BC/DE/HL and only checks status.
H_INSERT_A:
    MOV C,A
    RST RX_PENDING
    LDA H_LIMIT
    SUB C
    RC
    MOV B,A
    LDA H_LIMIT
    CALL H_TABLE
    XCHG
    LHLX
    PUSH H
    MOV A,B
    ORA A
    JZ H_RECYCLE
H_DOWN:
    MOV A,B
    ANI 7
    JNZ H_DOWN_PAIR
    RST RX_PENDING
H_DOWN_PAIR:
    DCX D
    DCX D
    LHLX
    INX D
    INX D
    SHLX
    DCX D
    DCX D
    DCR B
    JNZ H_DOWN
    JMP H_RECYCLE
H_DELETE_A:
    MOV C,A
    RST RX_PENDING
    LDA H_LIMIT
    SUB C
    RC
    MOV B,A
    MOV A,C
    CALL H_TABLE
    XCHG
    LHLX
    PUSH H
    MOV A,B
    ORA A
    JZ H_RECYCLE
H_UP:
    MOV A,B
    ANI 7
    JNZ H_UP_PAIR
    RST RX_PENDING
H_UP_PAIR:
    INX D
    INX D
    LHLX
    DCX D
    DCX D
    SHLX
    INX D
    INX D
    DCR B
    JNZ H_UP
H_RECYCLE:
    POP H
    SHLX
    RST RX_PENDING
    CALL H_BLANK
    RST RX_PENDING
    RET

H_MEMORY_CHAR:
    CPI 13
    JZ H_CR
    CPI 10
    JZ H_LF
    CPI 8
    JZ H_BS
    CPI 9
    JZ H_TAB
    CPI 32
    RC
    CALL H_PUT_INK
    LHLD 0xf639
    LDA 0xf63c
    CMP H
    JNZ H_ADVANCE_COL
    CALL IS_PET
    JZ H_PET_WRAP
    ; The DEC parser implements pending wrap and repositions after
    ; the last column. Never let the physical firmware auto-scroll here.
    LDA MODE
    CPI 2
    RNC
H_PET_WRAP:
    CALL H_CR
    JMP H_LF
H_ADVANCE_COL:
    INR H
    SHLD 0xf639
    RET
H_BS:
    LHLD 0xf639
    DCR H
    RZ
    SHLD 0xf639
    RET
H_TAB:
    MVI A,32
    CALL H_MEMORY_CHAR
    LDA 0xf63a
    DCR A
    ANI 7
    JNZ H_TAB
    RET
H_CR:
    MVI A,1
    STA 0xf63a
    RET
H_LF:
    LHLD 0xf639
    LDA H_LIMIT
    CMP L
    JZ H_SCROLL
    INR L
    SHLD 0xf639
    RET
H_SCROLL:
    CALL H_RECORD
    MVI A,1
    JMP H_DELETE_A
H_REVERSE:
    LHLD 0xf639
    DCR L
    JZ H_REVERSE_TOP
    SHLD 0xf639
    RET
H_REVERSE_TOP:
    MVI A,1
    JMP H_INSERT_A

; Store C, and set or clear the corresponding bit (MSB first).
H_PUT_INK:
    LDA VIDEO
H_PUT:
    MOV B,A
    LDA 0xf639
    CALL H_LINE
; HL = row, B = ink, C = glyph. Preserve C for direct output.
H_PUT_ROW:
    PUSH H
    LDA 0xf63a
    DCR A
    MOV E,A
    MVI D,0
    DAD D
    MOV M,C
    RRC
    RRC
    RRC
    ANI 15
    ADI 80
    MOV E,A
    POP H
    DAD D
    MOV A,B
    ; Nothing to clear when this entire group of eight is normal.
    CPI DVI_INVERSE
    JZ H_MASK
    XRA A
    CMP M
    RZ
H_MASK:
    PUSH PSW
    LDA 0xf63a
    DCR A
    ANI 7
    MOV B,A
    INR B
    MVI A,1
H_ROTATE:
    RRC
    DCR B
    JNZ H_ROTATE
    MOV E,A
    POP PSW
    MOV A,E
    JZ H_SET_BIT
    CMA
    ANA M
    MOV M,A
    RET
H_SET_BIT:
    ORA M
    MOV M,A
    RET

; Enter only from the keyboard dispatch. Never lower SP until both the
; history ring and transient region are proven clear of BASIC files.
H_ENTER:
    LHLD H_RING
    CALL H_WORK
    JC H_NO_VIEW
    RST LAST_ROW
    STA H_LIMIT
    LDA H_SOFT
    ORA A
    JZ H_NATIVE_VIEW
    LDA H_COUNT
    ORA A
    JZ H_NATIVE_VIEW
    MOV B,A
    LDA H_LIMIT
    CMP B
    JC H_FIT
    MOV A,B
H_FIT:
    STA H_ROW
    MOV B,A
    LHLD H_FIFO
    LXI D,65446
H_FIT_LOOP:
    DAD D
    JNC H_NO_VIEW
    DCR B
    JNZ H_FIT_LOOP
    CALL H_SPACE
    JC H_NO_VIEW
    SHLD H_TMP
    SPHL
    CALL H_QUEUE
    LHLD H_TMP
    XCHG
    LDA H_LIMIT
    MOV C,A
H_FREEZE:
    PUSH D
    MOV A,C
    CALL H_LINE
    POP D
    MVI B,90
    CALL COPY_BRIDGE
    CALL H_SERVICE
    DCR C
    LXI H,H_ROW
    DCR M
    JNZ H_FREEZE
    JMP H_VIEW_READY
H_NATIVE_VIEW:
    LHLD H_TMP
    SPHL
    CALL H_QUEUE
H_VIEW_READY:
    LDA 0xfaad
    STA H_LABEL
    XRA A
    STA 0xfaad
    STA H_BACK
    STA H_BAD
    INR A
    STA H_VIEW
    ; Hide on the first frozen page without changing live visibility.
    MVI A,DVI_HIDE
    CALL H_ESCAPE
    RST LAST_ROW
    STA H_LIMIT
    LDA H_HEAD
    STA H_SLOT
    LXI H,H_HELP
    CALL H_MESSAGE
    JMP H_SHOW_END
H_NO_VIEW:
    LXI H,H_NO_SPACE
H_UNAVAILABLE:
    MVI A,1
    STA H_MENU
    JMP H_MESSAGE
H_NO_SPACE:
    .hex 0d 0a
    .msg "Not enough RAM to view"
    .hex 0d 0a
    .lcd "F4 History off        F8 Back"
    .hex 00
H_BROWSE:
    CALL H_QUEUE
    CALL UI_HIDE             ; discard the previous page result
    CALL H_PAINT_START
    CALL H_MOVE
    CALL H_PAINT_END
    LDA H_BAD
    ORA A
    JNZ H_REPAINT_START
    JMP H_SHOW_END

; The boundary between older and newer rows moves around the ring.
; One step exchanges the departing CRT edge with the incoming RAM
; row. Neither the live table nor its data participates in this swap.
H_MOVE:
    LDA H_BACK
    MOV B,A
    LDA H_TARGET
    CMP B
    RZ
    JC H_FORWARD
    LDA H_LIMIT
    CALL H_EDGE
    JC H_FAIL
    MVI A,72
    CALL H_ESCAPE
    MVI A,76
    CALL H_ESCAPE
    MVI A,1
    STA H_ROW
    LXI H,H_BACK
    INR M
    LDA H_SLOT
    CALL H_PREV
    STA H_SLOT
    JMP H_EXCHANGE
H_FORWARD:
    MVI A,1
    CALL H_EDGE
    JC H_FAIL
    MVI A,72
    CALL H_ESCAPE
    MVI A,77
    CALL H_ESCAPE
    LDA H_LIMIT
    STA H_ROW
    LXI H,H_BACK
    DCR M
    LDA H_SLOT
    PUSH PSW
    CALL H_NEXT
    STA H_SLOT
    POP PSW
H_EXCHANGE:
    CALL H_ADDRESS
    PUSH H
    CALL H_PAINT
    POP D
    CALL H_SERVICE
    LHLD H_TMP
    LDA H_SOFT
    ORA A
    JNZ H_SOFT_SWAP
    MVI B,90
    CALL COPY_BRIDGE
    CALL H_SERVICE
    JMP H_MOVE
; The frozen rows are stored bottom-first. Row index is the older
; step's previous depth or the newer step's new depth, modulo height.
; Swap both glyphs and attributes. The parser writes only to live RAM.
H_SOFT_SWAP:
    LDA H_ROW
    CPI 2                   ; H_PAINT incremented its one-based row
    LDA H_BACK
    JNZ H_MOD
    DCR A
H_MOD:
    MOV B,A
    LDA H_LIMIT
    MOV C,A
    MOV A,B
H_MOD_LOOP:
    CMP C
    JC H_OFFSET
    SUB C
    JMP H_MOD_LOOP
H_OFFSET:
    LXI B,90
    ORA A
    JZ H_SWAP_BEGIN
H_SKIP_ROW:
    DAD B
    DCR A
    JNZ H_SKIP_ROW
H_SWAP_BEGIN:
    MOV B,C
H_SWAP_CELL:
    LDAX D
    MOV C,M
    MOV M,A
    MOV A,C
    STAX D
    INX H
    INX D
    DCR B
    JNZ H_SWAP_CELL
    CALL H_SERVICE
    JMP H_MOVE
H_EDGE:
    MOV B,A
    LDA H_SOFT
    ORA A
    MOV A,B
    RNZ
    JMP H_FETCH
H_FAIL:
    MVI A,1
    STA H_BAD
    XRA A
    STA H_COUNT
    RET
H_FETCH:
    MOV L,A
    MVI H,1
    XCHG
    LHLD 0xf639
    PUSH H
    XCHG
    CALL REAL_CURSOR
    POP H
    SHLD 0xf639
    LHLD H_TMP
    JMP H_READ_ROW

H_POSITION:
    CALL P_ROW8
    LDA H_SIZE
    CPI 83
    JZ H_SMALL
    CALL X_OUT
    LXI H,H_RANGE
    JMP H_PRINT_RANGE
H_SMALL:
    LXI H,H_SINGLE
H_PRINT_RANGE:
    RST X_PRINT
    LDA H_BACK
    MOV B,A
    CALL H_TOTAL
    SUB B
    PUSH PSW
    MOV B,A
    LDA H_LIMIT
    MOV C,A
    MOV A,B
    SUB C
    JNC H_FIRST
    XRA A
H_FIRST:
    INR A
    CALL H_NUMBER
    MVI A,45
    CALL X_OUT
    POP PSW
    CALL H_NUMBER
    MVI A,47
    CALL X_OUT
    CALL H_TOTAL
    JMP H_NUMBER
; F8 and Esc from the filename prompt stay on the same frozen page.
H_RESUME:
    XRA A
    STA P_LOCAL
    LXI H,H_HELP
    CALL H_MESSAGE
    CALL H_POSITION
    ORA A
    RET
H_TOTAL:
    LDA H_LIMIT
    MOV C,A
    LDA H_COUNT
    ADD C
    RET
H_NUMBER:
    MVI B,48
H_TEN:
    CPI 10
    JC H_UNITS
    SUI 10
    INR B
    JMP H_TEN
H_UNITS:
    PUSH PSW
    MOV A,B
    CALL X_OUT
    POP PSW
    ADI 48
    JMP X_OUT
H_SINGLE:
    .lcd "1 screen   Rows "
    .hex 00
H_RANGE:
    .msg "K   Rows "
    .hex 00
H_SHOW_END:
    CALL H_POSITION
    CALL H_FLUSH
    JMP POLL

H_DISABLE:
    MVI A,15
    LXI H,H_OFF_ASK
    JMP MENU_RENDER
H_CLEAR:
    MVI A,16
    LXI H,H_CLEAR_ASK
    JMP MENU_RENDER
H_OFF_ASK:
    .msg "Discard history and stop recording?"
    .hex 0d 0d 0d 01
    .WORD CONFIRM_KEYS
H_CLEAR_ASK:
    .msg "Clear history and keep recording?"
    .hex 0d 0d 0d 01
    .WORD CONFIRM_KEYS
H_RESTORE_STYLE:
    LDA VIDEO
    CALL H_ESCAPE
    LDA H_VISIBLE
    JMP REAL_ESCAPE
H_LIVE:
    CALL H_QUEUE
    ; Only a normal exit needs the displaced history back. The other
    ; commands discard all older rows anyway.
    LDA H_MENU
    ORA A
    JNZ H_REPAINT_START
    STA H_TARGET
    LDA H_SOFT
    ORA A
    JNZ H_UNDO_SOFT
    CALL H_UNDO
    JMP H_REPAINT_START
H_UNDO_SOFT:
    CALL H_PAINT_START
    CALL H_MOVE
H_REPAINT_START:
    CALL H_PAINT_START
H_REPAINT:
    LDA H_ROW
    CALL H_LINE
    CALL H_PAINT
    LDA H_LIMIT
    MOV B,A
    LDA H_ROW
    CMP B
    JC H_REPAINT
    JZ H_REPAINT
    CALL H_PAINT_END
    LHLD 0xf639
    PUSH H
    CALL REAL_CURSOR
    CALL H_RESTORE_STYLE
    LDA 0xf63d
    ORA A
    CNZ DRAW_LABELS
    POP H
    CALL REAL_CURSOR
    LDA H_VIEW
    ORA A
    JZ PET_REPAINT_DONE
    LDA H_BAD
    ORA A
    LXI H,H_ENABLED
    JZ H_FINISH
    LXI H,H_FAILED
H_FINISH:
    PUSH H
    LDA H_LABEL
    STA 0xfaad
    XRA A
    STA H_VIEW
    CALL H_FLUSH
    POP H
    LDA H_MENU
    CPI 2
    JZ H_DROP
    CPI 3
    JNZ H_RESTORE_SP
    XRA A
    STA H_COUNT
    MVI A,25
    STA H_HEAD
    LXI H,H_CLEARED
H_RESTORE_SP:
    XCHG
    LHLD H_RING
    SPHL
    XCHG
    JMP H_NOTIFY
H_DROP:
    CALL H_RELEASE
    LXI H,H_DISABLED
H_NOTIFY:
    XRA A
    STA H_MENU
    LDA UI_PARENT
    CPI 2
    JNZ H_POST
    XRA A
    STA UI_PARENT
    LDA H_BAD
    ORA A
    JNZ H_POST
    CALL MENU_OPEN
    JMP POLL
H_POST:
    CALL H_MESSAGE
    CALL UI_SHOW
    JMP POLL

; Paint through the Z80 character channel without moving the parser's
; cursor. ESC V inhibits scrolling when writing the bottom-right cell.
H_PAINT_START:
    MVI A,1
    STA H_ROW
    MVI A,DVI_HIDE
    CALL H_ESCAPE
    MVI A,86
    CALL H_ESCAPE
    MVI A,DVI_NORMAL
    CALL H_ESCAPE
    MVI A,0
    STA H_STYLE
    RET
H_PAINT_END:
    MVI A,DVI_NORMAL
    CALL H_ESCAPE
    MVI A,87
    JMP H_ESCAPE
H_PAINT:
    PUSH H
    MVI A,89
    CALL H_ESCAPE
    LDA H_ROW
    ADI 31
    CALL H_OUT
    MVI A,32
    CALL H_OUT
    LXI H,H_ROW
    INR M
    POP H
    LDHI 80
    MVI C,10
    LDA 0xf63c
    CPI 40
    JNZ H_GROUP
    MVI C,5
H_GROUP:
    CALL H_SERVICE
    LDAX D
    INX D
    MOV B,A
    PUSH B
    MVI C,8
H_PAINT_CELL:
    ; An eight-cell group can span a serial frame during editing.
    ; Service the UART halfway through each packed attribute byte.
    MOV A,C
    CPI 4
    CZ H_SERVICE
    MOV A,B
    ANI 128
    PUSH B
    MOV C,A
    LDA H_STYLE
    CMP C
    JZ H_SAME
    MOV A,C
    STA H_STYLE
    ORA A
    MVI A,DVI_NORMAL
    JZ H_STYLE_OK
    MVI A,DVI_INVERSE
H_STYLE_OK:
    CALL H_ESCAPE
H_SAME:
    MOV A,M
    CPI 32
    JC H_SPACE_CHAR
    CPI 127
    JNZ H_DRAW
H_SPACE_CHAR:
    MVI A,32
H_DRAW:
    CALL H_OUT
    POP B
    INX H
    MOV A,B
    RLC
    MOV B,A
    DCR C
    JNZ H_PAINT_CELL
    POP B
    DCR C
    JNZ H_GROUP
    RET
H_ESCAPE:
    PUSH PSW
    MVI A,27
    CALL H_OUT
    POP PSW
; Send immediately when the FIFO is empty and the port is ready.
; Preserve command order while busy. History keeps its bounded wait.
H_OUT:
    PUSH B
    MOV C,A
    PUSH PSW
    LDA Q_COUNT
    ORA A
    JNZ Q_BUFFER           ; never overtake an earlier queued glyph
    IN 0x82
    RAL
    JC H_SEND
Q_DELAY:
    LDA H_CAP
    ORA A
    JNZ H_BLOCK
Q_BUFFER:
    PUSH H
    CALL Q_ADD
    POP H
    POP PSW
    POP B
    RET
H_RAW:
    PUSH B
    PUSH PSW
H_BLOCK:
    LXI B,8192
H_WAIT:
    IN 0x82
    RAL
    JC H_SEND
    DCX B
    MOV A,C
    ANI 7                    ; same service interval as H_INPUT
    JNZ H_WAIT
    CALL H_SERVICE
    MOV A,B
    ORA C
    JNZ H_WAIT
    POP PSW
    POP B
    RET
H_SEND:
    XRA A
    OUT 0x81
    POP PSW
    OUT 0x80
    POP B
    RET
; DE and HL point at two directory slots. Exchange their row pointers.
H_PAIR_SWAP:
    PUSH D
    PUSH H
    LHLX
    XTHL
    XCHG
    LHLX
    XTHL
    SHLX
    POP H
    POP D
    SHLX
    RET

; Return directly from any depth on lower-case k firmware. The newest
; min(depth,height) slots contain displaced live rows we no longer need.
H_UNDO:
    LDA H_BACK
    ORA A
    RZ
    MOV C,A
    LDA H_LIMIT
    CMP C
    JNC H_VISIBLE_ROWS
    MOV B,A
    MOV A,C
    SUB B
    MOV C,A
    LDA H_HEAD
    MOV H,A
H_SKIP_HEIGHT:
    CALL H_PREV
    DCR B
    JNZ H_SKIP_HEIGHT
    MOV B,H
; Walk newest to oldest so each swap leaves the next destination free.
H_ROLL_BACK:
    CALL H_PREV
    PUSH PSW
    CALL H_MAP
    PUSH H
    MOV A,B
    CALL H_PREV
    MOV B,A
    CALL H_MAP
    POP D
    CALL H_PAIR_SWAP
    CALL H_SERVICE
    POP PSW
    DCR C
    JNZ H_ROLL_BACK
    LDA H_LIMIT
    MOV C,A
H_VISIBLE_ROWS:
    MVI B,1
    LDA H_SLOT
H_RECOVER_ROW:
    PUSH B
    PUSH PSW
    CALL H_ADDRESS
    SHLD H_TMP
    MOV A,B
    CALL H_FETCH
    POP H
    MOV A,H
    POP B
    JC H_FAIL
    PUSH B
    CALL H_NEXT
    POP B
    INR B
    DCR C
    JNZ H_RECOVER_ROW
    STA H_SLOT
    XRA A
    STA H_BACK
    RET
