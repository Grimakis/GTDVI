; The launcher and CALL 63012 both enter the same switcher.
START:
    MOV A,H
    CPI 0xa5
    JNZ SHOW_MENU
    MOV A,L
    CPI 6
    JZ DIRECT_SESSION
    JMP SHOW_MENU
LOW_MEMORY:
    .text "Not enough RAM to start GTDVI."
    .hex 0d 0a 00
OFFER_TERMINAL:
    CALL READ_CONFIG
    LXI H,START_TEXT
    CALL PRINT
    LDA CFG_MODE
    CALL LOOKUP
    CALL PRINT
    LXI H,SERIAL_LABEL
    CALL PRINT
    LXI H,CFG_STAT
    CALL PRINT
    LXI H,NEW_LINE
    JMP PRINT
; A is a validated profile (0..5). Both PET labels are for the picker.
LOOKUP:
    LXI H,CRT_MODE_NAMES
INDEX_OK:
    ADD A
    MOV E,A
    MVI D,0
    DAD D
    XCHG
    LHLX
    RET
START_TEXT:
    .text "T  Start terminal  "
    .hex 00
MIX_LABEL:
    .text "PET MIX"
    .hex 00
; Reverse-order table of C letters. Z on match, C = zero-based code.
CODE_INDEX:
    DCR C
    RM
    CMP M
    INX H
    JNZ CODE_INDEX
    RET
