; Transfer file layer. Packet engines own framing, sequence and retries.
W_DEVICE:
    LDA XDEVICE
    CPI 2                    ; carry for RAM, zero for drive 0
    RET
W_SENDING:
    LDA XDIR
    CPI 83
    RET
W_RECEIVING:
    LDA XDIR
    CPI 82
    RET

; W_SPAN returns HL = next byte, DE = exclusive end. Z means exhausted.
; W_SOURCE advances to the next disk sector only on exhaustion. It can
; clobber all registers. Call only if the previous span can be released.
W_SOURCE:
    CALL W_SPAN
    RNZ
    CALL W_DEVICE
    JC W_EOF
    CALL D_AT_END
    RZ
    CALL D_LOAD
    JMP W_SOURCE
W_SPAN:
    LHLD XEND
    XCHG
    LHLD XPTR
    JMP X_EQUAL

; W_STORE takes A, destroys registers, and unwinds on failure.
; A complete half-sector is validated before the disk writer advances.
W_STORE:
    MOV C,A
    LDA XDEVICE
    CPI 2
    JNC W_DISK
    LHLD XPTR
    LXI D,257
    DAD D
    JC X_MEMORY
    LDSI 0
    XCHG
    RST X_LESS
    JC X_MEMORY
    JMP W_APPEND
W_DISK:
    CALL W_APPEND
    MOV A,L
    ANI 127
    RNZ
W_COMPLETE:
    SHLD XNEXT
    LXI D,65408             ; back up to the start of this 128-byte slice
    DAD D
    SHLD XPTR
    JMP D_ACCEPT
W_APPEND:
    LHLD XPTR
    MOV M,C
    INX H
    SHLD XPTR
    RET

; Finish a byte stream at the actual EOF. The disk validator must
; distinguish the peer's last byte from synthetic half-sector padding.
W_TAIL:
    CALL W_DEVICE
    JC W_VALIDATE
    CALL D_AT_END
    JZ W_VALIDATE
    ; Remember the real end byte for the disk validator. Never count
    ; locally generated padding as valid .CO or .BA content.
    LHLD XPTR
    MOV A,L
    ANI 127
    JZ W_VALIDATE
    MOV A,L
    STA XREJECT
    ; Complete the last half sector with native EOF padding.
W_PAD_TAIL:
    MVI M,26
    INX H
    MOV A,L
    ANI 127
    JNZ W_PAD_TAIL
    CALL W_COMPLETE
    XRA A
    STA XREJECT
    JMP W_VALIDATE

; Clear the six-character basename and default to .DO. Return B=0.
W_CLEAR_NAME:
    LXI H,0x4f44
    SHLD X_EXT
    LXI H,XNAME
    MVI B,6
    MVI A,32
    JMP FILL_BYTES

; Carry means valid. Convert ASCII letters to uppercase.
W_ALNUM:
    CPI 48
    JC W_INVALID
    CPI 58
    RC
    ANI 0xdf
    CPI 65
    JC W_INVALID
    CPI 91
    RET

; Given uppercase first letter A, set the native type and extension.
; Return the expected second letter in C, carry if unsupported.
W_EXTENSION:
    MVI C,79
    CPI 68
    RZ
    CPI 67
    JZ W_BINARY
    CPI 66
    JZ W_BASIC
    STC
    RET
W_BASIC:
    MVI C,65
W_BINARY:
    STA XTYPE
    STA X_EXT
    MOV A,C
    STA X_EXT2
    ORA A
    RET

; Serialize NAME.XX and NUL in the packet buffer. HL returns just past
; the terminator. Never transmit the local device prefix.
W_FORMAT:
    LHLD W_LIMIT
    XCHG
    LXI H,XNAME
    MVI B,6
W_BASE_CHAR:
    MOV A,M
    CPI 32
    JZ W_DOT
    STAX D
    INX H
    INX D
    DCR B
    JNZ W_BASE_CHAR
W_DOT:
    MVI A,46
    STAX D
    INX D
    LXI H,X_EXT
    MVI B,2
    CALL COPY_BRIDGE
    XCHG
    MVI M,0
    INX H
    RET
