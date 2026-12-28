; F7. The browser and terminal parser have independent workspaces.
; XSP is the common unwind point for cancel, timeout and file errors.
TRANSFER:
    XRA A
    STA B_RETURN
    STA B_DEFAULT
    STA B_AUTO
    CALL B_BEGIN
    ; Stock TERM may be holding all free memory for an F2 download.
    ; Check before testing space or borrowing the previous byte at FAC6h.
    LDA 0xfac2
    ORA A
    LXI H,A_BUSY
    JNZ X_REFUSE
    ; Leave headroom for the saved state, ROM calls and interrupts.
    LHLD 0xfbb6
    LXI D,B_FRAME_SPACE
    DAD D
    JC X_NO_ROOM
    LDSI 0
    XCHG
    RST X_LESS
    JC X_NO_ROOM
X_SAVE_FRAME:
    LXI D,W_BASE
    MVI B,15
    XRA A
W_SAVE:
    LHLX
    PUSH H
    STAX D
    INX D
    STAX D
    INX D
    DCR B
    JNZ W_SAVE
X_SAVE_STATE:
    RST RX_PENDING
    LDA 0xfaad
    STA X_LABELS
    XRA A
    STA 0xfaad               ; LABEL must not overwrite a remote row during F7
    STA X_COMMITTED
    LXI H,0
    SHLD XCAN                ; clear XCAN and XSEEN together
    STA XREJECT
    STA XTYPE
    STA XDEVICE
    DAD SP
    SHLD XSP
    CALL BOOK_ACTIVE
    JZ BOOK_START
    ORA A
    JNZ S_OPEN
    SHLD W_LIMIT
    LDA ZD_ACCEPT
    ORA A
    JNZ ZD_OPEN
    JMP B_START
W_SELECT:
    STA W_PROTO
    CPI 75
    JZ K_SELECT
    CPI 89
    JZ Y_SELECT
    CPI 90
    JZ Z_SELECT
    LXI D,64496
    CALL W_ALLOC
    SPHL
X_SELECTED:
    CALL B_AUTOMATIC
    JNZ B_PATH
    CALL W_RECEIVING
    LXI H,X_RX_DISK
    JZ X_PROMPT
    LXI H,X_TX_DISK
X_PROMPT:
    RST X_PRINT
X_BASENAME:
    CALL W_CLEAR_NAME
    LXI H,XNAME
X_NAME:
    CALL X_KEY
    CPI 13
    JZ X_ENTER
    CPI 44
    JZ BATCH_COMMA
    CPI 8
    JZ X_BACK
    CPI 127
    JZ X_BACK
    CPI 0x3b
    JZ X_BAD_DEVICE
    CPI 0x3a
    JZ X_PREFIX
    CPI 0x2e
    JZ X_SUFFIX
    MOV C,A
    MOV A,B
    CPI 6
    JZ X_NAME
    MOV A,C
    CALL W_ALNUM
    JNC X_NAME
    MOV M,A
    INX H
    INR B
    CALL X_OUT
    JMP X_NAME
; Parse a device before reusing the six-byte field for the basename.
; Never silently turn a disk path into a similarly named RAM file.
X_PREFIX:
    MVI A,0x3a
    CALL X_OUT
    LDA XDEVICE
    ORA A
    JNZ X_BAD_DEVICE
    MOV A,B
    CPI 1
    JZ X_DRIVE
    CPI 3
    JNZ X_BAD_DEVICE
    LXI H,XNAME
    LXI D,X_RAM
    CALL MATCH
    JNZ X_BAD_DEVICE
    MVI A,1
    JMP X_SET_DEVICE
X_DRIVE:
    LDA XNAME
    SUI 0x30
    CPI 2
    JNC X_BAD_DEVICE
    ADI 2
X_SET_DEVICE:
    STA XDEVICE
    JMP X_BASENAME
X_RAM:
    .text "RAM"
X_BAD_DEVICE:
    ; Consume the rest of the local line so it cannot leak to the host.
    CALL X_KEY
    CPI 13
    JNZ X_BAD_DEVICE
    LXI H,X_DEVICE_ERROR
    JMP X_DONE
X_DEVICE_ERROR:
    .hex 0d 0a
    .msg "Unsupported device or DVI unavailable"
    .hex 0d 0a 00
X_BACK:
    MOV A,B
    ORA A
    JZ X_NAME
    DCX H
    MVI M,32
    DCR B
    CALL X_ERASE_CHAR
    JMP X_NAME
X_ERASE_CHAR:
    MVI A,8
    CALL X_OUT
    MVI A,32
    CALL X_OUT
    MVI A,8
    JMP X_OUT
X_SUFFIX:
    MOV A,B
    ORA A
    JZ X_NAME
    MVI A,0x2e
    CALL X_OUT
    CALL X_KEY
    ANI 0xdf
    PUSH PSW
    CALL W_EXTENSION
    JC X_BAD_NAME
    POP PSW
    CALL X_OUT
    CALL X_KEY
    ANI 0xdf
    CMP C
    JNZ X_BAD_NAME
    CALL X_OUT
    CALL X_KEY
    CPI 44
    JZ BATCH_ADD_MORE
    CPI 13
    JNZ X_BAD_NAME
    JMP X_PATH
X_ENTER:
    MOV A,B
    ORA A
    JZ Z_BATCH_PICK
    JMP X_PATH
B_PATH:
    CALL B_SET_DEVICE
X_PATH:
    LDA XDEVICE
    ORA A
    JNZ X_EXPLICIT
    LDA B_DEFAULT
    STA XDEVICE
X_EXPLICIT:
    LDA W_PROTO
    CPI 65
    JZ A_OPEN
    CALL B_COMMIT
    CALL Z_PROTOCOL
    JZ Z_PATH
    CPI 75
    JZ BATCH_ADD_LAST
    CPI 89
    JZ BATCH_ADD_LAST
W_OPEN:
    CALL W_DEVICE
    JNC D_OPEN
    LXI H,0
    SHLD XSLOT
    LXI H,0xf9ba            ; first user directory slot
X_SCAN:
    MOV A,M
    CPI 255
    JZ X_MISSING
    CPI 128
    JC X_FREE
    PUSH H
    INX H
    INX H
    INX H
    LXI D,XNAME
    CALL MATCH_NAME
    POP H
    JZ X_FOUND
    JMP X_ADVANCE
X_FREE:
    SHLD XSLOT
X_ADVANCE:
    LDHI 11
    XCHG
    JMP X_SCAN
X_MISSING:
    CALL BOOK_ACTIVE
    JZ BOOK_MISSING
    CALL W_SENDING
    LXI H,X_NOT_FOUND
    JZ W_ERROR
    CALL M_MODE
    JZ M_RAM_SLOT
X_NEED_SLOT:
    LHLD XSLOT
    MOV A,H
    ORA L
    LXI H,X_FULL
    JZ W_ERROR
    LHLD 0xfbb6
    SHLD XPTR
    JMP X_RECEIVE
X_FOUND:
    CALL W_RECEIVING
    JZ X_EXISTS
    SHLD XSLOT
    ; Only send ordinary, visible RAM files within their type's arena.
    MOV B,M
    INX H
    XCHG
    LHLX
    SHLD XPTR
    CALL BOOK_ACTIVE
    JZ BOOK_FOUND
    LDA XTYPE
    CPI 0x42
    JZ X_BA_SIZE
    ORA A
    JNZ X_CO_SIZE
    MOV A,B
    CPI 0xc0
    JNZ X_BAD_NAME
    CALL W_DO_START
    RST X_LESS
    JC X_BAD_NAME
    LHLD 0xfbb0
    XCHG
    LHLD XPTR
X_DO_SIZE:
    RST X_LESS
    JNC X_BAD_NAME
    MOV A,M
    CPI 26
    JZ X_SIZE
    INX H
    JMP X_DO_SIZE
X_BA_SIZE:
    MOV A,B
    CPI 0x80
    JNZ X_BAD_NAME
    LHLD 0xfac0
    INX H
    XCHG
    LHLD XPTR
    RST X_LESS
    JC X_BAD_NAME
    LHLD 0xf99a            ; unsaved BASIC follows all saved programs
    XCHG
    LHLD XPTR
    CALL X_BASIC
    JMP X_SIZE
X_CO_SIZE:
    MOV A,B
    CPI 0xa0
    JNZ X_BAD_NAME
    LHLD 0xfbb0
    XCHG
    LHLD XPTR
    RST X_LESS
    JC X_BAD_NAME
    LXI D,6
    DAD D
    JC X_BAD_NAME
    XCHG
    LHLD 0xfbb2
    RST X_LESS
    JC X_BAD_NAME
    LHLD XPTR
    CALL X_CO_END
    JC X_BAD_NAME
    XCHG
    LHLD 0xfbb2
    RST X_LESS
    JC X_BAD_NAME
    XCHG
X_SIZE:
    SHLD XEND
    JMP M_SOURCE

X_DISK_ROOM:
    LXI H,X_FULL
    JMP W_ERROR
X_NO_ROOM:
    LXI H,X_FULL
X_REFUSE:
    RST X_PRINT
    JMP UI_SHOW

; Carry when HL < DE.
X_KEY:
    CALL B_WAIT
    JNC X_ORDINARY
    CPI 255
    JZ B_BACK_NAME
    JMP X_KEY
X_ORDINARY:
    CPI 27
    JZ X_LOCAL
    RET
B_BACK_NAME:
    LDA ZD_ACCEPT
    ORA A
    JNZ X_LOCAL
    JMP B_PROTOCOL
X_PRINT_LOOP:
    MOV A,M
    ORA A
    RZ
    JM X_SPACES
    CPI 1
    JZ X_CONTINUE
X_CHARACTER:
    CALL X_OUT
    INX H
    JMP X_PRINT_LOOP
; As in the menu painter, 80h..A8h pad through a column, A9h..FFh expand phrases,
; and 01h followed by an address continues at a shared suffix.
X_SPACES:
    CPI 169
    JNC X_WORD
    LDA P_COLUMN
    ORI 128
    CMP M
    MVI A,32
    JNC X_CHARACTER
    CALL X_OUT
    JMP X_SPACES
X_WORD:
    PUSH H
    PUSH D
    CALL LCD_WORD
    POP D
X_WORD_NEXT:
    MOV A,M
    ORA A
    JM X_FINAL
    CALL X_OUT
    INX H
    JMP X_WORD_NEXT
X_FINAL:
    ANI 127
    POP H
    JMP X_CHARACTER
; A9..FF complement to an index. Start at 2*i and add one stride
; for every remaining entry beyond each length boundary. D stays zero.
LCD_WORD:
    CMA
    MOV E,A
    MVI D,0
    LXI H,LCD_WORDS
    DAD D
    DAD D
    SUI LCD_N2
    RC
    MOV E,A
    DAD D
    SUI LCD_N3
    RC
    MOV E,A
    DAD D
    SUI LCD_N4
    RC
    MOV E,A
    DAD D
    SUI LCD_N5
    RC
    MOV E,A
    LXI H,LCD_OFFSETS
    DAD D
    MOV E,M
    LXI H,LCD_LONG
    DAD D
    RET
X_CONTINUE:
    INX H
    MOV A,M
    INX H
    MOV H,M
    MOV L,A
    JMP X_PRINT_LOOP
X_LOCAL:
    LXI H,X_CANCELLED
    JMP X_DONE
X_BAD_NAME:
    LXI H,X_BAD_FILE
    JMP W_ERROR
X_EXISTS:
    LXI H,X_CONFLICT
    JMP W_ERROR
X_ABORT:
    LXI H,X_CANCELLED
X_STOP:
    CALL LOCAL_ACTIVE
    JNZ X_DONE             ; a local disk save has no transfer peer
    CALL M_PROTOCOL
    JZ X_DONE
    CPI 65
    JZ X_DONE             ; ASCII has no cancellation frame
    PUSH H
    CPI 75
    JZ K_CANCEL
    CPI 90
    MVI B,2
    JNZ X_CAN
    MVI B,8
X_CAN:
    MVI A,24
    RST SEND
    DCR B
    JNZ X_CAN
    POP H
X_DONE:
    CALL LOCAL_ACTIVE
    JNZ X_UNWIND
    CALL M_PROTOCOL
    JZ E_ERROR
    CPI 65
    CZ A_CLOSE
X_UNWIND:
    XCHG
    LHLD XSP
    SPHL
    XCHG
    CALL X_RESULT
    LDA X_COMMITTED
    ORA A
    JZ X_FLOW_LIVE
    LHLD X_FLOW
    SHLD 0xff40
    LDA X_ENABLE
    STA 0xff42
X_FLOW_LIVE:
    LDA X_LABELS
    STA 0xfaad
    CALL BOOK_ACTIVE
    JZ X_POP_W
    ORA A
    JNZ S_RETURN
X_POP_W:
    LXI D,W_AFTER
    MVI B,15
W_RESTORE:
    POP H
    DCX D
    DCX D
    SHLX
    DCR B
    JNZ W_RESTORE
    CALL BOOK_ACTIVE
    JZ BOOK_RETURN
    LDA B_RETURN
    MOV C,A
    ; Clear both five-byte runs without touching the adjacent history state.
    LXI H,UI_PARENT
    MVI B,5
    CALL CLEAR_KEYS
    LXI H,B_AUTO
    MVI B,5
    CALL CLEAR_KEYS
    MOV A,C
    ORA A
    JNZ MENU_OPEN
    JMP UI_SHOW

; The ROM time buffers are snapshots. Bound the idle poll count instead.
; Each unit is roughly one second at the stock CPU speed.
X_READ_THREE:
    MVI A,3
X_READ:
    PUSH B
    PUSH D
    PUSH H
    MOV B,A
    ; B_COMMIT disables software flow during packet transfers. A queued
    ; byte needs just the fast gate, which still checks SHIFT+BREAK.
    LDA 0xff86
    ORA A
    JNZ X_GOT
X_INTERVAL:
    LXI D,2200
X_POLL:
    RST RX_PENDING
    JNZ X_GOT
    CALL KEY_PENDING
    JZ X_TICK
    CALL READ_KEY
    JC X_TICK
    CPI 27
    JZ X_ABORT
X_TICK:
    DCX D
    MOV A,D
    ORA E
    JNZ X_POLL
    DCR B
    JNZ X_INTERVAL
    STC
    JMP X_RETURN
X_GOT:
    CALL RTS_POLL
    CALL DIRECT_READ
    JC X_RETURN
    JZ X_RETURN
    CALL RECEIVE             ; let the ROM handle errors
X_RETURN:
    POP H
    POP D
    POP B
    RET

W_DO_START:
    LHLD 0xfbae
    XCHG
    LHLD XPTR
    RET
