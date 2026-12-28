; F6 P. Screen and history use the Save row walker with H_WORK's
; transient row and serial FIFO. Only session echo needs resident state.
PR_MENU:
    LDA PR_CR
    CPI 255
    LXI H,PR_FAILED
    JZ PR_PAGE
    LDA PR_ON
    ORA A
    LXI H,PR_OFF_TEXT
    JZ PR_PAGE
    LXI H,PR_ON_TEXT
PR_PAGE:
    MVI A,7
    JMP MENU_RENDER
PR_KEY:
    MOV A,C
    ANI 0xdf
    CPI 69
    JZ PR_TOGGLE
    CPI 83
    JZ PR_SCREEN
    CPI 72
    JNZ ASCII_ARROW
    LDA H_CAP
    ORA A
    LXI H,S_DISABLED
    JZ PR_PAGE
    MVI A,9
    JMP PR_PRINT
PR_SCREEN:
    MVI A,8
PR_PRINT:
    STA P_LOCAL
    LDA H_VIEW
    ORA A
    JNZ S_FROZEN
    LDSI 0
    XCHG
    CALL H_WORK
    JNC S_QUEUE
    LXI H,PR_LOW
    JMP PR_PAGE
PR_START:
    LXI H,0x0104
    LXI D,0xfe78
    CALL P_ERASE
    CALL P_ROW7
    LXI H,PR_WORKING
    RST X_PRINT
    JMP S_ROWS
PR_FINISH:
    LXI H,PR_OK
    JMP X_DONE

; S_LINE expects BC and HL intact. Stop before a full serial FIFO
; stalls incoming data. Esc cancels even during a long printer busy.
PR_BYTE:
    PUSH B
    PUSH H
    MOV C,A
    MVI A,10
    STA XCRC                ; no packet engine active in this frame
    MVI B,250
PR_WAIT:
    CALL H_SERVICE
    PUSH B
    CALL KEY_PENDING
    JZ PR_IDLE
    CALL READ_KEY
    JC PR_IDLE
    CPI 27
    JZ X_LOCAL
PR_IDLE:
    POP B
    LHLD H_WRITE
    CALL H_QNEXT
    XCHG
    LHLD H_READ
    RST X_EQUAL
    LXI H,PR_TRAFFIC
    JZ X_DONE
    CALL PR_SEND
    JZ PR_SENT
    DCR B
    JNZ PR_WAIT
    LXI H,XCRC
    DCR M
    JNZ PR_WAIT
    LXI H,PR_BUSY
    JMP X_DONE
PR_SENT:
    POP H
    POP B
    RET

; Echo follows decoded text, not raw escape sequences or F7 packets.
; P at the right of the LCD header indicates echo. ! means auto-stop.
PR_TOGGLE:
    XRA A
    STA PR_CR
    LDA PR_ON
    XRI 1
    STA PR_ON
    MVI C,32
    JZ PR_MARK
    MVI C,80
PR_MARK:
    LXI H,0x2801
    CALL P_CELL
    JMP PR_MENU
PR_TAP:
    PUSH PSW
    PUSH B
    PUSH D
    PUSH H
    MOV C,A
    LDA PR_ON
    ORA A
    JZ PR_RETURN
    MOV A,C
    CPI 13
    JZ PR_NEWLINE
    LDA PR_CR
    MOV B,A
    XRA A
    STA PR_CR
    MOV A,C
    CPI 10
    JNZ PR_GRAPHIC
    MOV A,B
    ORA A
    JNZ PR_RETURN
PR_NEWLINE:
    MOV A,C
    CPI 13
    JNZ PR_PAIR
    STA PR_CR
PR_PAIR:
    MVI C,13
    CALL PR_LIVE
    JNZ PR_STOP
    MVI C,10
    JMP PR_OUTPUT
PR_GRAPHIC:
    CPI 9
    JZ PR_OUTPUT
    CPI 32
    JC PR_RETURN
PR_OUTPUT:
    CALL PR_LIVE
    JZ PR_RETURN
PR_STOP:
    XRA A
    STA PR_ON
    DCR A
    STA PR_CR
    LXI H,0x2801
    MVI C,33
    CALL P_CELL
PR_RETURN:
    POP H
    POP D
    POP B
    POP PSW
    RET
PR_LIVE:
    MVI B,200
PR_RETRY:
    ; Leave room in the 64-byte ROM receive buffer for a slow device.
    LDA 0xff86
    CPI 32
    JNC PR_OVERRUN
    CALL PR_SEND
    RZ
    RST RX_PENDING
    DCR B
    JNZ PR_RETRY
PR_OVERRUN:
    MVI A,1
    ORA A
    RET

; Same ready bits and data/strobe sequence as the US ROM at 6D3Fh.
; The ROM loops indefinitely on BUSY. Poll once instead and keep E8 bit
; zero set (option bank) throughout this interrupt-masked transaction.
; Never forward host escape or printer-control bytes. Z means accepted.
PR_SEND:
    IN 0xbb
    ANI 6
    CPI 2
    RNZ
    MOV A,C
    CALL PR_ASCII
    OUT 0xb9
    LDA 0xff45
    ORI 3
    OUT 0xe8
    ANI 0xfd
    OUT 0xe8
    XRA A
    RET

; Shared with ASCII .DO snapshots. Preserve the row pointer and count.
PR_ASCII:
    CPI 127
    RC
    CPI 0xf1
    JZ PR_HORIZ
    CPI 0xf5
    JZ PR_VERT
    CPI 0xe7
    JC PR_OTHER
    CPI 0xf0
    JC PR_BLOCK
    CPI 0xfb
    JNC PR_OTHER
    MVI A,43
    RET
PR_HORIZ:
    MVI A,45
    RET
PR_VERT:
    MVI A,124
    RET
PR_BLOCK:
    MVI A,35
    RET
PR_OTHER:
    MVI A,63
    RET

PR_OFF_TEXT:
    .lcd "Printer   Echo off"
    .hex 0d 01
    .WORD PR_ACTIONS
PR_ON_TEXT:
    .lcd "Printer   Echo on"
    .hex 0d
PR_ACTIONS:
    .lcd "F1 Screen           F2 History"
    .hex 0d 02
    .WORD S_ACTION_ROWS
    .WORD PR_ECHO_ROW
PR_ECHO_ROW:
    .msg "F3 Toggle echo"
    .hex 0d 0d 01
    .WORD MENU_FOOTER
PR_FAILED:
    .msg "Echo stopped. Check printer or speed."
    .hex 0d
    .lcd "F3 Retry   F1 Screen   F2 History"
    .hex 0d 0d 0d 01
    .WORD MENU_FOOTER
PR_LOW:
    .msg "Not enough RAM to print."
    .hex 0d 0d 0d 0d 01
    .WORD MENU_FOOTER
PR_WORKING:
    .msg "Printing... Esc Cancel"
    .hex 00
PR_OK:
    .msg "Sent to printer"
    .hex 00
PR_BUSY:
    .msg "Stopped. Printer not ready"
    .hex 00
PR_TRAFFIC:
    .msg "Stopped. Receive buffer full"
    .hex 00
