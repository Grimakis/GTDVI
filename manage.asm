; Local operations borrow the Files frame. No serial handshake, flow
; snapshot or BASIC error handler. F8 always rescans after a result.
B_SELECTED:
    LDA B_POS
    CALL B_ADDRESS
    JMP B_COPY_IN
M_MODE:
    CALL LOCAL_ACTIVE
    RNZ
M_PROTOCOL:
    LDA W_PROTO
    CPI M_LOCAL
    RET

M_KEY:
    CALL B_WAIT
    RC
    CPI 27
    JZ B_EXIT
    ORA A
    RET
M_MENU:
    CALL B_HAS_FILES
    JZ B_KEYS
    CALL B_SELECTED
    LHLD XSP
    SPHL
    CALL B_CLEAN
    XRA A
    STA B_AUTO
    ; Keep closing Files distinct from cancelling a network transfer.
    ; Send and Receive both replace B_DEFAULT before protocol selection.
    MVI A,M_LOCAL
    STA B_DEFAULT
    LDA X_EXT
    CALL W_EXTENSION
    LDA B_SOURCE
    STA M_DEST
M_CHOICES:
    LXI H,M_TITLE
    CALL M_SCREEN
    LXI H,M_OPTIONS
    RST X_PRINT
    CALL T_ALLOWED
    LXI H,T_OPTION
    CZ X_PRINT
M_PICK:
    CALL M_KEY
    JNC M_PICK
    CPI 255
    JZ B_SCAN
    SUI 247
    CPI 4
    JZ T_CHOOSE
    JNC M_PICK
    STA M_ACTION
    CPI 3
    JZ M_DELETE
    CPI 2
    JZ M_RENAME
M_COPY:
    LXI H,M_COPY_MSG
    CALL M_SCREEN
    LXI H,B_DEVICES
    RST X_PRINT
M_DEVICE:
    CALL M_KEY
    JNC M_DEVICE
    CPI 255
    JZ M_CHOICES
    SUI 247
    CPI 4
    JNC M_DEVICE
    STA M_DEST
    LXI H,M_COPY_MSG
    JMP M_EDIT
M_DEFAULT_NAME:
    LXI H,XNAME
    LXI D,M_NAME
    JMP COPY_NAME
M_RENAME:
    LDA B_SOURCE
    STA M_DEST
    LXI H,M_RENAME_MSG
M_EDIT:
    CALL M_SCREEN
    CALL M_DEFAULT_NAME
    LDA B_SOURCE
    MOV B,A
    LDA M_DEST
    CMP B
    JZ M_NEW
    LXI H,M_KEEP
    RST X_PRINT
M_NEW:
    CALL P_ROW6
    LXI H,M_PROMPT
    RST X_PRINT
    LDA M_DEST
    CALL M_PREFIX
    LXI H,M_NAME
    MVI B,0
    CALL M_EDITING
    JZ E_PREFILL
M_TYPE:
    CALL B_WAIT
    JC M_BACK
    CPI 27
    JNZ M_CHAR
    CALL M_EDITING
    JZ E_DISCARD
    JMP B_EXIT
M_CHAR:
    CPI 13
    JZ M_ENTER
    CPI 8
    JZ M_ERASE
    CPI 127
    JZ M_ERASE
    CALL W_ALNUM
    JNC M_TYPE
    MOV C,A
    MOV A,B
    CPI 6
    JZ M_TYPE
    MOV A,C
    MOV M,A
    INX H
    INR B
    CALL X_OUT
    JMP M_TYPE
M_ERASE:
    MOV A,B
    ORA A
    JZ M_TYPE
    DCR B
    DCX H
    CALL X_ERASE_CHAR
    JMP M_TYPE
M_BACK:
    CPI 255
    JNZ M_TYPE
    CALL M_EDITING
    JZ E_DISCARD
    CPI 1
    JZ M_COPY
    JMP M_CHOICES
M_ENTER:
    MOV A,B
    ORA A
    JNZ M_PAD
    LDA B_SOURCE
    MOV C,A
    LDA M_DEST
    CMP C
    JZ M_TYPE
    CALL M_DEFAULT_NAME
    JMP M_START
M_PAD:
    CPI 6
    JZ M_PADDED
    MVI M,32
    INX H
    INR A
    JMP M_PAD
M_PADDED:
    CALL M_EDITING
    JZ E_STORE
    JMP M_START
M_DELETE:
    ; Show the confirmation keys instead of the usual Files footer.
    CALL B_REDRAW
    LXI H,M_DELETE_MSG
    CALL M_HEADER
    LXI H,M_CONFIRM
    RST X_PRINT
    CALL M_ASK
    JC M_CHOICES
M_START:
    CALL B_BEGIN
    LXI H,M_TITLE
    CALL M_HEADER
    CALL P_ROW5
    LXI H,M_WORK
    RST X_PRINT
    LDA M_ACTION
    CPI 1
    JNZ M_RUN
    CALL P_ROW7
    LXI H,M_BLOCKS
    RST X_PRINT
    XRA A
    STA XTRY
M_RUN:
    MVI A,M_LOCAL
    STA W_PROTO
    MVI A,1
    STA W_EXACT
    MVI A,83
    STA XDIR
    CALL B_SET_DEVICE
    ; Reserve the other stream's context below the saved frame.
    CALL M_CONTEXT
    SHLD W_LIMIT
    SPHL
    JMP W_OPEN

M_SCREEN:
    PUSH H
    CALL B_REDRAW
    CALL M_FOOT
    JMP M_POSITION
M_HEADER:
    PUSH H
M_POSITION:
    CALL P_ROW3
    POP H
    RST X_PRINT
    CALL B_FULL_NAME
    CALL B_EOL
    JMP B_EOL
M_RESULT:
    XCHG
    LHLD XSP
    SPHL
    XCHG
    CALL M_REPORT
    JMP M_FINISH
M_REPORT:
    PUSH H
    LXI H,0x0105
    LXI D,0xfea0
    CALL P_ERASE
    CALL M_FOOT_READY
    POP H
    JMP X_PRINT
M_FOOT:
    CALL P_ROW8
    LXI H,MENU_FOOTER
    JMP X_PRINT
M_FINISH:
    LHLD XSP
    SPHL
    MVI A,254
    STA W_PROTO
M_WAIT:
    CALL M_KEY
    JNC M_WAIT
    CPI 255
    JNZ M_WAIT
    JMP B_SCAN

M_CLOSED:
    .hex 0d 0a
    .msg "Files closed"
    .hex 00
M_TITLE:
    .msg "Manage "
    .hex 00
M_OPTIONS:
    .lcd "F1 Copy      F2 Rename      F3 Delete"
    .hex 00
M_COPY_MSG:
    .msg "Copy "
    .hex 00
M_RENAME_MSG:
    .msg "Rename "
    .hex 00
M_DELETE_MSG:
    .msg "Delete "
    .hex 00
M_CONFIRM:
    .msg "Permanently delete?"
M_CONFIRM_KEYS:
    .hex 0d 0a 0d 0a 01
    .WORD CONFIRM_KEYS
M_KEEP:
    .msg "Enter keeps name"
    .hex 00
M_PROMPT:
    .msg "Base name (1-6)  "
    .hex 00
M_WORK:
    .msg "Working..."
    .hex 00
M_BLOCKS:
    .msg "Blocks 0000 x 256 bytes"
    .hex 0d 0a
    .msg "Esc Cancel"
    .hex 00
M_COPIED:
    LDA M_ACTION
    CPI 5
    JZ E_SAVED
    LXI H,M_COPY_OK
M_NAMED:
    CALL M_REPORT
    LDA M_DEST
    CALL M_PREFIX
    LXI H,M_NAME
    CALL B_NAME
    JMP M_FINISH
M_COPY_OK:
    .hex 0d 0a
    .msg "Copied to "
    .hex 00
M_RENAMED:
    .hex 0d 0a
    .msg "Renamed to "
    .hex 00
M_DELETED:
    .hex 0d 0a
    .msg "Deleted"
    .hex 00

; RAM sources reach here after the same arena, type and EOF checks as
; Send. For Rename reuse the receive lookup, even in a full directory.
M_SOURCE:
    CALL M_MODE
    JNZ X_TRANSMIT
    CALL M_EDITING
    JZ T_EDIT
    CPI 1
    JZ M_STREAM
    LHLD XSLOT
    CPI 2
    JNZ M_KILL
    SHLD XSTART
    JMP M_TARGET
M_RAM_SLOT:
    LDA M_ACTION
    CPI 2
    JNZ X_NEED_SLOT
    LHLD XSTART
    INX H
    INX H
    INX H
    XCHG
    CALL B_COPY_OUT
    JMP M_RENAME_OK

; Use the US ROM's typed KILL tails with HL=entry, DE=file.
; Guard the current BASIC program as the interpreter does at 2005h.
M_KILL:
    XCHG
    LHLD XPTR
    XCHG
    CALL M_KILL_ROM
M_REMOVED:
    LXI H,M_DELETED
    JMP M_RESULT
M_KILL_ROM:
    MOV A,M
    PUSH H
    CPI 192
    LXI H,0x1fbf
    JZ ROM_CALL
    CPI 160
    LXI H,0x1fd9
    JZ ROM_CALL
    LHLD 0xf67c
    RST X_EQUAL
    JZ X_BAD_NAME
    LXI H,0x2017
    JMP ROM_CALL

; D_FOUND leaves DE at the directory entry and C at its sector.
M_DISK:
    LDA M_ACTION
    CPI 1
    JNZ M_CHANGE
    ; Only sector and traversal FAT remain live after opening a reader.
    ; Move them below the context, above SP. The writer can now use
    ; the normal five disk pages or grow a RAM file up to the stack.
    CALL D_FAT
    XCHG
    LHLD W_LIMIT
    MVI L,0
    DCR H
    DCR H
    MOV A,H
    STA D_PAGE
    SHLD W_LIMIT
    SPHL
    INR H
    XCHG
    CALL D_COPY_PAGE
    CALL D_LOAD
M_STREAM:
    CALL M_SWAP
M_TARGET:
    LXI H,M_NAME
    CALL B_COPY_IN
    LDA M_DEST
    STA XDEVICE
    MVI A,82
    STA XDIR
    JMP W_OPEN

; Alternate only at span boundaries. No size counter or whole-file
; allocation. XFIRST and XPREV travel with each BASIC parser.
M_NEXT:
    CALL M_POLL
    CALL M_SWAP
    MVI A,83
    STA XDIR
    CALL W_SOURCE
    PUSH PSW
    SHLD M_PTR
    XCHG
    SHLD M_END
    SHLD XPTR
    CALL M_SWAP
    MVI A,82
    STA XDIR
    POP PSW
    JZ W_TAIL
    LHLD M_PTR
M_BYTE:
    MOV A,M
    INX H
    PUSH H
    CALL W_STORE
    LXI H,XTRY
    INR M
    CZ X_PROGRESS
    LDA XTRY
    ; Poll within one 2400-baud byte even between disk transactions.
    ANI 15
    CZ M_POLL
    POP H
    XCHG
    LHLD M_END
    RST X_EQUAL
    XCHG
    JNZ M_BYTE
    JMP M_NEXT
M_POLL:
    CALL B_DRAIN
    CALL KEY_PENDING
    RZ
    CALL READ_KEY
    RC
    CPI 27
    RNZ
    JMP X_LOCAL
M_CONTEXT:
    LHLD XSP
    LXI D,M_RESERVE
    DAD D
    RET
M_SWAP:
    CALL M_CONTEXT
    LXI D,XDEVICE
    MVI B,2
    CALL M_EXCHANGE
    LXI D,XPTR
    MVI B,M_STATE_BYTES
M_EXCHANGE:
    LDAX D
    MOV C,M
    MOV M,A
    MOV A,C
    STAX D
    INX D
    INX H
    DCR B
    JNZ M_EXCHANGE
    RET

; Delete frees only a private FAT until all incoming references are
; accounted for. Revisiting an already freed cluster rejects cycles.
M_CHANGE:
    MOV A,E
    STA D_OFFSET
    MOV A,C
    STA D_DIRSEC
    LDA M_ACTION
    CPI 2
    JZ M_CHECK_DIR
    CALL D_FAT
    LDA D_CLUSTER
M_FREE:
    MOV L,A
    CALL D_CHECK_USED
    MVI M,255
    CPI 80
    JC M_FREE
    ; No remaining FAT link may enter the released chain.
    MVI L,0
M_LINK:
    MOV A,M
    CPI 80
    JC M_CHECK_LINK
M_LINK_NEXT:
    INR L
    MOV A,L
    CPI 80
    JC M_LINK
M_CHECK_DIR:
    CALL D_FIRST_LIVE
M_ENTRY:
    JZ M_APPLY
    LDA M_ACTION
    CPI 2
    JNZ M_OWNER
    PUSH H
    LXI D,M_NAME
    CALL MATCH_NAME
    POP H
    JZ X_EXISTS
    JMP M_ADVANCE
M_OWNER:
    LDA D_DIRSEC
    CMP C
    JNZ M_OTHER
    LDA D_OFFSET
    CMP L
    JZ M_ADVANCE
M_OTHER:
    PUSH H
    MOV A,L
    ADI 10
    MOV L,A
    MOV A,M
    CPI 80
    JNC D_UNSAFE
    INR H
    MOV L,A
    CALL D_CHECK_USED
    POP H
M_ADVANCE:
    CALL D_NEXT_LIVE
    JMP M_ENTRY
M_APPLY:
    CALL D_RECHECK
    CALL M_EDITING
    JZ E_OPEN
    CPI 6
    JZ E_REOPEN
    PUSH H
    CALL D_INVALIDATE
    POP H
    LDA M_ACTION
    CPI 2
    JZ M_DISK_NAME
    ; Retire the name before releasing space. An interrupted delete
    ; can strand clusters but cannot leave a live file pointing at free space.
    MVI M,0
    CALL D_WRITE_DIR
    CALL D_WRITE_FATS
    JMP M_REMOVED
M_DISK_NAME:
    XCHG
    LXI H,M_NAME
    CALL COPY_NAME
    CALL D_WRITE_DIR
M_RENAME_OK:
    LXI H,M_RENAMED
    JMP M_NAMED
M_CHECK_LINK:
    MOV E,L
    MOV L,A
    MOV A,M
    CPI 255
    JZ D_UNSAFE
    MOV L,E
    JMP M_LINK_NEXT

M_EDITING:
    LDA M_ACTION
    CPI 4
    RET
