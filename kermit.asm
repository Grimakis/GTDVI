; Stop and wait Kermit. W_SIZE and K_RLEN are independent word counts.
; W_LIMIT points at replayable data on send and decoded bytes on receive.
; The 40-byte descriptor list stays at XSP-40 even when the stack moves.
K_SELECT:
    LXI D,65304              ; 96 + 96 + four 10-byte batch descriptors
    CALL W_ALLOC
    SPHL
    MVI A,13
    STA K_EOL
    MVI A,35
    STA K_QCTL
    XRA A
    STA XBLOCK
    JMP BATCH_SELECT

; Reserve a single large area after the device or send list is known.
; Keep 256 bytes for calls, plus the same disk floor checked by D_OPEN.
; RAM downloads leave at least one full packet for the file as well.
K_PLAN:
    CALL W_SENDING
    JNZ K_DEST
    LHLD BATCH_ENTRY
    LDA BATCH_COUNT
    MOV B,A
    DCX H
    LXI D,10
K_DEV_LOOP:
    DAD D
    MOV A,M
    CPI 2
    JNC K_DISK
    DCR B
    JNZ K_DEV_LOOP
    JMP K_RAM
K_DEST:
    CALL W_DEVICE
    JC K_RAM
K_DISK:
    LHLD 0xfbb6
    MVI L,0
    LXI D,1792
    DAD D
    JC X_MEMORY
    JMP K_ROOM
K_RAM:
    LHLD 0xfbb6
    LXI D,272               ; 256 plus the receive writer call frames
    DAD D
    JC X_MEMORY
K_ROOM:
    PUSH H
    CALL K_FIXED
    POP D
    RST X_LESS
    JC X_MEMORY
    MOV B,A
    CALL W_RECEIVING
    JNZ K_TIER
    CALL W_DEVICE
    JNC K_TIER
    MOV A,B
    ORA A
    RAR
    MOV B,A
K_TIER:
    MOV A,B
    CPI 4
    JC K_TWO
    MVI A,4
    JMP K_SET
K_TWO:
    CPI 2
    JC K_SET
    MVI A,2
K_SET:
    STA K_PAGES
    ORA A
    JZ K_SMALL
    MOV B,A
    MOV A,H
    SUB B
    MOV H,A
    JMP K_BASE
K_SMALL:
    PUSH D
    LXI D,65440
    DAD D
    POP D
    RST X_LESS
    JC X_MEMORY
K_BASE:
    SHLD W_LIMIT
    RET
K_FIXED:
    LHLD XSP
    LXI D,65400              ; 40 descriptors + 96 control bytes
    DAD D
    RET
K_RXBUF:
    CALL W_SENDING
    JZ K_FIXED
    LHLD W_LIMIT
    LDHI 96
    XCHG
    RET
; A = extra check characters. Return H,L,C in wire order, H=0 for type 1.
K_CHECK:
    ORA A
    JNZ K_DIGITS
    MVI H,0
    CALL K_FOLD
    MOV C,A
    RET
K_FOLD:
    MOV A,C
    ANI 192
    RLC
    RLC
    ADD C
    ANI 63
    ADI 32
    RET
K_DIGITS:
    XCHG
    MOV A,H
    RRC
    RRC
    RRC
    RRC
    ANI 15
    ADI 32
    MOV D,A
    MOV A,L
    ANI 63
    ADI 32
    MOV C,A
    DAD H
    DAD H
    MOV A,H
    ANI 63
    ADI 32
    MOV L,A
    MOV H,D
    RET
K_SUM:
    CALL K_UPDATE
    JMP SEND

; Accumulate both checks over LEN through quoted data. The type byte
; may identify a repeated Send-Init after CRC has already been agreed.
; C holds the sum, DE the reflected CRC-16/KERMIT (initially zero).
K_UPDATE:
    PUSH H
    PUSH PSW
    MOV H,A
    ADD C
    MOV C,A
    ; Reflected 8408h. x = E XOR byte, t = x XOR (x << 4) mod 256.
    ; New CRC = D XOR (t << 8) XOR (t << 3) XOR (t >> 4).
    MOV A,H
    XRA E
    MOV E,A
    RLC
    RLC
    RLC
    RLC
    MOV L,A
    ANI 240
    XRA E
    MOV E,A                 ; t
    XRA L
    ANI 15
    XRA D
    MOV D,E
    MOV E,A                 ; D:E = t : old D XOR (t >> 4)
    MOV L,D
    MVI H,0
    DAD H
    DAD H
    DAD H
    MOV A,L
    XRA E
    MOV E,A
    MOV A,H
    XRA D
    MOV D,A
    POP PSW
    POP H
    RET

; HL = unencoded length. Return the two printable base-95 digits in HL.
K_DIGITS95:
    PUSH D
    LXI D,65441             ; -95. Carry means another complete group.
    MVI A,31
K_DIVIDE:
    INR A
    DAD D
    JC K_DIVIDE
    MOV H,A
    MOV A,L
    ADI 127                 ; undo the last subtraction and add ASCII 32
    MOV L,A
    POP D
    RET
; Validate both digits before using the result. Carry means malformed.
K_VALUE:
    MOV A,L
    SUI 32
    RC
    CPI 95
    JNC K_MISS
    MOV L,A
    MOV A,H
    SUI 32
    RC
    CPI 95
    JNC K_MISS
    MVI H,0
    ORA A
    RZ
    PUSH D
    LXI D,95
K_TIMES:
    DAD D
    DCR A
    JNZ K_TIMES
    POP D
    RET

; BC cannot count the packet while C holds the checksum. Use B for
; the partial first chunk, then one wrap of B per full page.
K_COUNT:
    MOV B,L
    MOV A,L
    ORA A
    JZ K_PAGES_ONLY
    INR H
K_PAGES_ONLY:
    MOV A,H
    STA K_CHUNKS
    ORA A
    RET
K_MORE:
    DCR B
    RNZ
    LDA K_CHUNKS
    DCR A
    STA K_CHUNKS
    RET

; Short control packets enter with type A, length B.
K_EMIT:
    MOV L,B
    MVI H,0
K_EMIT_WORD:
    SHLD W_SIZE
    STA K_TYPE
K_REPEAT:
    LDA K_PAD
    MOV D,A
    ORA A
    JZ K_MARK
K_PAD_LOOP:
    LDA K_PADC
    RST SEND
    DCR D
    JNZ K_PAD_LOOP
K_MARK:
    MVI A,1
    RST SEND
    LXI D,0
    MVI C,0
    LHLD W_SIZE
    MOV A,H
    ORA A
    JNZ K_LONG_OUT
    LDA K_TYPE
    CPI 68
    JNZ K_SHORT_OUT
    LDA K_SHORT
    CMP L
    JC K_LONG_OUT
K_SHORT_OUT:
    LDA K_EXTRA
    ADD L
    ADI 35
    CALL K_HEAD
    JMP K_BODY
K_LONG_OUT:
    MVI A,32
    CALL K_HEAD
    LDA K_EXTRA
    INR A
    ADD L
    MOV L,A
    JNC K_SPLIT
    INR H
K_SPLIT:
    CALL K_DIGITS95
    MOV A,H
    CALL K_SUM
    MOV A,L
    CALL K_SUM
    CALL K_FOLD
    CALL K_SUM
    JMP K_BODY
K_HEAD:
    CALL K_SUM
    LDA XBLOCK
    ADI 32
    CALL K_SUM
    LDA K_TYPE
    JMP K_SUM
K_BODY:
    LHLD W_SIZE
    CALL K_COUNT
    LHLD W_LIMIT
    JZ K_TRAILER
K_OUTPUT:
    MOV A,M
    CALL K_SUM
    INX H
    CALL K_MORE
    JNZ K_OUTPUT
K_TRAILER:
    LDA K_EXTRA
    CALL K_CHECK
    MOV A,H
    ORA A
    JZ K_SEND_LOW
    RST SEND
    MOV A,L
    RST SEND
K_SEND_LOW:
    MOV A,C
    RST SEND
    LDA K_EOL
    JMP SEND

; Return carry on line errors, invalid header, timeout or bad check.
; Scan at most 256 noise bytes per attempt. Esc unwinds via X_ABORT.
K_INPUT:
    MVI B,0
K_SCAN:
    MVI A,8
    CALL X_READ
    RC
    CPI 1
    JZ K_LENGTH
    DCR B
    JNZ K_SCAN
K_MISS:
    STC
    RET
K_LENGTH:
    LXI D,0
    MVI C,0
    CALL K_GET
    RC
    CPI 32
    MVI B,255
    JZ K_SEQ
    SUI 35
    RC
    CPI 92
    JNC K_MISS
    MOV B,A
K_SEQ:
    CALL K_GET
    RC
    SUI 32
    RC
    CPI 64
    JNC K_MISS
    STA XINV
    CALL K_GET
    RC
    STA XNUM
    CPI 83
    MVI A,0
    JZ K_WIDTH
    LDA K_EXTRA
K_WIDTH:
    STA K_FMT
    MOV A,B
    CPI 255
    JZ K_EXTENDED
    LDA K_FMT
    MOV H,A
    MOV A,B
    SUB H
    RC
    MOV L,A
    MVI H,0
    JMP K_RECEIVE_BODY
; A rejected long header cannot be trusted to locate the next packet.
; Discard through CR with an independent timeout and byte budget.
K_DRAIN:
    LXI B,1030
K_FLUSH:
    MVI A,1
    CALL X_READ
    RC
    CPI 13
    JZ K_MISS
    DCX B
    MOV A,B
    ORA C
    JNZ K_FLUSH
    STC
    RET
K_EXTENDED:
    ; Only file data can occupy the expanded receive area. Never let
    ; a long ACK overwrite the replay packet or the descriptor list.
    CALL W_RECEIVING
    JNZ K_DRAIN
    LDA K_STATE
    CPI 2
    JNZ K_DRAIN
    LDA XNUM
    CPI 68
    JNZ K_DRAIN
    LDA K_PAGES
    ORA A
    JZ K_DRAIN
    CALL K_GET
    RC
    MOV H,A
    CALL K_GET
    RC
    MOV L,A
    CALL K_FOLD
    MOV B,A
    CALL K_GET
    RC
    CMP B
    JNZ K_DRAIN
    CALL K_VALUE
    JC K_DRAIN
    LDA K_PAGES
    CMP H
    JC K_DRAIN
    JNZ K_MINUS_CHECK
    MOV A,L
    ORA A
    JNZ K_DRAIN
K_MINUS_CHECK:
    LDA K_FMT
    INR A
    MOV B,A
K_DROP_CHECK:
    MOV A,H
    ORA L
    JZ K_DRAIN
    DCX H
    DCR B
    JNZ K_DROP_CHECK
K_RECEIVE_BODY:
    SHLD K_RLEN
    CALL K_COUNT
    PUSH PSW
    PUSH D
    CALL K_RXBUF
    POP D
    POP PSW
    JZ K_END
K_READ_DATA:
    CALL K_GET
    RC
    MOV M,A
    INX H
    CALL K_MORE
    JNZ K_READ_DATA
K_END:
    MVI M,0
    LDA K_FMT
    CALL K_CHECK
    MOV A,H
    ORA A
    JZ K_READ_LOW
    CALL X_READ_THREE
    RC
    CMP H
    JNZ K_MISS
    CALL X_READ_THREE
    RC
    CMP L
    JNZ K_MISS
K_READ_LOW:
    CALL X_READ_THREE
    RC
    CMP C
    JNZ K_MISS
    CALL X_READ_THREE
    RC
    CPI 13
    JNZ K_MISS
    LDA XNUM
    CPI 69                   ; E (remote error)
    JZ X_LOCAL
    ORA A
    RET
K_GET:
    CALL X_READ_THREE
    RC
    CALL K_UPDATE
    ORA A
    RET
K_ADVANCE:
    CALL X_RESET_TRIES
K_INCREMENT:
    LDA XBLOCK
    INR A
    ANI 63
    STA XBLOCK
    RET
K_CANCEL:
    LDA BATCH_ACTIVE
    ORA A
    JZ K_LOCAL
    LHLD W_LIMIT
    MVI M,88
    MVI B,1
    MVI A,69
    CALL K_EMIT
K_LOCAL:
    POP H
    JMP X_DONE

; Send-init fields through CHKT. Offer # for control prefix and support
; negotiation of an eighth-bit prefix on the existing eight-bit link.
K_PARAMS:
    .hex 7e 2a 20 40 2d 23 59 31
K_INIT_DATA:
    LHLD W_LIMIT
    XCHG
    LXI H,K_PARAMS
    CALL COPY_NAME
    DCX D
    DCX D
    LDA K_REPLY
    STAX D
    INX D
    LDA K_EXTRA
    ADI 49
    STAX D
    MVI B,8
    LDA K_PAGES
    ORA A
    RZ
    INX D
    MVI A,32                 ; REPT off
    STAX D
    INX D
    MVI A,34                 ; CAPAS LONGP
    STAX D
    INX D
    MVI A,33                 ; WINDO = 1
    STAX D
    INX D
    LDA K_PAGES
    MOV H,A
    MVI L,0
    CALL K_DIGITS95
    MOV A,H
    STAX D
    INX D
    MOV A,L
    STAX D
    MVI B,13
    RET

; After both initial packets have been checked, release any unused
; extension before opening a file. The queue is always relative to XSP.
K_NEGOTIATE:
    CALL K_BASIC
    LDA K_LIMIT
    STA K_SHORT
    LDA K_PAGES
    ORA A
    JZ K_FALLBACK
    LDA K_RLEN
    CPI 10
    JC K_FALLBACK
    SUI 9
    MOV B,A
    CALL K_RXBUF
    LDHI 9
    XCHG
    MOV A,M
    ANI 2
    JZ K_FALLBACK
K_CAP:
    MOV A,M
    SUI 32
    JC K_FALLBACK
    CPI 95
    JNC K_FALLBACK
    ANI 1
    INX H
    JZ K_WINDOW
    DCR B
    JZ K_FALLBACK
    JMP K_CAP
K_WINDOW:
    ; Our receive maximum and the peer's are independent.
    CALL W_RECEIVING
    JZ K_RETAIN
    MOV A,B
    CPI 4
    JC K_DEFAULT_LONG
    INX H
    MOV D,M
    INX H
    MOV L,M
    MOV H,D
    CALL K_VALUE
    JC K_FALLBACK
    MOV A,H
    ORA A
    JNZ K_CLAMP
    MOV A,L
    CPI 95
    JC K_FALLBACK
    JMP K_CLAMP
K_DEFAULT_LONG:
    LXI H,500
K_CLAMP:
    LDA K_PAGES
    CMP H
    JC K_LOCAL_MAX
    JNZ K_SUB_CHECK
K_LOCAL_MAX:
    MOV H,A
    MVI L,0
K_SUB_CHECK:
    DCX H
    LDA K_EXTRA
    ORA A
    JZ K_PAYLOAD_LIMIT
    DCX H
    DCX H
K_PAYLOAD_LIMIT:
    SHLD K_LIMIT
K_RETAIN:
    LHLD W_LIMIT
    RET
K_FALLBACK:
    XRA A
    STA K_PAGES
    CALL K_FIXED
    LXI D,65440
    DAD D
    JMP K_BASE
K_BASIC:
    MVI A,77                 ; default LEN=80, minus SEQ/TYPE/CHECK
    STA K_LIMIT
    MVI A,78
    STA K_REPLY
    CALL K_RXBUF
    LDA K_RLEN
    ORA A
    RZ
    MOV B,A
    MOV A,M
    CPI 32
    JZ K_TIME
    SUI 35
    JC X_FAIL
    CPI 10
    JC X_FAIL
    CPI 92
    JNC X_FAIL
    STA K_LIMIT
K_TIME:
    ; Only an explicit CHKT=3 enables CRC. Missing fields default to 1.
    MOV A,B
    CPI 8
    JC K_LEGACY
    LDHI 7
    LDAX D
    CPI 51
    JNZ K_LEGACY
    MVI A,2
    STA K_EXTRA
    LDA K_LIMIT
    SUI 2
    STA K_LIMIT
K_LEGACY:
    MOV A,B
    CPI 4
    RC
    INX H
    INX H
    MOV A,M
    SUI 32
    JC X_FAIL
    CPI 95
    JNC X_FAIL
    STA K_PAD
    INX H
    MOV A,M
    XRI 64
    STA K_PADC
    DCR B
    MOV A,B
    CPI 4
    RC
    INX H
    MOV A,M
    SUI 32
    JZ K_CTL
    CPI 32
    JNC X_FAIL
    STA K_EOL
K_CTL:
    MOV A,B
    CPI 5
    RC
    INX H
    MOV A,M
    CPI 32
    JZ K_BIN_FIELD
    CALL K_PREFIX
    STA K_QCTL
K_BIN_FIELD:
    MOV A,B
    CPI 6
    RC
    INX H
    MOV A,M
    CPI 89
    JZ K_AGREE
    CPI 78
    RZ
    CPI 32
    RZ
    CALL K_PREFIX
    CPI 35
    JZ X_FAIL
    MOV C,A
    LDA K_QCTL
    CMP C
    JZ X_FAIL
    MOV A,C
    STA K_BIN
K_AGREE:
    STA K_REPLY
    RET
K_PREFIX:
    CPI 33
    JC X_FAIL
    CPI 63
    RC
    CPI 96
    JC X_FAIL
    CPI 127
    JNC X_FAIL
    RET

; Receive phases 0 Send-Init, 1 File or Break, 2 Data or EOF.
K_RECEIVE:
    CALL K_PLAN
    SPHL
    CALL X_RESET_TRIES
K_LISTEN:
    CALL K_INPUT
    JC K_NAK
    LDA XINV
    MOV B,A
    LDA XBLOCK
    CMP B
    JZ K_EXPECTED
    DCR A
    ANI 63
    CMP B
    JNZ K_NAK
    LDA K_PREV
    ORA A
    JZ K_NAK
    MOV C,A
    LDA XNUM
    CMP C
    JNZ K_NAK
    ; Replay the last ACK, including the Send-Init negotiation.
    CALL X_RETRY
    LDA XINV
    STA XBLOCK
    CALL K_ACK
    CALL K_INCREMENT
    JMP K_LISTEN
K_NAK:
    CALL X_RETRY
    MVI B,0
    MVI A,78
    CALL K_EMIT
    JMP K_LISTEN
K_EXPECTED:
    LDA XNUM
    STA K_PREV
    MOV C,A
    LDA K_STATE
    ORA A
    JZ K_START
    CPI 1
    MOV A,C
    JZ K_HEADER
    CPI 90
    JZ K_EOF
    CPI 68
    JNZ X_FAIL
    CALL K_DECODE
K_STORE:
    RST X_EQUAL
    JZ K_RECEIVED
    ; A native binary file can end exactly at a half-sector boundary.
    ; Never accept a subsequent partial packet past that logical EOF.
    CALL W_DEVICE
    JC K_WRITE
    CALL D_AT_END
    JZ X_INVALID
K_WRITE:
    MOV A,M
    INX H
    PUSH H
    PUSH D
    CALL W_STORE
    POP D
    POP H
    JMP K_STORE
K_RECEIVED:
    CALL X_PROGRESS
    JMP K_ACCEPT
K_START:
    MOV A,C
    CPI 83
    JNZ X_FAIL
    CALL K_NEGOTIATE
    SPHL
    JMP K_COMMITTED
K_HEADER:
    CPI 66
    JZ K_DONE
    CPI 70
    JNZ X_FAIL
    CALL K_DECODE
    MOV A,E
    SUB L
    ORA A
    JZ X_INVALID
    CPI 11
    JNC X_INVALID
    MOV B,A
K_SAFE:
    MOV A,M
    ORA A
    JZ X_INVALID
    INX H
    DCR B
    JNZ K_SAFE
    JMP BATCH_CLEAR
K_READY:
    MVI A,2
    STA K_STATE
    JMP K_ACCEPT
K_EOF:
    LDA K_RLEN
    ORA A
    JZ W_TAIL
    CALL K_RXBUF
    MOV A,M
    CPI 68                   ; discard unfinished file
    JNZ X_FAIL
K_COMMITTED:
    MVI A,1
    STA K_STATE
K_ACCEPT:
    CALL K_ACK
    CALL K_ADVANCE
    JMP K_LISTEN
K_DONE:
    CALL K_ACK
    JMP X_SUCCESS
K_ACK:
    MVI B,0
    LDA K_PREV
    CPI 83
    JNZ K_YES
    CALL K_INIT_DATA
    ; Send-Init and its ACK always use type 1, even on retransmission.
    LDA K_EXTRA
    PUSH PSW
    XRA A
    STA K_EXTRA
    CALL K_YES
    POP PSW
    STA K_EXTRA
    RET
K_YES:
    MVI A,89
    JMP K_EMIT

; Decode only a checked packet. #? = DEL, #@..#_ = control,
; ## = literal #. An optional eighth-bit prefix precedes control quoting.
K_DECODE:
    CALL K_RXBUF
    XCHG
    LHLD W_LIMIT
    PUSH H
    LHLD K_RLEN
    MOV B,H
    MOV C,L
    POP H
K_NEXT:
    MOV A,B
    ORA C
    JZ K_DECODED
    XRA A
    STA K_HIGH
    LDA K_BIN
    ORA A
    JZ K_LOW
    PUSH B
    MOV B,A
    LDAX D
    CMP B
    POP B
    JNZ K_LOW
    INX D
    DCX B
    MVI A,128
    STA K_HIGH
K_LOW:
    CALL K_TAKE
K_UNQUOTE:
    PUSH B
    MOV B,A
    LDA K_QCTL
    CMP B
    MOV A,B
    POP B
    JNZ K_PLAIN
    CALL K_TAKE
    PUSH PSW
    ANI 127
    CPI 63
    JC K_LITERAL
    CPI 96
    JNC K_LITERAL
    POP PSW
    XRI 64
    JMP K_PLAIN
K_LITERAL:
    POP PSW
K_PLAIN:
    PUSH B
    MOV B,A
    LDA K_HIGH
    ORA B
    POP B
    MOV M,A
    INX H
    JMP K_NEXT
K_DECODED:
    MVI M,0
    XCHG
    LHLD W_LIMIT
    RET
K_TAKE:
    MOV A,B
    ORA C
    JZ X_FAIL
    DCX B
    LDAX D
    INX D
    RET

; Retain encoded bytes until ACK. Receive replies into the other area.
K_EXCHANGE:
    CALL K_EMIT
K_SENT:
    CALL X_RESET_TRIES
K_WAIT:
    CALL K_INPUT
    JC K_RESEND
    CPI 89
    JNZ K_RESEND
    LDA XINV
    MOV C,A
    LDA XBLOCK
    CMP C
    JNZ K_RESEND
    LDA K_TYPE
    CPI 68
    JNZ K_ADVANCE
    LDA K_RLEN
    ORA A
    JZ K_ADVANCE
    CALL K_RXBUF
    MOV A,M
    CPI 88
    JZ X_ABORT
    CPI 90
    JZ X_ABORT
    JMP K_ADVANCE
K_RESEND:
    CALL X_RETRY
    CALL K_REPEAT
    JMP K_WAIT
K_SEND:
    CALL K_PLAN
    SPHL
    MVI A,89
    STA K_REPLY
    MVI A,2
    STA K_EXTRA
    CALL K_INIT_DATA
    XRA A
    STA K_EXTRA
    MVI A,83
    CALL K_EXCHANGE
    CALL K_NEGOTIATE
    SPHL
    XCHG
    LHLD K_LIMIT
    DAD D
    SHLD K_LIMIT            ; exclusive end of the quoted send buffer
    JMP BATCH_NEXT_FILE
K_FILE:
    CALL W_FORMAT
    MOV B,L
    LHLD W_LIMIT
    MOV A,B
    SUB L
    DCR A
    MOV B,A
    ; The extension separator is the only possible prefix in NAME.XX.
    LDA K_BIN
    CPI 46
    JNZ K_FILENAME
    INR B
K_DOT:
    MOV A,M
    CPI 46
    INX H
    JNZ K_DOT
    MOV C,M
    INX H
    MOV A,M
    INX H
    MOV M,A
    DCX H
    MOV M,C
    DCX H
    MVI M,46
    DCX H
    MVI M,35
K_FILENAME:
    LDA K_SHORT
    CMP B
    JC X_FAIL
    MVI A,70
    CALL K_EXCHANGE
K_FILL:
    LHLD W_LIMIT
    SHLD K_OUT
K_GATHER:
    CALL W_SOURCE
    JZ K_SHORT_DATA
    MOV A,M
    INX H
    SHLD XPTR
    CALL K_ENCODE
    ; HL is the new write pointer. A byte needs at most three slots.
    LDHI 3
    LHLD K_LIMIT
    RST X_LESS
    JNC K_GATHER
K_SHORT_DATA:
    LHLD W_LIMIT
    MOV B,H
    MOV C,L
    LHLD K_OUT
    DSUB
    MOV A,H
    ORA L
    JZ K_SEND_EOF
    MVI A,68
    CALL K_EMIT_WORD
    CALL K_SENT
    CALL X_PROGRESS
    JMP K_FILL
K_SEND_EOF:
    MVI B,0
    MVI A,90
    CALL K_EXCHANGE
    JMP BATCH_NEXT_FILE
K_BREAK:
    MVI B,0
    MVI A,66
    CALL K_EXCHANGE
    JMP X_SUCCESS
K_ENCODE:
    LHLD K_OUT
    MOV B,A
    LDA K_BIN
    ORA A
    JZ K_CONTROL
    MOV C,A
    MOV A,B
    ANI 128
    JZ K_CONTROL
    MOV A,C
    CALL K_PUT
    MOV A,B
    ANI 127
    MOV B,A
K_CONTROL:
    MOV A,B
    ANI 127
    CPI 32
    JC K_ESCAPE
    CPI 127
    JZ K_ESCAPE
    CPI 35
    JZ K_LITERAL_OUT
    MOV C,A
    LDA K_BIN
    CMP C
    JNZ K_RAW
K_LITERAL_OUT:
    MVI A,35
    CALL K_PUT
    JMP K_RAW
K_ESCAPE:
    MVI A,35
    CALL K_PUT
    MOV A,B
    XRI 64
    MOV B,A
K_RAW:
    MOV A,B
    CALL K_PUT
    SHLD K_OUT
    RET
K_PUT:
    MOV M,A
    INX H
    RET
