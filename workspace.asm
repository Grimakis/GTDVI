; One descending allocation per transfer. XSP is the saved unwind point.
; Z has a 16-byte header. Y, Z and K share four 10-byte send descriptors.
; Kermit starts with two 96-byte areas and grows one after device selection.
; Classic X needs no packet page unless its peer switches to STX.
; W_ALLOC takes DE = negative byte count, returns the new SP in HL.
; The caller installs it with SPHL after the return address is popped.
W_ALLOC:
    LHLD XSP
    DAD D
    JNC X_MEMORY
    SHLD W_LIMIT
    LHLD 0xfbb6
    CALL W_DEVICE
    JNC W_DISK_FLOOR
    LDA XSEEN
    CPI 1
    JNZ W_CHECK
    LHLD XPTR
    JMP W_CHECK
W_DISK_FLOOR:
    LDA D_PAGE
    ADI 5
    MOV H,A
    MVI L,0
W_CHECK:
    LXI D,256
    DAD D
    JC X_MEMORY
    XCHG
    LHLD W_LIMIT
    RST X_LESS
    JC X_MEMORY
    RET
W_ERROR:
    CALL LOCAL_ACTIVE
    JNZ X_DONE
    LDA BATCH_ACTIVE
    ORA A
    JNZ X_STOP
    JMP X_DONE
W_PADDING:
    LXI B,128
    LDA W_LAST
    CPI 8
    RNZ
    LXI B,1024
    RET

; CRC and sequence have passed. Stream only the accepted bytes into
; the same RAM / half-sector writer used by ZMODEM.
W_ACCEPT:
    LDA Y_PHASE
    CPI 1
    JZ Y_PARSE
    ORA A
    JZ W_DATA
    CALL Y_REMAIN
    JZ X_INVALID
    MVI A,3
    STA Y_PHASE
    ; Account once per accepted YMODEM block, after the sequence check.
    ; W_PADDING returns its full size in BC. Only a borrow from a zero
    ; high byte means the verified packet extends past the advertised EOF.
    CALL W_PADDING
    DSUB
    JNC W_COUNTED
    LXI D,Y_HIGH
    LDAX D
    ORA A
    JZ W_FINAL
    DCR A
    STAX D
W_COUNTED:
    SHLD Y_LEFT
    JMP W_DATA
W_FINAL:
    XCHG                    ; DE = remaining length minus block size
    LHLD XNEXT
    DAD D
    SHLD XNEXT
    CALL Y_CLEAR
W_DATA:
    CALL W_DEVICE
    JC W_COPY_START
    CALL D_AT_END
    JZ X_INVALID
W_COPY_START:
    XRA A
    STA XREJECT
    ; D_ACCEPT reuses XNEXT. Retain the end of the validated packet.
    LHLD XNEXT
    SHLD W_END
    LHLD W_LIMIT
W_LOOP:
    XCHG
    LHLD W_END
    RST X_EQUAL
    XCHG
    JZ X_ACCEPTED
    CALL W_DEVICE
    JC W_WRITE
    CALL D_AT_END
    JNZ W_WRITE
    CALL Y_PROTOCOL
    JZ X_INVALID
    MOV A,M
    ORA A
    JZ W_SKIP
    CPI 26
    JNZ X_INVALID
W_SKIP:
    INX H
    JMP W_LOOP
W_WRITE:
    MOV A,M
    INX H
    PUSH H
    CALL W_STORE
    POP H
    JMP W_LOOP

; Gather across sector boundaries once. Keep the source cursor separate
; from the replay cursor until the peer ACKs the cached packet.
W_FILL:
    LHLD W_LIMIT
    LXI B,1024
W_GATHER:
    PUSH H
    PUSH B
    CALL W_SOURCE
    POP B
    POP D
    JZ W_SHORT
    ; Copy the smaller of the current span and remaining packet.
    ; D_LOAD is never called while the replay cursor is in use.
W_TAKE:
    MOV A,M
    STAX D
    INX D
    INX H
    DCX B
    MOV A,B
    ORA C
    JZ W_FULL
    PUSH D
    XCHG
    LHLD XEND
    RST X_EQUAL
    XCHG
    POP D
    JNZ W_TAKE
    SHLD XPTR
    XCHG
    JMP W_GATHER
W_SHORT:
    LHLD W_LIMIT
    RST X_EQUAL
    JZ X_SEND_EOT
    JMP W_CACHE_DATA
W_FULL:
    SHLD XPTR
W_CACHE_DATA:
    XCHG
    MVI A,8
    STA W_SIZE
W_CACHE:
    PUSH H
    LHLD XPTR
    SHLD W_SRC
    LHLD XEND
    SHLD W_END
    POP H
    SHLD XEND
    LHLD W_LIMIT
    SHLD XPTR
    SHLD XSTART
    CALL X_RESET_TRIES
    JMP X_RESEND
W_SENT:
    LHLD W_SRC
    SHLD XPTR
    LHLD W_END
    SHLD XEND
    LDA Y_PHASE
    CPI 4
    JZ Y_WAIT_DATA
    CPI 5
    JZ X_SUCCESS
    JMP W_NEXT

; The Z header follows its 1 KiB payload. Batch queues use XSP - 40.
W_METADATA:
    LHLD W_LIMIT
    INR H
    INR H
    INR H
    INR H
    RET
