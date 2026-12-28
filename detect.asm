; Hold only a possible hex ZRQINIT (type, flags and CRC all zero).
; Release the exact prefix on mismatch or a short inter-byte timeout.
; The detector never initiates a transfer or chooses a local path.
ZD_IDLE:
    ; When the UART is idle, spend the rest of this bounded burst
    ; draining the display. Keep the ROM ISR running between writes.
    LDA Q_COUNT
    ORA A
    JZ ZD_TIMEOUT
    RST RX_PENDING
    CALL TX_POLL
    JMP BYTE_DONE
ZD_TIMEOUT:
    LDA ZD_COUNT
    ORA A
    RZ
    LXI H,ZD_TICKS
    DCR M
    RNZ
    JMP ZD_FLUSH
ZD_INPUT:
    MOV C,A
    LDA ZD_COUNT
    ORA A
    JNZ ZD_COMPARE
    MOV A,C
    CPI 42
    JNZ DECODE
    ; Files and Book own the LCD. Never open a nested transfer prompt.
    LDA B_ACTIVE
    ORA A
    JNZ ZD_PLAIN
    CALL LOCAL_ACTIVE
    JZ ZD_CHECK
    CPI 6
    JNZ ZD_PLAIN
ZD_CHECK:
    CALL H_ACTIVE
    JNZ ZD_PLAIN
    LDA 0xf65c
    CPI 56
    JNZ ZD_PLAIN
    XRA A
ZD_COMPARE:
    CPI 19
    JZ ZD_LF
    MOV E,A
    MVI D,0
    LXI H,ZD_REQUEST
    DAD D
    MOV A,C
    CMP M
    JNZ ZD_MISS
    LXI H,ZD_COUNT
    INR M
    MVI A,128
    STA ZD_TICKS
    RET
ZD_LF:
    MOV A,C
    ANI 127
    CPI 10
    JNZ ZD_MISS
    XRA A
    STA ZD_COUNT
    MVI A,6
    LXI H,ZD_TEXT
    JMP MENU_RENDER
ZD_MISS:
    PUSH B
    CALL ZD_FLUSH
    POP B
ZD_PLAIN:
    MOV A,C
    JMP DECODE
ZD_FLUSH:
    LDA ZD_COUNT
    ORA A
    RZ
    MOV B,A
    XRA A
    STA ZD_COUNT
    LXI H,ZD_REQUEST
ZD_REPLAY:
    ; Direct glyphs stay in the option bank. Allow UART interrupts
    ; between bytes generated without returning to the input loop.
    RST RX_PENDING
    PUSH B
    PUSH H
    MOV A,M
    CALL DECODE
    POP H
    POP B
    INX H
    DCR B
    JNZ ZD_REPLAY
    RET
ZD_REQUEST:
    .hex 2a 2a 18 42
    .text "00000000000000"
    .hex 0d
ZD_TEXT:
    .msg "ZMODEM receive request"
    .hex 0d
    .lcd "F1 Receive   F8 Dismiss"
    .hex 00
ZD_KEY:
    MOV A,C
    ANI 0xdf
    CPI 82
    JNZ ASCII_ARROW
    XRA A
    STA P_LOCAL
    INR A
    STA ZD_ACCEPT
    XRA A
    STA UI_PARENT
    CALL TRANSFER
    XRA A
    STA ZD_ACCEPT
    RET
ZD_OPEN:
    CALL B_BITS
    CALL M_FOOT_READY
    MVI A,82
    STA XDIR
    MVI A,90
    JMP W_SELECT
