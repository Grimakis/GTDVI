; F5 inside Dial. Share F7's transfer workspace and 160-byte cache.
; Slots 0..9 hold references into the read-only document. Slots 10..19
; keep the draft while the list occupies both LCD command rows.
BOOK_ACTIVE:
    LDA P_LOCAL
    CPI 11
    RET
BOOK_OPEN:
    LDA 0xfac2
    ORA A
    JNZ BOOK_LOW
    LHLD 0xfbb6
    LXI D,B_FRAME_SPACE    ; same 30-byte frame and call margin as Files
    DAD D
    JC BOOK_LOW
    LDSI 0
    XCHG
    RST X_LESS
    JC BOOK_LOW
    MVI A,11
    STA P_LOCAL
    XRA A
    STA P_ACTIVE
    STA XDIR                ; W_OPEN must not inherit receive mode from Files
    JMP X_SAVE_FRAME
BOOK_LOW:
    LXI H,BOOK_BUSY
    JMP PICK_LAYOUT
BOOK_START:
    MVI A,10
    CALL B_ADDRESS
    XCHG
    LXI H,0xfec8
    MVI B,80
    CALL COPY_BRIDGE
    ; Saving the draft, scanning RAM and parsing the header together
    ; can hold off the UART for an entire paced 9600-baud frame.
    RST RX_PENDING
    LXI H,BOOK_FILE
    CALL B_COPY_IN
    JMP W_OPEN
BOOK_FOUND:
    MOV A,B
    CPI 192
    JNZ BOOK_MISSING
    CALL W_DO_START
    RST X_LESS
    JC BOOK_BAD
    RST RX_PENDING
    ; Require an exact PREFIX="..." first line, including closing quote.
    CALL BOOK_LINE
    LHLD XPTR
    CALL CONFIG_PREFIX
    JNZ BOOK_BAD
    SHLD AB_FIRST
    XCHG
    SHLD AB_PREFIX
    MOV A,C
    STA AB_PLEN
    XRA A
    STA B_POS
    JMP BOOK_TURN
; Five rows per column. Reuse the Files bounds check within a page.
; On a page turn, move to the other column before B_PAINT clamps.
BOOK_LEFT:
    MOV A,L
    MVI B,5
    CPI 5
    JNC B_SUB
    LDA B_TOP
    ORA A
    JZ B_KEYS
    DCR A
    MOV C,A
    MOV A,L
    ADD B
    JMP BOOK_CROSS
BOOK_RIGHT:
    MOV A,L
    MVI B,5
    CPI 5
    JC B_GRID_ADD
    LDA B_MORE
    MOV B,A
    LDA B_TOP
    CMP B
    JNC B_KEYS
    INR A
    MOV C,A
    MOV A,L
    SUI 5
BOOK_CROSS:
    STA B_POS
    MOV A,C
BOOK_TURN:
    STA B_TOP
    LXI H,0
    SHLD AB_PAGE
    MOV A,L
    STA B_COUNT
    STA AB_WARN
    LHLD AB_FIRST
    MOV A,M
    CPI 13
    JZ BOOK_NEXT
    CPI 10
    JNZ BOOK_BAD
; B is printable byte count, 255 marks an invalid line. HL points to
; the terminator. Never look beyond the DO arena even on broken input.
BOOK_NEXT:
    INX H
    SHLD XPTR
    CALL B_DRAIN
    LHLD XPTR
    CALL BOOK_LINE
    SHLD XEND
    MOV A,B
    ORA A
    JZ BOOK_ADVANCE
    CPI 101
    JNC BOOK_INVALID
    CPI 5
    JC BOOK_INVALID
    ; Settings before the first entry are metadata, never dial targets.
    LHLD AB_PAGE
    MOV A,H
    ORA L
    JNZ BOOK_ENTRY
    PUSH B
    LHLD XPTR
    CALL CONFIG_KEY
    POP B
    ORA A
    JNZ BOOK_ADVANCE
BOOK_ENTRY:
    LHLD XEND
    CALL PROFILE
    JNC BOOK_INVALID
    XCHG
    MOV L,A
    MOV H,C
    SHLD AB_MODE
    DCX D
    LDAX D
    CPI 44
    JNZ BOOK_INVALID
    LHLD XPTR
    SHLD AB_NAME
    MVI C,0
BOOK_NAME:
    MOV A,M
    INX H
    DCR B
    CPI 44
    JZ BOOK_DEST
    INR C
    MOV A,C
    CPI 17
    JC BOOK_NAME
    JMP BOOK_INVALID
BOOK_DEST:
    SHLD AB_DEST
    MOV A,C
    ORA A
    JZ BOOK_INVALID
    STA AB_NLEN
    MOV A,B
    SUI 3
    JC BOOK_INVALID
    INR A
    STA AB_LEN
    LXI H,AB_PLEN
    ADD M
    CPI 81
    JNC BOOK_INVALID
    ; Advance the slot (H), rolling into the next page (L) after ten.
    LHLD AB_PAGE
    INR H
    MOV A,H
    CPI 11
    JC BOOK_SLOT
    INR L
    JZ BOOK_BAD
    MVI H,1
BOOK_SLOT:
    SHLD AB_PAGE
    LDA B_TOP
    CMP L
    JNZ BOOK_ADVANCE
    LXI H,B_COUNT
    MOV A,M
    INR M
    CALL B_ADDRESS
    XCHG
    LXI H,AB_NAME
    CALL COPY_NAME
    JMP BOOK_ADVANCE
BOOK_INVALID:
    MVI A,1
    STA AB_WARN
BOOK_ADVANCE:
    LHLD XEND
    MOV A,M
    CPI 26
    JNZ BOOK_NEXT
    LDA AB_PAGE
    STA B_MORE
    CALL B_HAS_FILES
    JNZ B_PAINT
    JMP BOOK_BAD

BOOK_LINE:
    CALL CONFIG_BOUND
    MVI B,0
BOOK_BYTE:
    RST X_LESS
    JNC BOOK_BAD
    MOV A,M
    CPI 32
    JC BOOK_BYTE_END
    CPI 127
    JNC BOOK_MARK
    INR B
    JNZ BOOK_STEP
    ; Overflow leaves a printable byte in A, also rejected by LINE_END.
BOOK_BYTE_END:
    CALL LINE_END
    RZ
BOOK_MARK:
    MVI B,255
BOOK_STEP:
    INX H
    MOV A,L
    ANI 31
    JNZ BOOK_BYTE
    CALL B_DRAIN
    JMP BOOK_BYTE

BOOK_MISSING:
    LXI H,BOOK_CREATE
    JMP BOOK_NOTICE
BOOK_BAD:
    LXI H,BOOK_INVALID_TEXT
BOOK_NOTICE:
    PUSH H
    CALL BOOK_CLEAR
    LXI H,0x0104
    SHLD P_POS
    POP H
    RST X_PRINT
    CALL M_FOOT
    CALL B_WAIT
    JC BOOK_CANCEL
    CPI 27
    JZ BOOK_CLOSE
    JMP BOOK_CANCEL
BOOK_CLEAR:
    LXI H,0x0101
    LXI D,0xfe00
BOOK_ERASE:
    CALL B_DRAIN
    CALL P_ERASE_ROW
    CPI 9
    JC BOOK_ERASE
    RET

BOOK_DRAW:
    CALL BOOK_CLEAR
    MVI C,0
BOOK_DRAW_ONE:
    PUSH B
    MOV A,C
    CALL BOOK_CELL
    INR H
    SHLD P_POS
    MOV A,C
    CALL BOOK_LOAD
    LDA AB_NLEN
    MOV B,A
    LHLD AB_NAME
    CALL P_FIELD
    CALL B_DRAIN
    POP B
    INR C
    LDA B_COUNT
    CMP C
    JNZ BOOK_DRAW_ONE
    CALL P_ROW8
    LXI H,BOOK_FOOT
    RST X_PRINT
    LDA AB_WARN
    ORA A
    JZ BOOK_PAGES
    LXI H,0x1007
    SHLD P_POS
    LXI H,BOOK_SKIPPED
    RST X_PRINT
BOOK_PAGES:
    LXI H,0x1c07
    SHLD P_POS
    LXI H,BOOK_PAGE
    RST X_PRINT
    LDA B_TOP
    CALL BOOK_NUMBER
    MVI A,47
    CALL X_OUT
    LDA B_MORE
    CALL BOOK_NUMBER
    JMP B_KEYS
BOOK_NUMBER:
    INR A
    CPI 100
    JC H_NUMBER
    MVI B,48
BOOK_HUNDRED:
    INR B
    SUI 100
    CPI 100
    JNC BOOK_HUNDRED
    PUSH PSW
    MOV A,B
    CALL X_OUT
    POP PSW
    JMP H_NUMBER
BOOK_LOAD:
    CALL B_ADDRESS
    LXI D,AB_NAME
    JMP COPY_NAME
BOOK_HIGHLIGHT:
    LDA B_POS
    CALL BOOK_CELL
    MVI B,20
    JMP B_INVERT
; Column-major order, 5 rows per column, 40 bytes per LCD line.
BOOK_CELL:
    MVI H,1
    CPI 5
    JC BOOK_ROW
    SUI 5
    MVI H,21
BOOK_ROW:
    MOV L,A
    INR L
    CALL B_TEN
    ADD A
    ADD A
    ADD H
    DCR A
    MOV E,A
    MVI D,254
    RET
BOOK_PREVIEW:
    CALL B_DRAIN
    CALL P_ROW6
    LXI D,0xfec8
    MVI B,7
    CALL P_RANGE
    LDA B_POS
    CALL BOOK_LOAD
    LHLD AB_DEST
    LDA AB_LEN
    MOV B,A
    CPI 41
    JC BOOK_SHORT
    MVI B,37
    CALL P_FIELD
    LXI H,BOOK_DOTS
    RST X_PRINT
    JMP BOOK_MODE
BOOK_SHORT:
    CALL P_FIELD
BOOK_MODE:
    CALL B_DRAIN
    CALL P_ROW7
    LHLD AB_MODE
    MOV A,L
    MOV C,H
    CALL P_PROFILE
    JMP B_READ_KEY
BOOK_KEY:
    POP PSW
    JNC BOOK_CHAR
    CPI 255
    JZ BOOK_CANCEL
    JMP B_KEYS
BOOK_CHAR:
    CPI 27
    JZ BOOK_CLOSE
    CPI 13
    MVI B,1                ; Book walks one entry at a time.
    JNZ B_ARROWS
    ; Only stage the command. Only Enter in Dial sends and commits the new width.
    LHLD AB_MODE
    MOV A,L
    CALL SPLIT_MODE
    STA B_DEFAULT
    MOV A,H
    STA ENC_PICK
    MOV A,B
    STA B_SOURCE
    LDA AB_PLEN
    MOV B,A
    LDA AB_LEN
    ADD B
    STA S_LEN
    MVI A,10
    CALL B_ADDRESS
    XCHG
    LHLD AB_PREFIX
    MOV A,B
    ORA A
    CNZ COPY_BRIDGE
    LHLD AB_DEST
    LDA AB_LEN
    MOV B,A
    CALL COPY_BRIDGE
BOOK_CANCEL:
    CALL BOOK_CLEAR
    MVI A,10
    CALL B_ADDRESS
    LDA S_LEN
    ORA A
    JZ BOOK_EXIT
    CPI 81
    JC BOOK_REPAINT
    MVI A,80
BOOK_REPAINT:
    MOV B,A
    XCHG
    LXI H,0x0106
BOOK_WRITE:
    LDAX D
    MOV C,A
    CALL P_CELL
    INR H
    MOV A,H
    CPI 41
    JNZ BOOK_CONT
    LXI H,0x0107
BOOK_CONT:
    INX D
    CALL B_DRAIN
    DCR B
    JNZ BOOK_WRITE
    JMP BOOK_EXIT
; F8 restores the draft. Esc unwinds the saved labels
; before closing both Book and Dial. No command is transmitted.
BOOK_CLOSE:
    MVI A,255
    STA S_LEN
    CALL BOOK_CLEAR
BOOK_EXIT:
    LHLD XSP
    SPHL
    JMP X_FLOW_LIVE
BOOK_RETURN:
    MVI A,10
    STA P_LOCAL
    ; Both picker rows were erased by BOOK_CLEAR.
    XRA A
    STA B_AUTO
    LDA S_LEN
    CPI 255
    JZ MENU_CLOSE
    JMP DIAL_REDRAW
; Read a suffix ending just before HL. Carry on success. A = profile,
; C = encoding, HL points to the digit, B excludes the encoding letter.
PROFILE:
    DCX H
    MOV A,M
    SUI 48
    CPI 4
    JC PROFILE_BAD
    MVI C,1
    CPI 6
    RC
    MOV A,M
    PUSH H
    LXI H,BOOK_CODES
    MVI C,4
    CALL CODE_INDEX
    POP H
    JNZ PROFILE_BAD
    DCR B
    DCX H
    MOV A,M
    SUI 48
    CPI 4
    RET
PROFILE_BAD:
    ORA A
    RET
BOOK_CODES:
    .text "UMAC"
BOOK_FILE:
    .text "DIAL  DO"
BOOK_HEADER:
    .text "PREFIX="
    .hex 22
BOOK_CREATE:
    .lcd "Create RAM:DIAL.DO in TEXT."
    .hex 00
BOOK_INVALID_TEXT:
    .lcd "Check RAM:DIAL.DO in TEXT."
    .hex 00
BOOK_BUSY:
    .msg " Book busy or low RAM."
    .hex 0d 01
    .WORD DIAL_ROWS
BOOK_SKIPPED:
    .msg "Bad lines"
    .hex 00
BOOK_DOTS:
    .msg "..."
    .hex 00
BOOK_PAGE:
    .msg "Page "
    .hex 00
BOOK_FOOT:
    .msg "Arrows Move Enter Pick F8 Back Esc Close"
    .hex 00
