; Evaluate possible SGR parameters as they arrive, but commit only on 'm'.
; This also accepts foreground + background RGB lists beyond eight fields.
; Bits 0..3 hold explicit inverse, dark ink, colored paper and bright ink.
; SGR_GROUP holds remaining RGB components, 4 for an index, 255 for
; a selector, 254 to skip colon subparameters or 253 to reject the tail.
; D distinguishes a colon from the end of a parameter. All subparameters
; occupy one tokenizer slot, so a colon group can never become a CUP.
SGR_COLON:
    MVI A,1
    STA CSI_EXTRA
    MOV D,A
    CALL SGR_VALUE
    LHLD PARAM_PTR
    MVI M,0
    RET
SGR_ACCUMULATE:
    MVI D,0
SGR_VALUE:
    LHLD PARAM_PTR
    MOV B,M
    LDA SGR_GROUP
    ORA A
    JZ SGR_FIELD
    CPI 255
    JZ SGR_KIND
    CPI 253
    RZ
    CPI 254
    JZ SGR_IGNORE
    CPI 4
    JZ SGR_PALETTE
    ; Quantize RGB into three bits. Keep the last three components when
    ; the colon form includes an optional color-space slot.
    MOV A,B
    CPI 64
    LDA RGB_MASK
    RAL
    XRI 1
    ANI 7
    STA RGB_MASK
    MOV B,A
    LXI H,SGR_GROUP
    DCR M
    RNZ
    MOV A,D
    ORA A
    JZ SGR_RGB
    INR M
    RET
SGR_RGB:
    LDA EXT_KIND
    CPI 58
    RZ
    CPI 48
    MOV A,B
    JZ SGR_BACKGROUND
    ORA A
    JZ SGR_LIGHT
    JMP SGR_TONE
SGR_PALETTE:
    CALL SGR_IGNORE
    LDA EXT_KIND
    CPI 58                   ; no underline color on the DVI
    RZ
    CPI 48
    MOV A,B
    JZ SGR_INDEX_BG
    CPI 8
    JC SGR_TONE
    CPI 16
    JC SGR_LIGHT
    CPI 232
    JNC SGR_GRAY
    SUI 16                   ; 6 x 6 x 6 cube, green index in the middle
SGR_CUBE:
    CPI 36
    JC SGR_GREEN
    SUI 36
    JMP SGR_CUBE
SGR_GREEN:
    CPI 6
    JC SGR_DARK
    JMP SGR_LIGHT
SGR_GRAY:
    CPI 244
    JC SGR_DARK
    JMP SGR_LIGHT
SGR_INDEX_BG:
    CPI 16
    JZ SGR_BLACK
    CPI 232
    JC SGR_BACKGROUND
    CPI 238
    JC SGR_BLACK
SGR_BACKGROUND:
    ORA A
    JZ SGR_BLACK
    JMP SGR_PAPER
SGR_KIND:
    XRA A
    STA RGB_MASK
    MOV A,B
    CPI 5
    MVI A,4
    JZ SGR_SKIP
    MOV A,B
    CPI 2
    MVI A,3
    JZ SGR_SKIP
    MOV A,D
    ORA A
    JNZ SGR_IGNORE
    MVI A,253
    JMP SGR_SKIP
SGR_IGNORE:
    MOV A,D
    ORA A
    JZ SGR_SKIP
    MVI A,254
SGR_SKIP:
    STA SGR_GROUP
    RET
SGR_FIELD:
    MOV A,B
    CPI 38
    JZ SGR_EXT
    CPI 48
    JZ SGR_EXT
    CPI 58
    JZ SGR_EXT
    MOV A,D
    ORA A
    JNZ SGR_IGNORE
SGR_CODE:
    MOV A,B
    ORA A
    JZ SGR_STORE
    CPI 1
    JZ SGR_BOLD
    CPI 7
    JZ SGR_INVERSE
    CPI 22
    JZ SGR_NORMAL
    CPI 27
    JZ SGR_POSITIVE
    CPI 30
    RC
    CPI 38
    JC SGR_INK
    CPI 39
    JZ SGR_LIGHT
    CPI 40
    JZ SGR_BLACK
    CPI 48
    JC SGR_PAPER
    CPI 49
    JZ SGR_BLACK
    CPI 90
    RC
    JZ SGR_DARK
    CPI 98
    JC SGR_LIGHT
    CPI 100
    RC
    CPI 108
    JC SGR_PAPER
    RET
SGR_EXT:
    STA EXT_KIND
    MVI A,255
    JMP SGR_SKIP
SGR_INK:
    ; Black, red, blue and magenta have the least green luminance.
    SUI 30
SGR_TONE:
    ANI 2
    JNZ SGR_LIGHT
SGR_DARK:
    LDA SGR_PENDING
    ORI 2
    JMP SGR_STORE
SGR_LIGHT:
    LDA SGR_PENDING
    ANI 253
    JMP SGR_STORE
SGR_BLACK:
    LDA SGR_PENDING
    ANI 251
    JMP SGR_STORE
SGR_PAPER:
    LDA SGR_PENDING
    ORI 4
    JMP SGR_STORE
SGR_BOLD:
    LDA SGR_PENDING
    ORI 8
    JMP SGR_STORE
SGR_NORMAL:
    LDA SGR_PENDING
    ANI 247
    JMP SGR_STORE
SGR_INVERSE:
    LDA SGR_PENDING
    ORI 1
    JMP SGR_STORE
SGR_POSITIVE:
    LDA SGR_PENDING
    ANI 254
SGR_STORE:
    STA SGR_PENDING
    RET

ATTRIBUTES:
    CALL SGR_ACCUMULATE
    LDA SGR_PENDING
    STA COLOR
    MOV B,A
    ANI 5
    JNZ SGR_MARK
    MOV A,B
    ANI 10
    CPI 2
    MVI A,DVI_NORMAL
    JNZ SGR_APPLY
SGR_MARK:
    MVI A,DVI_INVERSE
SGR_APPLY:
    LXI H,VIDEO
    CMP M
    RZ
    MOV M,A
; ESC p/q sets or clears inverse. Keep the frozen history page untouched.
SET_INK:
    MOV C,A
    LDA H_VIEW
    ORA A
    RNZ
    MOV A,C
    JMP H_ESCAPE
