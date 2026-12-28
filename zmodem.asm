; ZMODEM. A named receive keeps one local name. Blank Enter chooses
; the shared batch destination. Sends reuse the four-entry batch queue.
Z_SELECT:
    CALL W_SENDING
    LXI D,64456              ; packet + header + send descriptors
    JZ Z_LIST
    LXI D,64240              ; packet + header + 256-byte receive ring
    CALL W_ALLOC
    SPHL
    LXI H,Z_PROMPT
    JMP X_PROMPT
Z_LIST:
    CALL W_ALLOC
    SPHL
    JMP BATCH_LIST
Z_PROMPT:
    .hex 0d 0a
    .msg "Name or Enter=batch: "
    .hex 00
Z_BATCH_PICK:
    CALL Z_PROTOCOL
    JNZ X_BAD_NAME
    CALL W_RECEIVING
    JNZ X_BAD_NAME
    LDA XDEVICE
    ORA A
    JNZ X_BAD_NAME
    CALL P_ROW5
    JMP BATCH_SELECT
Z_PATH:
    CALL W_SENDING
    JZ BATCH_ADD_LAST
    JMP W_OPEN
Z_RX_OPEN:
    LDA BATCH_ACTIVE
    ORA A
    JNZ Z_READY
    JMP Z_START
Z_TX_OPEN:
    CALL Z_CLEAR_OFFSET
    CALL Z_RESET
    LDA Z_MAX
    ORA A
    JNZ Z_HAVE_PEER
    STA XNUM
    JMP Z_SEND_INIT
Z_CLEAR_OFFSET:
    XRA A
    STA XBLOCK
    STA XTRY
    STA XCAN
    RET

; XBLOCK/XTRY/XCAN form the little-endian 24-bit file offset (more than
; either drive). XNUM is the phase, XINV the remaining retry budget.
; Below XSP reserve a 1K packet, 16 header bytes and a receive ring. Neither the
; disk pages nor staged RAM data may reach the live stack below this.
Z_START:
    XRA A
    STA XNUM
    CALL Z_CLEAR_OFFSET
    INR A
    STA XCRC
    STA W_EXACT
    CALL Z_RESET
    CALL X_WAITING
    JMP Z_INIT
Z_WAITING:
    LXI H,Z_STATUS
    JMP X_PRINT
Z_STATUS:
    .hex 0d 0a
    .lcd "Frames 0000   ZMODEM"
    .hex 00
Z_RESET:
    MVI A,8
    STA XINV
    RET

; Some senders stream ZCRCG even with a finite ZRINIT buffer. During
; verified packet copies and disk waits, move UART bytes out of the
; system queue. Keep raw quoting and CRC handling in the normal reader.
Z_SERVICE:
    RST RX_PENDING
    RZ
    LDA FLOW
    CPI 72
    JNZ Z_QUEUE
    ; Pause while copying, then absorb bytes already in flight. Leave
    ; eight in the ROM queue so RECEIVE cannot reopen RTS prematurely.
    ; X_READ resumes the sender as normal when we read those bytes.
    CALL RTS_OFF
    LDA 0xff86
    CPI 9
    RC
Z_QUEUE:
    PUSH H
    PUSH D
    PUSH B
    LHLD Z_HEAD
    MOV A,H
    INR A
    CMP L
    JZ Z_FULL
    MOV A,H
    CALL Z_SLOT
    CALL RECEIVE
    JC Z_FULL
    MOV M,A
    LXI H,Z_TAIL
    INR M
Z_FULL:
    POP B
    POP D
    POP H
    RET
Z_SLOT:
    LHLD W_LIMIT
    LXI D,1040
    DAD D
    MOV E,A
    MVI D,0
    DAD D
    RET
; W_SAVE or B_CLEAN zeroes both indices, including on send where
; the ring is always empty. Only the receive path calls Z_SERVICE.
Z_RAW:
    PUSH H
    LHLD Z_HEAD
    MOV A,L
    CMP H
    POP H
    JZ Z_DIRECT
    RST RX_PENDING
    LDA Z_HEAD
    PUSH H
    PUSH D
    CALL Z_SLOT
    MOV A,M
    LXI H,Z_HEAD
    INR M
    POP D
    POP H
    JMP Z_FLOW
Z_DIRECT:
    MVI A,10
    CALL X_READ
    JC Z_RETRY
; Ignore unescaped flow-control bytes.
Z_FLOW:
    CPI 145
    JNC Z_HIGH_FLOW
    CPI 20
    RNC
    CPI 17
    JZ Z_RAW
    CPI 19
    JZ Z_RAW
    RET
Z_HIGH_FLOW:
    JZ Z_RAW
    CPI 147
    JZ Z_RAW
    RET
Z_BYTE:
    CALL Z_RAW
    CPI 24
    JZ Z_ESC
Z_PLAIN:
    ORA A
    RET
Z_ESC:
    CALL Z_RAW
    CPI 24
    JZ X_LOCAL
    CPI 108
    JZ Z_RUB0
    CPI 109
    JZ Z_RUB1
    CPI 104
    JC Z_XOR
    CPI 108
    JNC Z_XOR
    STC
    RET
Z_RUB0:
    MVI A,127
    RET
Z_RUB1:
    MVI A,255
    ORA A
    RET
Z_XOR:
    PUSH PSW
    ANI 0x60
    CPI 64
    JNZ Z_RETRY
    POP PSW
    XRI 64
    RET

; Hex framing for control headers. Payload bytes are ZDLE quoted.
Z_NIBBLE:
    ANI 15
    CPI 10
    JC Z_DIGIT
    ADI 39
Z_DIGIT:
    ADI 48
    JMP SEND
Z_HEX:
    PUSH PSW
    RRC
    RRC
    RRC
    RRC
    CALL Z_NIBBLE
    POP PSW
    JMP Z_NIBBLE
Z_HBYTE:
    PUSH PSW
    CALL Z_HEX
    POP PSW
    JMP X_CRC16
Z_ZERO:
    LXI B,0
    MVI D,0
    JMP Z_OUT
Z_OFFSET:
    PUSH PSW
    LHLD XBLOCK
    MOV C,L
    MOV B,H
    LDA XCAN
    MOV D,A
    POP PSW
    CPI 10
    JC Z_OUT
Z_FRAME:
    PUSH PSW
    LDA Z_TX
    STA Z_WIDE
    ORA A
    JNZ Z_BIN32
    POP PSW
Z_OUT:
    PUSH PSW
    PUSH D
    MVI A,42
    RST SEND
    MVI A,42
    RST SEND
    MVI A,24
    RST SEND
    MVI A,66
    RST SEND
    LXI H,0
    POP D
    POP PSW
    PUSH PSW
    PUSH D
    CALL Z_HBYTE
    MOV A,C
    CALL Z_HBYTE
    MOV A,B
    CALL Z_HBYTE
    POP D
    MOV A,D
    CALL Z_HBYTE
    POP PSW
    PUSH PSW
    CPI 1                    ; ZRINIT ZF0: CANFC32 + CANFDX for sender ACK windows
    MVI A,0
    JNZ Z_FLAGS
    MVI A,33
Z_FLAGS:
    CALL Z_HBYTE
    MOV A,H
    CALL Z_HEX
    MOV A,L
    CALL Z_HEX
    MVI A,13
    RST SEND
    MVI A,10
    RST SEND
    POP PSW
    CPI 8
    RZ
    CPI 3
    RZ
    MVI A,17
    JMP SEND

Z_FROM_HEX:
    CALL Z_RAW
    CPI 48
    JC Z_RETRY
    CPI 58
    JC Z_DEC
    ORI 32
    CPI 97
    JC Z_RETRY
    CPI 103
    JNC Z_RETRY
    SUI 39
Z_DEC:
    SUI 48
    RET
Z_IN_HEX:
    CALL Z_FROM_HEX
    RLC
    RLC
    RLC
    RLC
    MOV E,A
    CALL Z_FROM_HEX
    ADD E
    RET
Z_IN_BYTE:
    MOV A,B
    CPI 66
    JZ Z_IN_HEX
    CALL Z_BYTE
    JC Z_RETRY
    RET
Z_IN:
    CALL Z_RAW
    CPI 24
    JZ Z_IN_CAN
    CPI 42
    JNZ Z_IN
Z_STARS:
    CALL Z_RAW
    CPI 42
    JZ Z_STARS
    CPI 24
    JNZ Z_IN
    CALL Z_RAW
    CPI 65
    JC Z_IN
    CPI 68
    JNC Z_RETRY
    MOV B,A
    CPI 67
    MVI A,0
    MVI C,7
    JNZ Z_NARROW
    INR A
    MVI C,9
Z_NARROW:
    STA Z_WIDE
    CALL Z_CRC_INIT
    XCHG
    CALL W_METADATA
Z_HREAD:
    PUSH H
    XCHG
    CALL Z_IN_BYTE
    CALL Z_UPDATE
    MOV A,E
    XCHG
    POP H
    MOV M,A
    INX H
    DCR C
    JNZ Z_HREAD
    LDA Z_WIDE
    ORA A
    JZ Z_CHECK16
    XCHG
    CALL Z_RESIDUE
    JMP Z_IN_DONE
Z_CHECK16:
    MOV A,D
    ORA E
    JNZ Z_RETRY
    MOV A,B
    CPI 66
    JNZ Z_IN_DONE
    CALL Z_RAW
    CPI 13
    JNZ Z_RETRY
    CALL Z_RAW
    ANI 127
    CPI 10
    JNZ Z_RETRY
Z_IN_DONE:
    RST RX_PENDING            ; service the UART between header and payload
    CALL W_METADATA
    MOV A,M
    INX H
    RET
Z_IN_CAN:
    CALL Z_RAW
    CPI 24
    JZ X_LOCAL
    JMP Z_IN

; Position headers must match exactly. Never seek beyond validated data.
Z_MATCH:
    LXI D,XBLOCK
    MVI B,3
    CALL MATCH
    JNZ Z_RETRY
    MOV A,M
    ORA A
    JNZ Z_RETRY
    RET
Z_ADVANCE:
    LHLD XBLOCK
    INX H
    SHLD XBLOCK
    MOV A,H
    ORA L
    RNZ
    LXI H,XCAN
    INR M
    RET

; Receive a complete subpacket and its CRC before exposing any bytes.
; BC counts free bytes. The end marker participates in the CRC.
Z_PACKET:
    CALL Z_PAYLOAD_INIT
Z_CAPACITY:
    LXI B,1024
Z_PAYLOAD:
    ; Inline the literal case. Z_ESC still handles quoting and markers.
    CALL Z_RAW
    CPI 24
    JNZ Z_LITERAL
    CALL Z_ESC
    JC Z_END
Z_LITERAL:
    PUSH D
    CALL Z_UPDATE
    MOV A,B
    ORA C
    JZ Z_RETRY
    MOV A,E
    POP D
    STAX D
    INX D
    DCX B
    JMP Z_PAYLOAD
Z_END:
    PUSH PSW
    PUSH D
    CALL Z_UPDATE
    LDA Z_WIDE
    ORA A
    JZ Z_END16
    MVI B,4
Z_CRC_IN:
    CALL Z_BYTE
    JC Z_RETRY
    CALL Z_UPDATE
    DCR B
    JNZ Z_CRC_IN
    CALL Z_RESIDUE
    JMP Z_END_OK
Z_END16:
    CALL Z_BYTE
    JC Z_RETRY
    CMP H
    JNZ Z_RETRY
    CALL Z_BYTE
    JC Z_RETRY
    CMP L
    JNZ Z_RETRY
Z_END_OK:
    RST RX_PENDING            ; allow an interrupt before starting the copy
    POP D
    POP PSW
    RET
Z_RETRY:
    LHLD W_LIMIT
    SPHL
    LXI H,XINV
    DCR M
    JZ X_FAIL
    CALL W_SENDING
    JZ Z_SEND_RETRY
    LDA XNUM
    CPI 1
    JZ Z_DRAIN
    CPI 3
    JZ X_SUCCESS
    JMP Z_INIT
; A streaming sender may still be transmitting the rejected frame.
; Wait for an idle interval before requesting retransmission.
Z_DRAIN:
    LDA Z_TAIL
    STA Z_HEAD
    LXI B,10000
Z_DRAIN_BYTE:
    MVI A,1
    CALL X_READ
    JC Z_POS
    DCX B
    MOV A,B
    ORA C
    JNZ Z_DRAIN_BYTE
    JMP X_FAIL
Z_INIT:
    MVI A,1
    LXI B,1024
    MVI D,0
    CALL Z_OUT
Z_RX:
    CALL Z_IN
    CPI 8
    JZ Z_FIN
    ORA A
    JZ Z_RETRY
    CPI 2
    JZ Z_SINIT
    CPI 4
    JZ Z_FILE
    CPI 10
    JZ Z_DATA
    CPI 11
    JZ Z_EOF
    JMP Z_RETRY
Z_SINIT:
    CALL Z_PACKET
    MVI A,3
    LXI B,1
    MVI D,0
    CALL Z_OUT
    JMP Z_RX
Z_FILE:
    CALL Z_PACKET
    CPI 107
    JNZ Z_RETRY
    ; Require a nonempty terminated filename. Never use a remote path.
    LHLD W_LIMIT
    MOV A,M
    ORA A
    JZ Z_RETRY
Z_METADATA:
    RST X_EQUAL
    JZ Z_RETRY
    MOV A,M
    INX H
    ORA A
    JNZ Z_METADATA
    LDA XNUM
    CPI 1
    JZ Z_REPEAT
    LDA BATCH_ACTIVE
    ORA A
    JNZ Z_NEW_FILE
    LDA XNUM
    CPI 2
    JZ Z_SKIP
    JMP Z_READY
Z_NEW_FILE:
    XRA A
    STA XSEEN
    JMP BATCH_CLEAR
Z_REPEAT:
    LDA BATCH_ACTIVE
    ORA A
    JZ Z_POS
    ; Only a repeated offer for the same file can continue this offset.
    LXI D,Z_NAME_COPY
    LHLD W_LIMIT
    MVI B,11
Z_COMPARE:
    LDAX D
    CMP M
    JNZ X_FAIL
    ORA A
    JZ Z_POS
    INX H
    INX D
    DCR B
    JNZ Z_COMPARE
    JMP X_FAIL
Z_READY:
    LDA BATCH_ACTIVE
    ORA A
    JZ Z_READY_OFFSET
    ; Reuse the inactive send counters for up to NAME12.TXT and NUL.
    LHLD W_LIMIT
    LXI D,Z_NAME_COPY
    MVI B,11
    CALL COPY_BRIDGE
Z_READY_OFFSET:
    CALL Z_CLEAR_OFFSET
    CALL Z_RESET
    MVI A,1
    STA XNUM
Z_POS:
    MVI A,9
    CALL Z_OFFSET
    JMP Z_RX
Z_SKIP:
    MVI A,5
    CALL Z_ZERO
    JMP Z_RX
Z_CHECK:
    LDA XNUM
    CPI 1
    JNZ Z_RETRY
    JMP Z_MATCH
Z_DATA:
    CALL Z_CHECK
Z_NEXT:
    ; Only RAM file data can be staged directly. Require space for the
    ; full 1024 bytes and 276 bytes of stack margin, including call frames.
    ; The regular path handles short final packets near the memory limit.
    CALL W_DEVICE
    JNC Z_STAGED
    LHLD XPTR
    LXI D,1300
    DAD D
    JC Z_STAGED
    LDSI 0
    XCHG
    RST X_LESS
    JC Z_STAGED
    ; On a bad CRC Z_RETRY leaves XPTR and the offset untouched. Only
    ; advance them after validation. A RAM file fits in a 16-bit offset.
    CALL Z_INPLACE
    PUSH PSW
    LHLD XPTR
    XCHG
    SHLD XPTR
    MOV B,D
    MOV C,E
    DSUB
    XCHG
    LHLD XBLOCK
    DAD D
    SHLD XBLOCK
    JMP Z_COPIED
Z_INPLACE:
    CALL Z_CRC_INIT
    XCHG
    LHLD XPTR
    XCHG
    JMP Z_CAPACITY
Z_STAGED:
    CALL Z_PACKET
    PUSH PSW
    LHLD W_LIMIT
Z_COPY:
    RST X_EQUAL
    JZ Z_COPIED
    MOV A,M
    INX H
    PUSH H
    PUSH D
    CALL W_STORE
    CALL Z_ADVANCE
    POP D
    POP H
    MOV A,L
    ANI 3
    CZ Z_SERVICE
    JMP Z_COPY
Z_COPIED:
    CALL Z_RESET
    CALL X_PROGRESS
    POP PSW
    CPI 104
    JZ Z_RX
    CPI 105
    JZ Z_NEXT
    PUSH PSW
    MVI A,3
    CALL Z_OFFSET
    POP PSW
    CPI 106
    JZ Z_NEXT
    JMP Z_RX
Z_EOF:
    CALL Z_CHECK
    JMP W_TAIL
Z_COMMITTED:
    MVI A,2
    STA XNUM
    CALL Z_RESET
    JMP Z_INIT
Z_FIN:
    LDA XNUM
    CPI 2
    JNZ X_FAIL
    MVI A,8
    CALL Z_ZERO
    MVI A,3
    STA XNUM
Z_WAIT_OO:
    MVI A,2
    CALL X_READ
    JC X_SUCCESS
    CPI 42
    JZ Z_DUP_FIN
    CPI 79
    JNZ X_SUCCESS
    MVI A,2
    CALL X_READ
    JMP X_SUCCESS

Z_DUP_FIN:
    CALL Z_STARS
    CPI 8
    JZ Z_WAIT_OO
    JMP X_SUCCESS

; Stop-and-wait sender. Acknowledge each frame before advancing the
; disk cursor. The current frame can be replayed without seeking.
Z_SEND_INIT:
    XRA A
    CALL Z_ZERO
Z_HANDSHAKE:
    CALL Z_IN
    CPI 1
    JNZ Z_RETRY
    CALL Z_PARAMS
    JMP Z_HAVE_PEER
; The receiver can change its flags or packet limit between files.
Z_PARAMS:
    PUSH H
    INX H
    INX H
    INX H
    MOV A,M
    ANI 32
    STA Z_TX
    POP H
    ; Limit packets to 128 bytes, or less for a small receiver.
    MOV B,M
    INX H
    MOV A,M
    ORA A
    JNZ Z_DEFAULT
    MOV A,B
    ORA A
    JZ Z_DEFAULT
    CPI 128
    JC Z_LIMIT
Z_DEFAULT:
    MVI A,128
Z_LIMIT:
    STA Z_MAX
    RET
Z_HAVE_PEER:
    MVI A,1
    STA XNUM
    CALL Z_RESET
Z_OFFER:
    LXI B,0
    MVI D,0
    MVI A,4
    CALL Z_FRAME
    CALL W_FORMAT
    CALL Z_PAYLOAD_INIT
Z_NAME:
    LDAX D
    CALL Z_PUT
    LDAX D
    INX D
    ORA A
    JNZ Z_NAME
    XRA A
    CALL Z_PUT
    CALL Z_TRAILER
Z_ACCEPT:
    CALL Z_IN
    CPI 1
    JZ Z_ACCEPT
    CPI 5
    JZ Z_DECLINED
    CPI 9
    JNZ Z_RETRY
    CALL Z_MATCH
Z_MORE:
    CALL Z_RESET
    CALL W_SOURCE
    JZ Z_SEND_EOF
    SHLD XSTART
    MVI A,2
    STA XNUM
    LHLD W_LIMIT
    XCHG
    LXI H,XBLOCK
    MVI B,3
    CALL COPY_BRIDGE
Z_SEND_DATA:
    MVI A,10
    CALL Z_OFFSET
    CALL Z_CRC_INIT
    LDA Z_MAX
    MOV B,A
Z_SEND_BYTE:
    PUSH H
    LHLD XPTR
    MOV A,M
    INX H
    SHLD XPTR
    PUSH PSW
    CALL Z_ADVANCE
    POP PSW
    POP H
    CALL Z_PUT
    PUSH H
    CALL W_SPAN
    POP H
    JZ Z_SENT
    DCR B
    JNZ Z_SEND_BYTE
Z_SENT:
    CALL Z_TRAILER
    CALL Z_IN
    CPI 3
    JNZ Z_RETRY
    CALL Z_MATCH
    CALL X_PROGRESS
    JMP Z_MORE
Z_SEND_EOF:
    MVI A,3
    STA XNUM
    MVI A,11
    CALL Z_OFFSET
    CALL Z_IN
    CPI 1
    JNZ Z_RETRY
    CALL Z_RESET
    LDA BATCH_COUNT
    ORA A
    JZ Z_SEND_FIN
    CALL Z_PARAMS
    JMP BATCH_NEXT_FILE
Z_SEND_FIN:
    MVI A,4
    STA XNUM
    MVI A,8
    CALL Z_ZERO
    CALL Z_IN
    CPI 8
    JNZ Z_RETRY
    MVI A,79
    RST SEND
    MVI A,79
    RST SEND
    JMP X_SUCCESS
Z_DECLINED:
    LXI H,Z_SKIPPED
    JMP X_STOP
Z_SKIPPED:
    .hex 0d 0a
    .msg "Receiver skipped file"
    .hex 00
Z_SEND_RETRY:
    LDA XNUM
    ORA A
    JZ Z_SEND_INIT
    CPI 1
    JZ Z_OFFER
    CPI 3
    JZ Z_SEND_EOF
    CPI 4
    JZ Z_SEND_FIN
    LHLD XSTART
    SHLD XPTR
    LHLD W_LIMIT
    LXI D,XBLOCK
    MVI B,3
    CALL COPY_BRIDGE
    JMP Z_SEND_DATA

Z_PUT:
    PUSH D
    CALL Z_QUOTE
    CALL Z_UPDATE
    POP D
    RET
Z_QUOTE:
    PUSH PSW
    ANI 0x60
    JZ Z_CONTROL
    POP PSW
    JMP SEND
Z_CONTROL:
    MVI A,24
    RST SEND
    POP PSW
    PUSH PSW
    XRI 64
    RST SEND
    POP PSW
    RET
Z_TRAILER:
    MVI A,24
    RST SEND
    MVI A,107
    RST SEND
    CALL Z_UPDATE
    LDA Z_WIDE
    ORA A
    JZ Z_TRAILER16
    CALL Z_WRITE32
    JMP Z_XON
Z_TRAILER16:
    MOV A,H
    CALL Z_QUOTE
    MOV A,L
    CALL Z_QUOTE
Z_XON:
    MVI A,17
    JMP SEND

; ZBIN32 starts with a single pad. Only ZFILE, ZDATA and ZEOF
; use the negotiated binary format. Control replies stay in ZHEX.
Z_BIN32:
    PUSH D
    MVI A,42
    RST SEND
    MVI A,24
    RST SEND
    MVI A,67
    RST SEND
    CALL Z_CRC_INIT
    POP D
    POP PSW
    CALL Z_PUT
    MOV A,C
    CALL Z_PUT
    MOV A,B
    CALL Z_PUT
    MOV A,D
    CALL Z_PUT
    XRA A
    CALL Z_PUT
Z_WRITE32:
    CALL Z_WRITE_WORD
    LHLD Z_HIGH
Z_WRITE_WORD:
    MOV A,L
    CMA
    CALL Z_QUOTE
    MOV A,H
    CMA
    JMP Z_QUOTE
Z_PAYLOAD_INIT:
    CALL Z_CRC_INIT
    XCHG
    LHLD W_LIMIT
    XCHG
    RET
Z_CRC_INIT:
    LDA Z_WIDE
    ORA A
    LXI H,0
    RZ
    DCX H
    SHLD Z_HIGH
    RET

; Reflected CRC-32/ISO-HDLC. Same register contract as X_UPDATE:
; HL holds the low word, BC survives, E returns the original byte.
Z_UPDATE:
    MOV E,A
    LDA Z_WIDE
    ORA A
    MOV A,E
    JZ X_CRC16
    PUSH B
    PUSH D
    XRA L
    MOV L,A
    XCHG
    LHLD Z_HIGH
    MVI B,8
Z_BIT:
    MOV A,H
    ORA A
    RAR
    MOV H,A
    MOV A,L
    RAR
    MOV L,A
    MOV A,D
    RAR
    MOV D,A
    MOV A,E
    RAR
    MOV E,A
    JNC Z_SHIFTED
    XRI 0x20
    MOV E,A
    MOV A,D
    XRI 0x83
    MOV D,A
    MOV A,L
    XRI 0xb8
    MOV L,A
    MOV A,H
    XRI 0xed
    MOV H,A
Z_SHIFTED:
    DCR B
    JNZ Z_BIT
    SHLD Z_HIGH
    XCHG
    POP D
    POP B
    RET
; The complemented little-endian FCS produces this fixed residue.
Z_RESIDUE:
    MOV A,L
    CPI 0xe3
    JNZ Z_RETRY
    MOV A,H
    CPI 0x20
    JNZ Z_RETRY
    LHLD Z_HIGH
    MOV A,L
    CPI 0xbb
    JNZ Z_RETRY
    MOV A,H
    CPI 0xde
    JNZ Z_RETRY
    RET

Z_PROTOCOL:
    LDA W_PROTO
    CPI 90
    RET
