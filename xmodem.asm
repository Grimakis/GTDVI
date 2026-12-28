; XMODEM and YMODEM share block framing, retries and the C handshake.
; ZMODEM also uses X_CRC16 for the same CRC16 polynomial.
X_CONTROL:
    CALL X_READ
    RC
    CPI 24
    JNZ X_NORMAL
    LDA XCAN
    ORA A
    JNZ X_LOCAL
    MVI A,1
    STA XCAN
    MVI A,2
    JMP X_CONTROL
X_NORMAL:
    MOV C,A
    XRA A
    STA XCAN
    MOV A,C
    RET

X_RESET_TRIES:
    MVI A,10
    STA XTRY
    RET
X_RETRY:
    LDA XTRY
    DCR A
    STA XTRY
    RNZ
X_FAIL:
    LXI H,X_FAILED
    JMP X_STOP

; CRC-16/XMODEM, polynomial 1021h, initial value zero.
; HL holds the running CRC or an 8-bit checksum in L.
X_UPDATE:
    MOV E,A
    LDA XCRC
    ORA A
    MOV A,E
    JZ X_SUM
; Fold all eight polynomial steps with no table. For x = H XOR byte,
; t = x XOR (x >> 4), new CRC = (L << 8) XOR t XOR (t << 5)
; XOR (t << 12). Preserve E for ZMODEM and BC for the block counts.
X_CRC16:
    XRA H
    MOV H,A
    RLC
    RLC
    RLC
    RLC
    MOV D,A
    ANI 15
    XRA H
    MOV H,A                 ; t
    XRA D
    ANI 240                 ; t << 4
    XRA L
    MOV L,A                 ; partial high byte
    MOV A,H
    RRC
    RRC
    RRC
    MOV D,A                 ; t rotated left five
    ANI 224
    XRA H
    MOV H,A                 ; final low byte
    MOV A,D
    ANI 31
    XRA L
    MOV L,H
    MOV H,A
    RET
X_SUM:
    ADD L
    MOV L,A
    RET

X_RECEIVE:
    CALL M_PROTOCOL
    JZ M_NEXT
    CPI 65
    JZ A_RX
    CPI 75
    JZ K_READY
    CPI 89
    JZ Y_READY
    CPI 90
    JZ Z_RX_OPEN
    CALL X_WAITING
    MVI A,1
    STA XBLOCK
    STA XCRC
    CALL X_RESET_TRIES
X_REQUEST:
    MVI A,0x43
    RST SEND
    MVI A,4
    CALL X_CONTROL
    JNC X_HEADER
    CALL X_RETRY
    MOV C,A
    LDA W_PROTO
    ORA A
    JNZ X_REQUEST
    MOV A,C
    CPI 7
    JNZ X_REQUEST
    XRA A
    STA XCRC
    JMP X_NAK
X_BAD_BLOCK:
    CALL X_RETRY
X_NAK:
    MVI A,21
    RST SEND
X_WAIT_BLOCK:
    MVI A,11
    CALL X_CONTROL
    JC X_BAD_BLOCK
X_HEADER:
    CPI 4
    JZ X_EOT
    CPI 2
    JZ W_LARGE
    CPI 1
    JNZ X_WAIT_JUNK
    JMP W_FRAME
W_LARGE:
    LDA W_PROTO
    ORA A
    JNZ W_STX
    MVI A,49
    STA W_PROTO
    LXI D,64496
    CALL W_ALLOC
    SPHL
W_STX:
    MVI A,8
W_FRAME:
    STA W_SIZE
    ; Until a complete valid frame arrives, EOT cannot publish a prefix.
    MVI A,1
    STA XREJECT
    LDA W_PROTO
    ORA A
    LHLD W_LIMIT
    JNZ W_READ
    ; Stage each candidate in unused RAM. Keep 256 bytes below
    ; the current stack free for calls and firmware interrupt handlers.
    LHLD XPTR
    LXI D,384
    DAD D
    JC X_MEMORY
    XCHG
    LHLD XSP
    RST X_LESS
    JC X_MEMORY
    LHLD XPTR
W_READ:
    XCHG
    CALL X_BYTE
    STA XNUM
    CALL X_BYTE
    STA XINV
    LXI H,0
    LDA W_SIZE
    MOV B,A
W_SLICE:
    MVI C,128
X_PAYLOAD:
    CALL X_BYTE
    STAX D
    INX D
    PUSH D
    CALL X_UPDATE
    POP D
    DCR C
    JNZ X_PAYLOAD
    DCR B
    JNZ W_SLICE
    XCHG
    SHLD XNEXT
    XCHG
    LDA XCRC
    ORA A
    JZ X_CHECK_LOW
    CALL X_BYTE
    CMP H
    JZ X_CHECK_LOW
    CALL X_BYTE
    JMP X_BAD_BLOCK
X_CHECK_LOW:
    CALL X_BYTE
    CMP L
    JNZ X_BAD_BLOCK
    LDA XINV
    CMA
    MOV B,A
    LDA XNUM
    CMP B
    JNZ X_BAD_BLOCK
    LDA XBLOCK
    CMP B
    JZ X_ACCEPT
    DCR A
    CMP B
    JNZ X_BAD_BLOCK
    LDA XSEEN
    ORA A
    JZ X_BAD_BLOCK
    CALL X_RETRY
    CALL Y_PROTOCOL
    JNZ X_ACK
    LDA XBLOCK
    DCR A
    JNZ X_ACK
    LDA Y_PHASE
    CPI 2
    JZ Y_ACK_C
    JMP X_ACK
X_ACCEPT:
    LDA W_SIZE
    STA W_LAST
    LDA W_PROTO
    ORA A
    JNZ W_ACCEPT
    CALL W_DEVICE
    JC X_RAM_ACCEPT
    CALL D_ACCEPT
    JMP X_ACCEPTED
X_RAM_ACCEPT:
    LHLD XNEXT
    SHLD XPTR
X_ACCEPTED:
    MVI A,1
    STA XSEEN
    LXI H,XBLOCK
    INR M
    CALL X_RESET_TRIES
    CALL X_PROGRESS
X_ACK:
    XRA A
    STA XREJECT
    MVI A,6
    RST SEND
    JMP X_WAIT_BLOCK
X_WAIT_JUNK:
    CALL X_RETRY
    JMP X_WAIT_BLOCK
X_BYTE:
    CALL X_READ_THREE
    RNC
    POP H
    JMP X_BAD_BLOCK
X_MEMORY:
    LXI H,X_FULL
    JMP X_STOP

; Sender retries from XPTR until the peer acknowledges this exact block.
X_TRANSMIT:
    LDA W_PROTO
    CPI 65
    JZ A_TX
    CPI 75
    JZ K_FILE
    CPI 89
    JZ Y_MEASURE
    CPI 90
    JZ Z_TX_OPEN
    CALL X_WAITING
    MVI A,1
    STA XBLOCK
    CALL X_HANDSHAKE
    JMP X_CRC_SEND
; YMODEM also waits for C before headers and data. Only classic
; XMODEM can fall back to checksum on NAK.
X_HANDSHAKE:
    CALL X_RESET_TRIES
X_SYNC:
    MVI B,128
X_SYNC_BYTE:
    MVI A,11
    CALL X_CONTROL
    JC X_SYNC_NEXT
    CPI 67
    RZ
    CPI 21
    JNZ X_SYNC_NOISE
    LDA W_PROTO
    ORA A
    RZ
X_SYNC_NOISE:
    DCR B
    JNZ X_SYNC_BYTE
X_SYNC_NEXT:
    CALL X_RETRY
    JMP X_SYNC
X_CRC_SEND:
    STA XCRC
X_NEW_BLOCK:
    CALL X_RESET_TRIES
    LDA W_PROTO
    ORA A
    JNZ W_FILL
    INR A
    STA W_SIZE
    CALL W_SOURCE
    JZ X_SEND_EOT
    SHLD XSTART
X_RESEND:
    LDA W_SIZE
    CPI 1
    JZ W_SEND_MARK
    MVI A,2
W_SEND_MARK:
    RST SEND
    LDA XBLOCK
    RST SEND
    LDA XBLOCK
    CMA
    RST SEND
    LXI H,0
    LDA W_SIZE
    MOV C,A
W_SEND_SLICE:
    MVI B,128
X_SEND_DATA:
    PUSH H
    CALL W_SPAN
    MVI A,26
    JZ X_PAD
    MOV A,M
    INX H
    SHLD XPTR
X_PAD:
    POP H
    RST SEND
    CALL X_UPDATE
    DCR B
    JNZ X_SEND_DATA
    DCR C
    JNZ W_SEND_SLICE
    LDA XCRC
    ORA A
    JZ X_SEND_LOW
    MOV A,H
    RST SEND
X_SEND_LOW:
    MOV A,L
    RST SEND
    CALL X_RESPONSE
    JZ X_SENT
    CALL X_RETRY
    LHLD XSTART
    SHLD XPTR
    JMP X_RESEND
X_SENT:
    LDA W_PROTO
    ORA A
    JNZ W_SENT
W_NEXT:
    LXI H,XBLOCK
    INR M
    CALL X_PROGRESS
    JMP X_NEW_BLOCK
X_SEND_EOT:
    MVI A,4
    RST SEND
    CALL X_RESPONSE
    JZ Y_SENT_EOT
    CALL X_RETRY
    JMP X_SEND_EOT

; Ignore queued startup Cs and banner bytes while waiting for the
; actual block response. Only NAK or timeout should replay a block.
; Bound the scan so continuous garbage still exhausts the retry budget.
; Return Z only on ACK. Timeouts, NAK and exhausted scans return NZ.
X_RESPONSE:
    MVI B,128
X_RESPONSE_BYTE:
    MVI A,11
    CALL X_CONTROL
    JC X_NO_ACK
    CPI 6
    RZ
    CPI 21
    JZ X_NO_ACK
    DCR B
    JNZ X_RESPONSE_BYTE
X_NO_ACK:
    ORI 1
    RET
