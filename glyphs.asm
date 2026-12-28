; CP437 is at 0080h, indexed directly by the original high byte.
; Only B0..B2 and DB..DF need the block contrast rule. B2 alone
; inverts the texture before applying the current ink.
MAP_CELL:
    MOV L,A
    MVI H,0
    MOV C,M
    CPI 0xb0
    JC DRAW_CELL
    CPI 0xb3
    JC SHADE
    CPI 0xdb
    JC DRAW_CELL
    CPI 0xe0
    JNC DRAW_CELL
SHADE:
    CPI 0xb2
    MVI A,0
    JNZ BLOCK_INK
    INR A
BLOCK_INK:
    MOV B,A
    LDA COLOR
    ANI 5
    JNZ CELL_PLAIN
    LDA VIDEO
    CPI DVI_INVERSE
    JNZ CELL_PLAIN
    MOV A,B
    XRI 1
    JMP CELL_FLAG
CELL_PLAIN:
    MOV A,B
CELL_FLAG:
    ORA A
    JZ DRAW_CELL
    PUSH B
    CALL FLIP_CELL
    POP B
    CALL DRAW_CELL
    RST RX_PENDING          ; service RX between the glyph and inverse restore
    ; Restore the logical ink even when the CRT is frozen.
FLIP_CELL:
    LDA VIDEO
    XRI 1                   ; ESC p <-> ESC q
    JMP SGR_APPLY

; C is a display byte, never a control. The DVI and live history mirror
; both see the effective video attribute, including any local reversal.
DRAW_CELL:
    LHLD 0xf639
    LDA 0xf63c
    CMP H
    JNZ DIRECT_CELL
    LDA MODE
    CPI 1
    JZ CELL_ROM
    JNC VT_EDGE
    MOV A,C                  ; printer echo consumes A, not C
    CALL PR_TAP
    ; Suppress firmware scroll at the right margin, even on physical row 25.
    LDA WRAP
    STA PENDING
    LDA H_CAP
    ORA A
    JZ CELL_EDGE
    PUSH B
    CALL H_PUT_INK
    POP B
    LDA H_VIEW
    ORA A
    RNZ
CELL_EDGE:
    MVI A,86
    CALL H_ESCAPE
    ; An inverse block at the right edge can require five PPI writes
    ; with interrupts masked. Give the UART a window before the glyph.
    CALL H_SERVICE
    MOV A,C
    CALL H_OUT
    MVI A,87
    CALL H_ESCAPE
    LHLD 0xf639
    JMP REAL_CURSOR
