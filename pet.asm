; C64 PETSCII. Disk BASIC keeps
; copies of CRT geometry and cursor at F644/F642 and F63B/F639.
; Stay at 80 in stock TERM. Switch with Disk BASIC's ESC c/d commands.
PET_ENTER:
    XRA A
    STA 0xff42              ; 11h and 13h are cursor down and home
NARROW:
    MVI B,40
    MVI C,99
    JMP PET_WIDTH
PET_LEAVE:
    CALL LEAVE_PET_STYLE
    JMP WIDE
LEAVE_PET_STYLE:
    LXI H,0x1601
    SHLD P_POS
    LXI H,PF_BLANK
    MVI B,4
    CALL P_FIELD
    JMP FLOW_SOFT
    ; On terminal exit the caller always needs 80 columns.
WIDE:
    LXI B,0x5064             ; 80 columns, ESC d
PET_WIDTH:
    RST DVI_PRESENT
    JNZ PET_GEOMETRY
    MVI A,85
    CALL REAL_ESCAPE
    MOV A,C
    CALL H_ESCAPE
PET_GEOMETRY:
    MOV A,B
    STA 0xf645
    STA 0xf63c
    LXI H,0x0101
    SHLD 0xf642
    JMP RAM_CURSOR_ONLY
PET_LABELS:
    ; Only four characters of each native key label fit at WIDTH 40.
    LXI H,PET_EXIT
    LXI D,0xf7f9
    MVI B,4
    CALL COPY_BRIDGE
    LXI H,PET_PF
    JMP COPY_PF
PET_EXIT:
    .text "Exit"
PET_PF:
    .text "F1 F2 F3 F4 "
PET_KEY:
    ORA A
    JM OUT_PET
    RZ
    CPI 8
    JZ PET_DEL_KEY
    CPI 127
    JZ PET_DEL_KEY
    CPI 28
    JC SEND_KEY
    CPI 32
    JC PET_ARROW
    CPI 65
    JC SEND_KEY
    CPI 91
    JC PET_CAPITAL
    CPI 97
    JC SEND_KEY
    CPI 123
    JNC SEND_KEY
    SUI 32
    JMP SEND_KEY
PET_CAPITAL:
    ; SHIFT is 0 or 1. MIX sets bit 7 on an outbound capital.
    LDA SHIFT
    RRC
    ORA C
    JMP SEND_KEY
PET_DEL_KEY:
    MVI A,20
    JMP SEND_KEY
PET_ARROW:
    SUI 28
    LXI H,PET_ARROWS
    JMP PET_SEND_MAP
PET_FUNC:
    LXI H,PET_KEYS
PET_SEND_MAP:
    MOV E,A
    MVI D,0
    DAD D
    MOV A,M
    JMP SEND_KEY
PET_ARROWS:
    .hex 1d 9d 91 11
PET_KEYS:
    .hex 85 89 86 8a

; SHIFT 0 = uppercase/graphics, 1 = lowercase/uppercase. Normalize
; C0..DF and E0..FE aliases before indexing the active character set.
PET_INPUT:
    ; Both control bands (00..1F and 80..9F) have bits 5 and 6 clear.
    ; MOV restores the original byte without disturbing the zero flag.
    MOV A,C
    ANI 0x60
    MOV A,C
    JZ PET_CONTROL
PET_PRINT:
    ; PET_MAP leaves B intact. Keep the unmodified byte for history.
    MOV B,C
    CPI 65                   ; spaces, digits and punctuation are literal
    CNC PET_MAP
    MOV C,A
    LDA H_CAP
    ORA A
    JNZ PET_RECORD
    LDA 0xf63a
    CPI 40
    JC DIRECT_CELL
    JMP CELL_ROM
PET_RECORD:
    LDA 0xf639
    CALL H_LINE
    PUSH H
    LDA 0xf63a
    ADI 39
    MOV E,A
    MVI D,0
    DAD D
    MOV M,B
    POP H
    CPI 79                ; offset 79 is the source for column 40
    JNC CELL_ROM
    PUSH H
    JMP Q_RECORD

; Load table[A] into A. HL returns the entry address, DE the unsigned
; index. Preserve sign and zero for the outbound UTF-8 range check.
BYTE_AT:
    MOV E,A
    MVI D,0
    DAD D
    MOV A,M
    RET
PET_MAP:
    ; A and C hold a printable code >= 41h. Rotate the GRPH/MIX bit
    ; into bit 5 for 41h..5Ah. Higher codes need aliases or graphics.
    CPI 91
    JNC PET_EXTENDED
    LDA SHIFT
    RRC
    RRC
    RRC
    ORA C
    RET
PET_EXTENDED:
    CPI 128
    JC PET_LOW
    CPI 192
    JC PET_BLOCK
    CPI 224
    JC PET_ALIAS
    CPI 255
    JZ PET_PI
    SUI 64
    JMP PET_BLOCK
PET_PI:
    MVI A,126
    JMP PET_LOW
PET_ALIAS:
    SUI 96
PET_LOW:
    MOV C,A
    LDA SHIFT
    ORA A
    MOV A,C
    JZ PET_GRAPHICS
    CPI 97
    JC PET_GRAPHICS
    CPI 123
    JC PET_UPPER
    CPI 126
    JC PET_GRAPHICS
    MVI A,255
    RZ
    MVI A,47
    RET
PET_GRAPHICS:
    SUI 91
    LXI H,PET_SYMBOLS
    JMP BYTE_AT
PET_BLOCK:
    CPI 186
    JNZ PET_BLOCK_INDEX
    LDA SHIFT
    ORA A
    MVI A,86
    RNZ
    MVI A,186
PET_BLOCK_INDEX:
    SUI 160
    LXI H,PET_BLOCKS
    JMP BYTE_AT

PET_CONTROL:
    CPI 13
    JZ PET_RETURN
    CPI 141
    JZ PET_RETURN
    CPI 17
    JZ LINE_FEED
    CPI 145
    JZ PET_UP
    CPI 29
    JZ PET_RIGHT
    CPI 157
    JZ PET_LEFT
    CPI 19
    JZ PET_HOME
    CPI 147
    JZ PET_CLEAR
    CPI 20
    JZ PET_DELETE
    CPI 148
    JZ PET_INSERT
    CPI 18
    JZ PET_REVERSE
    CPI 146
    JZ PET_NORMAL
    CPI 14
    JZ PET_MIXED
    CPI 142
    JZ PET_UPPERCASE
    RET
PET_RETURN:
    CALL PET_NORMAL
    ; Keep the frozen viewer, printer echo and pending firmware escapes
    ; on the normal CR/LF path. The DVI scrolls at the last usable row.
    LXI H,H_VIEW
    LDA PR_ON
    ORA M
    MOV L,A
    LDA 0xf646
    ORA L
    JNZ NEXT_LINE
    MVI A,13
    CALL H_OUT
    LDA Q_COUNT
    ORA A
    JZ PET_LF
    RST RX_PENDING
    CALL Q_PUMP
PET_LF:
    MVI A,10
    CALL H_OUT
    LHLD 0xf639
    MVI H,1
    RST LAST_ROW
    CMP L
    JNZ PET_ADVANCE
    CALL SYNC_CURSOR
    LDA H_CAP
    ORA A
    RZ
    MOV A,L
    STA H_LIMIT
    JMP H_SCROLL
PET_ADVANCE:
    INR L
    JMP SYNC_CURSOR
PET_CLEAR:
    CALL PET_NORMAL
    MVI A,69
    JMP DVI_ESCAPE
PET_NORMAL:
    MVI A,DVI_NORMAL
    JMP SGR_APPLY
PET_REVERSE:
    MVI A,DVI_INVERSE
    JMP SGR_APPLY
PET_HOME:
    LXI H,0x0101
    JMP SET_CURSOR
PET_UP:
    LHLD 0xf639
    DCR L
    RZ
    JMP SET_CURSOR
PET_RIGHT:
    LHLD 0xf639
    MOV A,H
    CPI 40
    JZ NEXT_LINE
    INR H
    JMP SET_CURSOR
PET_LEFT:
    LHLD 0xf639
    DCR H
    JNZ SET_CURSOR
    DCR L
    RZ
    MVI H,40
    JMP SET_CURSOR
PET_DELETE:
    LHLD 0xf639
    MOV A,H
    CMP L
    JNZ PET_BACK
    CPI 1
    RZ
PET_BACK:
    CALL PET_LEFT
    MVI C,80
    JMP PET_EDIT
PET_INSERT:
    MVI C,64
PET_EDIT:
    LHLD 0xf639
    MVI B,1
    JMP EDIT_CELLS

; Native glyph only. Reverse is stored separately. PETSCII 5B..5F, then 60..7F.
PET_SYMBOLS:
    .hex 5b a3 5d 98 9b
    .hex f1 9e f5 2d 2d 2d 2d f5
    .hex f5 f2 f6 f7 f6 5c 2f f0
    .hex f2 2e 2d 2a f5 f0 58 6f
    .hex 2a f5 9d fa 58 f5 70 fd
PET_BLOCKS:
    .hex 20 e9 e8 2d 5f 7c ff 7c
    .hex 3a fb 23 f4 e4 f6 f2 5f
    .hex f0 f8 f3 f9 23 23 23 2d
    .hex 2d 5f f7 e3 e2 f7 e1 e5

; Cold entry uses uppercase/graphics. Host shifts take effect on subsequent
; bytes only and do not replace the manually chosen startup set.
PET_MIXED:
    MVI A,1
    JMP PET_SHIFT
PET_UPPERCASE:
    XRA A
PET_SHIFT:
    LXI H,SHIFT
    CMP M
    RZ
    MOV M,A
    CALL PICK_HIDDEN
    RZ
    ; F7 can run the parser during a local filename prompt.
    LHLD P_POS
    PUSH H
    LXI H,0x1601
    SHLD P_POS
    CALL PET_INDICATOR
    POP H
    JMP P_SET_POS
PET_INDICATOR:
    LDA SHIFT
    JMP PET_CASE
PET_MODE_NAME:
    MOV C,A
    LXI H,NAME_PET
    MVI B,8
    CALL P_FIELD
    MOV A,C
PET_CASE:
    ANI 1
    LXI H,PET_GRPH_TEXT
    JZ PET_STATUS
    LXI H,PET_MIX_TEXT
PET_STATUS:
    MVI B,6
    JMP P_FIELD
PET_GRPH_TEXT:
    .text "GRPH  "
PET_MIX_TEXT:
    .text "MIX   "

; CTRL is bit 1, GRPH bit 2 and CODE bit 3. Latch until release
; even when a local page consumes the chord.
VARIANT_KEY:
    LDA 0xffa2
    ANI 14
    CPI 6
    JZ CHORD
    CPI 10
    JZ CHORD
    XRA A
CHORD:
    LXI H,GRPH_EDGE
    CMP M
    JZ SESSION_KEY
    MOV M,A
    ORA A
    JZ SESSION_KEY
    MOV B,A
    CALL LOCAL_ACTIVE
    JNZ SESSION_KEY
    CALL H_ACTIVE
    JNZ SESSION_KEY
    MOV A,B
    CPI 10
    JNZ GRAPH_KEY
    CALL IS_PET
    JZ SESSION_KEY
    CALL UTF_CLEAR
    LDA ENC
    INR A
    ANI 3
    STA ENC
    CALL P_ENCODING
    JMP SESSION_KEY
GRAPH_KEY:
    CALL IS_PET
    JZ GRAPH_PET
    CPI 2
    JC SESSION_KEY
    JMP DEC_TOGGLE
GRAPH_PET:
    LDA H_CAP
    ORA A
    JZ PET_TOGGLE
    ; H_RING is the top-level stack. Borrow one page for serial input
    ; during a repaint. Leave another page for ROM calls and interrupts.
    LHLD H_RING
    LXI B,512
    CALL H_CHECK_SPACE
    JC PET_NO_ROOM
    SHLD H_END
    DCR H
    SHLD H_FIFO
    SPHL
    CALL H_QUEUE
    RST LAST_ROW
    STA H_LIMIT
PET_TOGGLE:
    LDA SHIFT
    XRI 1
    STA G1
    CALL PET_SHIFT
    LDA H_CAP
    ORA A
    JZ SESSION_KEY
    ; Remap just the live rows. The inverse bitmap, historical rows,
    ; printer stream and logical cursor are untouched.
    MVI A,1
PET_ROW:
    PUSH PSW
    CALL H_LINE
    LDHI 40
    MVI B,40
PET_CELL:
    MOV A,B
    ANI 7
    CZ H_SERVICE
    LDAX D
    ORA A
    JZ PET_NEXT
    PUSH B
    PUSH D
    PUSH H
    MOV C,A
    CPI 65
    CNC PET_MAP
    POP H
    POP D
    POP B
    MOV M,A
PET_NEXT:
    INX H
    INX D
    DCR B
    JNZ PET_CELL
    POP PSW
    MOV C,A
    LDA H_LIMIT
    CMP C
    JZ H_REPAINT_START
    INR C
    MOV A,C
    JMP PET_ROW
PET_REPAINT_DONE:
    CALL H_FLUSH
    LHLD H_RING
    SPHL
    JMP POLL
PET_NO_ROOM:
    LXI H,H_SHORT
    JMP H_POST

; Keep the second half of a 40-column row in step with insert/delete.
PET_COPY_SOURCE:
    PUSH PSW
    CALL PET_TRACK
    JC PET_EDIT_RETURN
    POP PSW
    PUSH PSW
    CALL PET_SOURCE_ADDR
    MOV A,M
    JMP PET_WRITE_SOURCE
PET_FILL_SOURCE:
    PUSH PSW
    CALL PET_TRACK
    JC PET_EDIT_RETURN
    MVI A,32
PET_WRITE_SOURCE:
    PUSH PSW
    MOV A,B
    CALL PET_SOURCE_ADDR
    POP PSW
    MOV M,A
PET_EDIT_RETURN:
    POP PSW
    RET
PET_TRACK:
    LDA MODE
    CPI 4                   ; non-PET profiles are numbered 0..3
    RC
    LDA H_CAP
    CPI 1
    RET
PET_SOURCE_ADDR:
    ADI 40
    MOV E,A
    MVI D,0
    LHLD E_BUF
    DAD D
    RET
