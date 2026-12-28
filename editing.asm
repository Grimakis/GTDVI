; CSI b repeats the last translated glyph, without reapplying a charset.
REPEAT_GLYPH:
    LDA GLYPH
    ORA A
    RZ
    MOV C,A
REP_LOOP:
    ; Repeated glyphs can keep the decoder busy for an entire burst.
    CALL RTS_POLL
    ; Direct glyphs stay in the option bank. Allow UART interrupts
    ; between bytes generated without returning to the input loop.
    RST RX_PENDING
    PUSH B
    MOV A,C
    CALL PRINT_GLYPH
REP_NEXT:
    POP B
    DCR B
    JNZ REP_LOOP
    RET

; Search the same stop bitmap as HTS/TBC. Clamp even very large counts.
TAB_FORWARD:
    MVI D,1
    JMP COUNTED_TAB
TAB_BACKWARD:
    MVI D,255
COUNTED_TAB:
    MOV C,H
TAB_AGAIN:
    CALL H_SERVICE
    MOV A,C
    ADD D
    ORA A
    JZ TAB_FOUND
    MOV E,A
    LDA 0xf63c
    CMP E
    JC TAB_FOUND
    MOV A,E
    MOV C,A
    PUSH B
    PUSH D
    CALL TAB_BIT
    ANA M
    POP D
    POP B
    JZ TAB_AGAIN
    DCR B
    JNZ TAB_AGAIN
TAB_FOUND:
    LHLD 0xf639
    MOV H,C
    JMP SET_CURSOR

; Whole-line operations share the DVI insert/delete primitives. For partial
; regions, pair the operations at opposite ends to protect the lower rows.
PAN_UP:
    MVI C,83
    JMP PAN
PAN_DOWN:
    MVI C,84
PAN:
    PUSH H
    LDA REGION_TOP
    MOV L,A
    JMP LINES
INSERT_LINES:
DELETE_LINES:
    RST RX_PENDING          ; yield after CSI dispatch before line edits
    PUSH H
LINES:
    LDA REGION_TOP
    CMP L
    JC LINE_DEC
    JNZ END_SCROLL
LINE_DEC:
    CALL REGION_END
    MOV D,A
    SUB L
    JC END_SCROLL
    INR A
    CMP B
    JNC LINE_RUN
    MOV B,A
LINE_RUN:
    PUSH B
    PUSH H
    PUSH D
    MOV A,C
    CPI 76
    JZ LINE_INSERT
    CPI 84
    JZ LINE_INSERT
    CPI 83
    JNZ LINE_DELETE
    PUSH H
    CALL H_CAPTURE
    POP H
LINE_DELETE:
    MOV A,L
    CALL DELETE_AT
    POP D
    RST LAST_ROW
    CMP D
    JZ LINE_NEXT
    MOV A,D
    CALL INSERT_AT
    JMP LINE_NEXT
LINE_INSERT:
    POP D
    RST LAST_ROW
    CMP D
    JZ LINE_AT
    MOV A,D
    CALL DELETE_AT
LINE_AT:
    POP H
    PUSH H
    MOV A,L
    CALL INSERT_AT
LINE_NEXT:
    POP H
    POP B
    DCR B
    JNZ LINE_RUN
    JMP END_SCROLL

; ICH, DCH and ECH. Use the active live row if history is enabled. Otherwise
; borrow exactly one packed row below SP, checked against BASIC's file end.
; No editing of the frozen CRT while history is on screen.
EDIT_CELLS:
    MOV A,C
    STA E_OP
    MOV A,H
    DCR A
    STA E_START
    LDA 0xf63c
    INR A
    SUB H
    CMP B
    JC E_CLIPPED
    MOV A,B
E_CLIPPED:
    STA E_COUNT
    PUSH H
    LDA H_CAP
    ORA A
    JNZ E_MIRROR
    LXI H,E_ROW            ; BASIC input line, below the Files and Book cache
    SHLD E_BUF
    CALL H_READ_ROW
    JC E_RETURN
    JMP E_READY
E_MIRROR:
    LDA 0xf639
    CALL H_LINE
    SHLD E_BUF
E_READY:
    LDA E_START
    MOV B,A
    LDA 0xf63c
    SUB B
    MOV C,A
    LDA E_OP
    CPI 64
    JNZ E_SHORT
    LDA 0xf63c
    DCR A
    MOV B,A                 ; insert copies from the right
    JMP E_LOOP
E_SHORT:
    CPI 88
    JNZ E_LOOP
    LDA E_COUNT
    MOV C,A
E_LOOP:
    ; B is the zero-based destination. C counts remaining cells.
    ; Addresses and counts are limited to the current row.
    CALL H_SERVICE
    LDA E_OP
    CPI 88
    JZ E_FILL
    CPI 64
    LDA E_COUNT
    JZ E_RIGHT
    ADD B
    MOV D,A
    LDA 0xf63c
    CMP D
    JC E_FILL
    JZ E_FILL
    MOV A,D
    JMP E_COPY
E_RIGHT:
    MOV D,A
    MOV A,B
    SUB D
    JC E_FILL
    MOV D,A
    LDA E_START
    CMP D
    MOV A,D
    JC E_COPY
    JNZ E_FILL
E_COPY:
    CALL PET_COPY_SOURCE
    CALL E_LOCATE
    MOV H,M
    MOV L,A
    LDAX D
    ANA L
    MOV L,A
    JMP E_WRITE
E_FILL:
    CALL PET_FILL_SOURCE
    LXI H,0x2000
E_WRITE:
    PUSH B
    MOV A,B
    MOV B,H
    MOV C,L
    CALL E_LOCATE
    MOV M,B
    MOV H,A
    MOV A,C
    ORA A
    POP B
    MOV A,H
    JNZ E_MARK
    CMA
    MOV H,A
    LDAX D
    ANA H
    JMP E_SET
E_MARK:
    LDAX D
    ORA H
E_SET:
    STAX D
    LDA E_OP
    CPI 64
    JZ E_PREV
    INR B
    JMP E_CONTINUE
E_PREV:
    DCR B
E_CONTINUE:
    DCR C
    JNZ E_LOOP
    LDA H_VIEW
    ORA A
    JNZ E_RETURN
    ; Give the UART an interrupt window between direct DVI command
    ; groups, including the transitions into and out of row painting.
    CALL H_PAINT_START
    RST RX_PENDING
    LDA 0xf639
    STA H_ROW
    LHLD E_BUF
    CALL H_PAINT
    RST RX_PENDING
    CALL H_PAINT_END
    RST RX_PENDING
    CALL H_RESTORE_STYLE
E_RETURN:
    POP H
    JMP SET_CURSOR

; A = column index. Return HL = character, DE = packed style byte,
; A = style mask. Preserve both iteration registers.
E_LOCATE:
    PUSH B
    MOV C,A
    ANI 7
    MOV B,A
    INR B
    MVI A,1
E_MASK:
    RRC
    DCR B
    JNZ E_MASK
    MOV B,A
    MOV A,C
    RRC
    RRC
    RRC
    ANI 15
    ADI 80
    MOV E,A
    MVI D,0
    LHLD E_BUF
    PUSH H
    DAD D
    XCHG
    POP H
    MOV A,B
    MVI B,0
    DAD B
    POP B
    RET
