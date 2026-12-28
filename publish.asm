; End of receive. Validate the staged RAM file or finish a disk file,
; then dispatch protocol completion and display the result.
; Validate the entire staged file before touching the directory.
X_EOT:
    LDA XREJECT
    ORA A
    JNZ X_BAD_BLOCK
    CALL Y_PROTOCOL
    JZ Y_EOT
W_VALIDATE:
    CALL W_DEVICE
    JNC D_FINISH
    LHLD XPTR
    XCHG
    LHLD 0xfbb6
    LDA XTYPE
    CPI 0x42
    JZ X_BA_CHECK
    ORA A
    JNZ X_CO_CHECK
    ; W_STORE leaves room at XPTR for the final Ctrl-Z. Use it to
    ; bound the scan, then validate any earlier padding as before.
    MVI A,26
    STAX D
X_SCAN_TEXT:
    CMP M
    INX H
    JNZ X_SCAN_TEXT
    DCX H
    RST X_EQUAL
    JZ X_TERMINATE
    SHLD XNEXT
X_PAD_LOOP:
    MOV A,M
    CPI 26
    JNZ X_INVALID
    INX H
    RST X_EQUAL
    JNZ X_PAD_LOOP
    LHLD XNEXT
X_TERMINATE:
    INX H
    JMP X_COMMIT
; Parse a native tokenized BASIC program in [HL, DE). Never follow
; the source machine's absolute next-line addresses. Return HL just
; beyond the zero link. A malformed line unwinds through X_DONE.
X_BASIC:
    XRA A
    STA XFIRST
X_LINE:
    CALL X_GET_BASIC
    MOV B,A
    CALL X_GET_BASIC
    ORA B
    RZ
    CALL X_GET_BASIC
    MOV C,A
    CALL X_GET_BASIC
    MOV B,A
    CPI 255
    JNZ X_LINE_NUMBER
    MOV A,C
    CPI 250
    JNC X_BAD_BASIC
X_LINE_NUMBER:
    PUSH H
    LHLD XPREV
    LDA XFIRST
    ORA A
    JZ X_SAVE_NUMBER
    DSUB
    JNC X_BAD_BASIC
X_SAVE_NUMBER:
    MOV L,C
    MOV H,B
    SHLD XPREV
    POP H
    MVI A,1
    STA XFIRST
    MVI B,0
X_BODY:
    CALL X_GET_BASIC
    ORA A
    JZ X_EOL
    INR B
    JZ X_BAD_BASIC
    JMP X_BODY
X_EOL:
    MOV A,B
    ORA A
    JZ X_BAD_BASIC
    JMP X_LINE
X_GET_BASIC:
    RST X_LESS
    JNC X_BAD_BASIC
    MOV A,M
    INX H
    RET
X_BAD_BASIC:
    CALL W_SENDING
    JZ X_BAD_NAME
    JMP X_INVALID

X_BA_CHECK:
    CALL X_BASIC
    SHLD XNEXT
    LDA W_EXACT
    ORA A
    JZ X_BA_PADDED
    RST X_EQUAL
    JNZ X_INVALID
X_BA_PADDED:
    CALL W_PADDING
X_BA_PAD:
    RST X_EQUAL
    JZ X_BA_WORK
    DCX B
    MOV A,B
    ORA C
    JZ X_INVALID
    MOV A,M
    ORA A
    JZ X_BA_ADV
    CPI 26
    JNZ X_INVALID
X_BA_ADV:
    INX H
    JMP X_BA_PAD
X_BA_WORK:
    ; The unsaved workspace must end exactly at the text boundary.
    LHLD 0xfbae
    XCHG
    LHLD 0xf99a
    CALL X_BASIC
    RST X_EQUAL
    JNZ X_INVALID
    LHLD XNEXT
    JMP X_COMMIT

X_CO_CHECK:
    RST X_EQUAL
    JZ X_INVALID
    PUSH H
    PUSH D
    LXI D,6
    DAD D
    POP D
    XCHG
    RST X_LESS
    XCHG
    POP H
    JC X_INVALID
    ; .CO header has load address, payload length and entry address.
    ; Only the declared bytes belong to the file, never XMODEM padding.
    PUSH D
    CALL X_CO_END
    POP D
    JC X_INVALID
    MOV A,E
    SUB L
    MOV C,A
    MOV A,D
    SBB H
    JC X_INVALID
    ORA C
    JZ X_COMMIT
    LDA W_EXACT
    ORA A
    JNZ X_INVALID
    PUSH H
    CALL W_PADDING
    DAD B
    JC X_INVALID
    XCHG
    RST X_LESS
    POP H
    JNC X_INVALID
    JMP X_COMMIT
X_CO_END:
    INX H
    INX H
    MOV E,M
    INX H
    MOV D,M
    INX H
    INX H
    INX H
    DAD D
    RET
X_INVALID:
    LXI H,X_BAD_FILE
    JMP X_STOP

; Like BASIC, insert documents before the clipboard. TEXT scans past
; zero padding when closing its edit gap. A following CO header can
; begin with zero, so keep the clipboard's Ctrl-Z between them.
; Carry if DO start <= clipboard < CO start. Preserve the length in BC.
X_CLIP:
    LHLD 0xfbae
    XCHG
    LHLD 0xf9a5
    RST X_LESS
    JC X_CLIP_BAD
    XCHG
    LHLD 0xfbb0
    XCHG
    RST X_LESS
    RET

; For .CO only the variables move. Three reversals do this in place.
; All bounds have been checked and the option bank has interrupts off.
X_COMMIT:
    SHLD XEND
    XCHG
    LHLD 0xfbb6
    MOV A,E
    SUB L
    MOV C,A
    MOV A,D
    SBB H
    MOV B,A
    LDA XTYPE
    CPI 0x42
    LHLD 0xf99a
    JZ X_AT_END
    ORA A
    LHLD 0xfbb2
    JNZ X_AT_END
    CALL X_CLIP
    JNC X_INVALID
X_AT_END:
    SHLD XSTART
    XCHG
    LHLD 0xfbb6
    RST X_EQUAL
    JZ X_PUBLISH
    XCHG
    PUSH B
    CALL X_REVERSE
    LHLD XEND
    XCHG
    LHLD 0xfbb6
    CALL X_REVERSE
    LHLD XEND
    XCHG
    LHLD XSTART
    CALL X_REVERSE
    POP B
X_PUBLISH:
    LDA XTYPE
    CPI 0x43
    JZ X_PUBLISH_CO
    ; Relocate every active RAM entry at or above the insertion.
    ; The REX launcher and previously saved programs precede XSTART.
    CALL X_FIX_ALL
    JMP X_FIX_END
X_FIX_ALL:
    LXI H,0xf962
X_FIX:
    MOV A,M
    CPI 255
    RZ
    ANI 0x90
    CPI 0x80
    INX H
    JNZ X_SKIP
    XCHG
    PUSH D
    LHLX
    XCHG
    LHLD XSTART
    XCHG
    RST X_LESS
    POP D
    JC X_KEEP_ENTRY
    DAD B
    SHLX
X_KEEP_ENTRY:
    XCHG
X_SKIP:
    LDHI 10
    XCHG
    JMP X_FIX
X_FIX_END:
    LHLD 0xfbb0
    DAD B
    SHLD 0xfbb0
    LDA XTYPE
    CPI 0x42
    JZ X_PUBLISH_BASIC
    MVI A,0xc0
    JMP X_BOUNDARIES
X_PUBLISH_BASIC:
    LHLD XSTART
    XCHG
    LHLD 0xf67c
    RST X_LESS
    JC X_TEXT_START
    XCHG
    LHLD 0xfbae
    RST X_LESS
    JC X_TEXT_START
    RST X_EQUAL
    JZ X_TEXT_START
    XCHG
    DAD B
    SHLD 0xf67c
X_TEXT_START:
    LHLD 0xfbae
    DAD B
    SHLD 0xfbae
    MVI A,0x80
    JMP X_BOUNDARIES
X_PUBLISH_CO:
    MVI A,0xa0
X_BOUNDARIES:
    PUSH PSW
    LHLD 0xfbb2
    DAD B
    SHLD 0xfbb2
    LHLD 0xfbb4
    DAD B
    SHLD 0xfbb4
    LHLD XEND
    SHLD 0xfbb6
    LHLD XSLOT
    XCHG
    INX D
    LHLD XSTART
    SHLX
    INX D
    INX D
    CALL B_COPY_OUT
    LHLD XSLOT
    POP PSW
    MOV M,A
    CPI 0x80
    JNZ W_CONFIRMED
    LHLD XSTART
    CALL X_RELINK
    LHLD 0xf99a
    CALL X_RELINK
W_CONFIRMED:
    CALL M_PROTOCOL
    JZ M_COPIED
    CPI 65
    JZ X_SUCCESS          ; no ACK on a text connection
    CPI 75
    JZ K_COMMITTED
    CPI 90
    JZ Z_COMMITTED
    MVI A,6
    RST SEND
    CALL Y_PROTOCOL
    JZ Y_NEXT_HEADER
    JMP X_SUCCESS
; 05F4h walks zero-delimited line bodies from DE and writes new links.
X_RELINK:
    XCHG
    PUSH H
    LXI H,0x05f4
    JMP ROM_CALL
X_SUCCESS:
    LXI H,X_OK
    JMP X_DONE

; Reverse [HL,DE) in RAM. Stop when the pointers meet or cross.
; Save BC once around all three passes to keep the final ACK prompt.
X_REVERSE:
    DCX D
    MOV A,L
    SUB E
    MOV A,H
    SBB D
    RNC
    MOV B,M
    LDAX D
    MOV M,A
    MOV A,B
    STAX D
    INX H
    JMP X_REVERSE

X_MENU:
    .msg "Files "
    .hex 00
X_PROTOCOL:
    .hex 0d 0a
    .lcd "F1 ASCII            F4 YMODEM"
    .hex 0d 0a
    .lcd "F2 XMODEM           F5 ZMODEM"
    .hex 0d 0a
    .lcd "F3 XMODEM-1K        F6 Kermit"
    .hex 0d 0a
    .hex 01
    .WORD MENU_FOOTER
X_RX_DISK:
    .hex 0d 0a
    .msg "Receive RAM: 0: 1: ? "
    .hex 00
X_TX_DISK:
    .hex 0d 0a
    .msg "Send RAM: 0: 1: ? "
    .hex 00
X_BITS:
    .hex 0d 0a
    .msg "Transfer needs 8-bit STAT"
    .hex 0d 0a 00
X_OK:
    .hex 0d 0a
    .msg "Transfer complete"
    .hex 0d 0a 00
X_FAILED:
    .hex 0d 0a
    .msg "Transfer failed"
    .hex 0d 0a 00
X_CANCELLED:
    .hex 0d 0a
    .msg "Cancelled"
    .hex 0d 0a 00
X_BAD_FILE:
    .hex 0d 0a
    .msg "Invalid .DO, .CO or .BA"
    .hex 0d 0a 00
X_NOT_FOUND:
    .hex 0d 0a
    .msg "File not found"
    .hex 0d 0a 00
X_CONFLICT:
    .hex 0d 0a
    .msg "File exists"
    .hex 0d 0a 00
X_FULL:
    .hex 0d 0a
    .msg "RAM or directory full"
    .hex 0d 0a 00
