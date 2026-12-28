; Disk BASIC only. Write one LCD cell without routing via CRT hooks.
; H=column, L=row (both one-based), C=character. The system ROM
; maintains the LCD character mirror and attribute bits at 4560h.
P_CELL:
    XRA A
P_STYLED:
    ; A = 0 for normal cells, 1 for a selected span.
    PUSH B
    MOV B,A
    PUSH D
    PUSH H
    LDA 0xfac7
    PUSH PSW
    LDA 0xf648
    PUSH PSW
    XRA A
    STA 0xfac7
    MOV A,B
    STA 0xf648
    CALL P_LCD
    POP PSW
    STA 0xf648
    POP PSW
    STA 0xfac7
    POP H
    POP D
    POP B
    RET
P_LCD:
    PUSH H
    LXI H,0x4560
    JMP ROM_CALL

P_CLEAR:
    LXI H,0x0101
    LXI D,0xfe00
P_ERASE:
    MVI B,9
P_RANGE:
    MVI C,32
P_NEXT:
    LDAX D
    CMP C
    JZ P_SKIP
    CALL P_CELL
P_SKIP:
    INX D
    INR H
    MOV A,H
    CPI 41
    JC P_NEXT
    MVI H,1
    INR L
    MOV A,L
    CMP B
    JC P_NEXT
    RET

P_START:
    CALL P_CLEAR
P_HEADER_ONLY:
    LXI H,0x0101
    SHLD P_POS
    LXI H,P_HEADER
    RST X_PRINT
    LXI H,0x1d01
    SHLD P_POS
    LDA 0xf65b
    SUI 0x31
    CPI 9
    JC BAUD_INDEX
    MVI A,9
BAUD_INDEX:
    LXI H,BAUD_TABLE
    CALL P_FIVE
    LXI H,0x2301
    SHLD P_POS
    LXI H,0xf65c
    MVI B,3
    CALL P_FIELD
    ; Use the active mode rather than the staged choice.
    LDA MODE
    LXI H,FLOW
    CALL FLOW_EFFECTIVE
    CALL X_OUT
P_MODE:
    LXI H,0x0e01
    SHLD P_POS
    LDA ENC
    MOV C,A
    CALL CURRENT_MODE       ; Z only for PET
    JNZ P_PROFILE
    LDA SHIFT
    ADI 4
; A = profile 0..5, C = encoding for non-PET. X_OUT preserves C.
P_PROFILE:
    CPI 4
    JNC PET_MODE_NAME
    CALL LOOKUP
    MVI B,9
    CALL P_FIELD
    MOV A,C
P_FORMAT:
    LXI H,FORMATS
P_FIVE:
    CALL FIVE_INDEX
    MVI B,5
P_FIELD:
    MOV A,M
    ORA A
    JNZ P_VISIBLE
    DCX H
    MVI A,32
P_VISIBLE:
    CALL X_OUT
    INX H
    DCR B
    JNZ P_FIELD
    RET
FIVE_INDEX:
    MOV E,A
    ADD A
    ADD A
    ADD E
    MOV E,A
    MVI D,0
    DAD D
    RET
P_ENCODING:
    LXI H,0x1701
    SHLD P_POS
    LDA ENC
    JMP P_FORMAT
P_HEADER:
    .text "GTDVI "
    .version
    .hex 0d 0a
P_SHORTCUTS:
    ; Terminal key setup copies fixed-length slices from the same LCD row.
    .text "F5 "
HISTORY_LABEL:
    .text "History  F6 "
MENU_LABEL:
    .text "Menu  F7 "
X_LABEL:
    .text "Files  "
EXIT_NAME:
    .text "F8 Exit  "
    .hex 00

; Keep only the currently applicable shortcuts on the LCD.
UI_HIDE:
    LDA 0xfe28
    CPI 32
    RZ
    LXI H,0x0102
    LXI D,0xfe28
    MVI B,4
    JMP P_RANGE
UI_SHOW:
    LXI H,0x0102
    SHLD P_POS
    LXI H,P_SHORTCUTS
    RST X_PRINT
    ORA A
    RET
X_BEGIN:
    CALL UI_HIDE
    XRA A
    STA P_ACTIVE             ; history or files now owns the LCD
    LXI H,0x0104
    LXI D,0xfe78
    CALL P_ERASE
P_ROW3:
    LXI H,0x0103
    JMP P_SET_POS

; Row seven holds the count of accepted blocks or Z data frames. Increment
; decimal digits in the LCD mirror so a protocol block-number rollover
; does not reset progress. Only changed digits go through the ROM.
X_WAITING:
    CALL Z_PROTOCOL
    JZ Z_WAITING
    LXI H,P_WAIT
    JMP X_PRINT
P_WAIT:
    .hex 0d 0a
    .msg "Blocks 0000"
    .hex 00
X_PROGRESS:
    LXI H,0x0b07
    LXI D,0xfefa
P_DIGIT:
    LDAX D
    CPI 0x39
    JNZ P_INCREMENT
    MVI C,0x30
    CALL P_CELL
    DCX D
    DCR H
    MOV A,H
    CPI 8
    JNC P_DIGIT
    RET
P_INCREMENT:
    INR A
    MOV C,A
    JMP P_CELL

; Keep the final count and result. Never leave an input prompt
; on screen once the keyboard is connected to the host again.
X_RESULT:
    CALL LOCAL_ACTIVE
    JNZ S_RESULT
    PUSH H
    CALL P_LIVE
    CALL B_CLEAR_FOOT
    CALL P_ROW7
    POP H
    JMP X_PRINT

; Advance through one LCD row. Callers provide the serial polling
; window appropriate to the browser, Book, or terminal panel.
P_ERASE_ROW:
    MOV B,L
    INR B
    CALL P_RANGE
    MOV A,L
    RET
P_LIVE:
    LXI H,0x0103
    LXI D,0xfe50
P_LIVE_ROW:
    RST RX_PENDING
    CALL P_ERASE_ROW
    CPI 7
    JC P_LIVE_ROW
    LXI H,0x0104
    SHLD P_POS
    LXI H,P_HOST
    JMP X_PRINT
P_HOST:
    .msg "Live - typing goes to host"
    .hex 00

; Bounded cursor. Row eight is available for the final message.
X_OUT:
    PUSH B
    PUSH H
    LHLD P_POS
    CPI 13
    JZ P_CR
    CPI 10
    JZ P_LF
    CPI 8
    JZ P_BS
    MOV C,A
    MOV A,H
    CPI 41
    JNC P_STORE
    CALL P_CELL
    INR H
    JMP P_STORE
P_BS:
    MOV A,H
    CPI 1
    JZ P_STORE
    DCR H
    JMP P_STORE
P_CR:
    MVI H,1
    JMP P_STORE
P_LF:
    MOV A,L
    CPI 8
    JNC P_STORE
    INR L
P_STORE:
    SHLD P_POS
    POP H
    POP B
    RET

M_FOOT_READY:
    CALL M_FOOT
P_ROW5:
    LXI H,0x0105
    JMP P_SET_POS
P_ROW6:
    LXI H,0x0106
    JMP P_SET_POS
P_ROW7:
    LXI H,0x0107
    JMP P_SET_POS
P_ROW8:
    LXI H,0x0108
P_SET_POS:
    SHLD P_POS
    RET
