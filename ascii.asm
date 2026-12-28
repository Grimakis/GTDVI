; F7 A, unframed text. Borrow the normal F7 state and no packet buffer.
; TELCOM uses FAC6h as the previous input character. X_DONE restores it
; even on disk errors, cancellation and bad names. Never take ownership
; during an active stock F2 download.
A_SELECT:
    LDA 0xfac6
    STA XTRY
    MVI A,65
    STA W_PROTO
    JMP X_SELECTED
A_OPEN:
    LDA XTYPE
    ORA A
    JZ W_OPEN
    LXI H,A_TYPE
    JMP X_DONE

; Z skips NUL, DEL and redundant LF. Carry on CR requests an extra LF.
; Intercept remote Ctrl-Z before the ROM filter discards it.
A_RX:
    CALL B_COMMIT
    LXI H,A_READY
    RST X_PRINT
    XRA A
    STA 0xfac6
    STA XBLOCK
A_POLL:
    ; On manual stop finish only the bytes already queued by TELCOM.
    ; Waiting for silence would never finish on a continuous stream.
    LDA XBLOCK
    ORA A
    JNZ A_COUNT
    CALL A_KEY
    CPI 13
    JNZ A_LIVE
    LDA 0xff86
    INR A                   ; include first pass through A_COUNT
A_COUNT:
    DCR A
    JZ W_VALIDATE
    STA XBLOCK
    JMP A_READ
A_LIVE:
    RST RX_PENDING
    JZ A_POLL
A_READ:
    CALL RECEIVE
    JC X_LOCAL
    CPI 26
    JZ W_VALIDATE
    CALL A_FILTER
    JZ A_POLL
    JNC A_WRITE
    CALL A_STORE
    MVI A,10
A_WRITE:
    CALL A_STORE
    JMP A_POLL
A_FILTER:
    PUSH H
    LXI H,0x56fe
    JMP ROM_CALL
A_STORE:
    MOV C,A
    CALL W_DEVICE
    MOV A,C
    JC W_STORE              ; stack-checked RAM staging
    JMP S_BYTE              ; save-screen writer, XEND through D_FINISH

; Choose speed after opening the source, before the first byte goes out.
; XCRC is the previous source byte across sector boundaries. XBLOCK
; selects a short wait after a CR or a lone LF for slow line editors.
A_TX:
    CALL B_AUTOMATIC
    JZ A_ASK
    CALL M_FOOT_READY
A_ASK:
    LXI H,A_SPEED
    RST X_PRINT
A_CHOOSE:
    CALL B_KEY
    JNC A_TYPED
    CPI 255
    JZ B_BACK_NAME
    CPI 248
    JZ A_NOW
    CPI 249
    MVI A,80
    JZ A_START
    JMP A_CHOOSE
A_NOW:
    MVI A,13
A_TYPED:
    CPI 13
    JZ A_START
    ANI 0xdf
    CPI 80
    JNZ A_CHOOSE
A_START:
    SUI 13
    STA XBLOCK
    CALL B_COMMIT
    XRA A
    STA XCRC
    CALL P_ROW7
    LXI H,A_SENDING
    RST X_PRINT
A_NEXT:
    CALL W_SOURCE
    JZ X_SUCCESS
    MOV C,M
    INX H
    SHLD XPTR
    LDA XCRC
    MOV B,A
    MOV A,C
    CPI 10
    JNZ A_PACE
    MOV A,B
    CPI 13
    JNZ A_PACE
    LDA 0xf65a
    ORA A
    JNZ A_SEND
    ; Suppress only the LF immediately following CR.
    MOV A,C
    STA XCRC
    JMP A_NEXT
A_PACE:
    ; Delay before the next line, never after EOF or within CRLF.
    LDA XBLOCK
    ORA A
    JZ A_SEND
    MOV A,B
    CPI 13
    JZ A_DELAY
    CPI 10
    JNZ A_SEND
A_DELAY:
    MVI B,200
A_WAIT:
    PUSH B
    CALL A_SERVICE
    POP B
    DCR B
    JNZ A_WAIT
A_SEND:
    MOV A,C
    STA XCRC
    RST SEND
    JC X_LOCAL
    CALL A_SERVICE
    JMP A_NEXT

; F7 owns the connection. Drain remote echo locally during upload so
; it cannot fill the ROM queue or escape to the stock display routines.
A_SERVICE:
    CALL A_KEY
    RST RX_PENDING
    RZ
    CALL RECEIVE
    JC X_LOCAL
    JMP A_SERVICE
A_KEY:
    CALL KEY_PENDING
    JZ A_NONE
    CALL READ_KEY
    JC A_NONE
    CPI 27
    JZ X_LOCAL
    RET
; Unlike a packet counter, row seven is an active command prompt.
; Remove it before X_RESULT returns the keyboard to the host.
A_CLOSE:
    LDA XTRY
    STA 0xfac6
    PUSH H
    LXI H,0x0107
    LXI D,0xfef0
    MVI B,8
    CALL P_RANGE
    POP H
    RET
A_BUSY:
    .hex 0d 0a
    .msg "Stop TELCOM Down first"
    .hex 00
A_TYPE:
    .hex 0d 0a
    .msg "ASCII needs a .DO file"
    .hex 00
A_READY:
    .hex 0d 0a
    .lcd "Receiving   Enter Save   Esc Discard"
    .hex 00
A_SPEED:
    .hex 0d 0a
    .lcd "F1 Send  F2 Paced"
    .hex 00
A_SENDING:
    .lcd "Sending ASCII              Esc Cancel"
    .hex 00
