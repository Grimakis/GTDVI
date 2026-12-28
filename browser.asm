; Files and Book share F6E0..F77F (20 slots of 8 bytes). BASIC's
; direct command has been abandoned and startup has consumed CFG_MODE
; and CFG_STAT. Disk BASIC still owns the reset vector at E6E8.
; Native TEXT uses this same RAM. B_SELECTED copies the name out
; before editing and the return path scans the directory again.
B_START:
    MVI A,1
B_DEVICE:
    STA B_SOURCE
    XRA A
    STA B_AUTO
B_REFRESH:
    XRA A
    STA B_TOP
    STA B_POS
B_SCAN:
    LHLD XSP
    SPHL
    LHLD 0xfbb6
    LXI D,B_CALL_SPACE     ; XSP is already below the saved frame
    DAD D
    JC B_LOW
    XCHG
    LHLD XSP
    RST X_LESS
    JC B_LOW
    MVI A,254
    STA W_PROTO
    XRA A
    STA B_COUNT
    STA B_MORE
    LDA B_TOP
    STA B_SKIP
    CALL B_SET_DEVICE
    CPI 1
    JNZ B_DISK
    LXI H,0xf9ba
    MVI C,19
B_RAM_LOOP:
    RST RX_PENDING
    MOV A,M
    CPI 255
    JZ B_FINISH
    CPI 128
    JZ B_RAM_NAME
    CPI 160
    JZ B_RAM_NAME
    CPI 192
    JNZ B_RAM_NEXT
B_RAM_NAME:
    PUSH H
    INX H
    INX H
    INX H
    CALL B_ADD
    POP H
B_RAM_NEXT:
    LDHI 11
    XCHG
    DCR C
    JNZ B_RAM_LOOP
    JMP B_FINISH

; Read directory sectors only, into one aligned page above BASIC files.
; Leave another page for calls. D_OPEN rechecks the FAT and name on send.
B_DISK:
    RST DVI_PRESENT
    JNZ B_IO
    CALL D_CACHE
    INX H
    MOV A,M
    ORA A
    JNZ B_IO
    LHLD 0xfbb6
    INR H
    JZ B_LOW
    MVI L,0
    MOV A,H
    STA D_PAGE
    LXI D,512              ; one sector plus a full page for disk calls
    DAD D
    JC B_LOW
    XCHG
    LHLD XSP
    RST X_LESS
    JC B_LOW
    MVI C,1
B_SECTOR:
    RST RX_PENDING
    CALL D_BUFFER
    CALL D_META_READ
    CALL B_DRAIN
    CALL D_BUFFER
B_ENTRY:
    RST RX_PENDING
    MOV A,M
    CPI 255
    JZ B_FINISH
    ORA A
    JZ B_ADVANCE
    LDHI 8
    LDAX D
    CPI 32
    JNZ B_ADVANCE
    PUSH H
    CALL B_ADD
    POP H
B_ADVANCE:
    MOV A,L
    ADI 16
    MOV L,A
    JNC B_ENTRY
    INR C
    MOV A,C
    CPI 15
    JC B_SECTOR
    JMP B_FINISH

; Match supported native extensions. Do not echo control bytes from disk.
B_ADD:
    PUSH B
    PUSH H
    MVI B,6
B_CHECK:
    MOV A,M
    CPI 32
    JC B_SKIP_NAME
    CPI 127
    JNC B_SKIP_NAME
    INX H
    DCR B
    JNZ B_CHECK
    MOV E,M
    INX H
    MOV D,M
    LXI H,0x4f44
    RST X_EQUAL
    JZ B_VALID
    LXI H,0x4142
    RST X_EQUAL
    JZ B_VALID
    LXI H,0x4f43
    RST X_EQUAL
    JNZ B_SKIP_NAME
B_VALID:
    LDA B_SKIP
    ORA A
    JZ B_TAKE
    DCR A
    STA B_SKIP
B_SKIP_NAME:
    POP H
    POP B
    RET
B_TAKE:
    LDA B_COUNT
    CPI 20
    JZ B_ANOTHER
    CALL B_ADDRESS
    XCHG
    POP H
    CALL COPY_NAME
    LXI H,B_COUNT
    INR M
    POP B
    RET
B_ADDRESS:
    LXI H,B_CACHE
    ADD A
    ADD A
    ADD A
    MOV E,A
    MVI D,0
    DAD D
    RET
B_ANOTHER:
    MVI A,1
    STA B_MORE
B_FINISH:
    ; B_ANOTHER may jump here with scan frames still on the stack.
    LHLD XSP
    SPHL
    CALL B_HAS_FILES
    JNZ B_PAINT
    LDA B_TOP
    ORA A
    JNZ B_REFRESH
    LXI H,B_EMPTY
    JMP B_NOTICE
B_LOW:
    LXI H,B_MEMORY
    JMP B_NOTICE
B_IO:
    LXI H,B_ERROR
B_NOTICE:
    XRA A
    STA B_AUTO
    XCHG
    LHLD XSP
    SPHL
    XRA A
    STA B_COUNT
    STA B_MORE
    PUSH D
    CALL B_TITLE_ONLY
    POP H
    RST X_PRINT
    JMP B_FOOT
B_PAINT:
    LDA B_POS
    MOV C,A
    LDA B_COUNT
    CMP C
    JZ B_CLAMP
    JNC B_PAINT_OK
B_CLAMP:
    DCR A
    STA B_POS
B_PAINT_OK:
    CALL BOOK_ACTIVE
    JZ BOOK_DRAW
    CALL B_TITLE_ONLY
    MVI C,0
B_DRAW:
    PUSH B
    MOV A,C
    CALL B_CELL
    MOV A,C
    CALL B_ADDRESS
    CALL B_NAME
    CALL B_DRAIN
    POP B
    INR C
    LDA B_COUNT
    CMP C
    JNZ B_DRAW
B_FOOT:
    LDA B_AUTO
    CPI 2
    JZ B_MARK_MORE
    CALL B_DRAIN
    CALL P_ROW8
    CALL B_HAS_FILES
    LXI H,B_EMPTY_ACTIONS
    JZ B_FOOT_PRINT
    LXI H,B_ACTIONS
B_FOOT_PRINT:
    RST X_PRINT
    CALL B_HAS_FILES
    JZ B_KEYS
    MVI A,2
    STA B_AUTO
B_MARK_MORE:
    LXI H,0x2808
    SHLD P_POS
    LDA B_MORE
    ORA A
    MVI A,32
    JZ B_MORE_OUT
    MVI A,62
B_MORE_OUT:
    CALL X_OUT
    JMP B_KEYS
B_TITLE_ONLY:
    LDA B_AUTO
    CPI 2
    JNZ B_FULL
    LXI H,0x0702
    SHLD P_POS
    CALL B_PREFIX
    LDA B_SOURCE
    CPI 1
    JZ B_ROWS
    MVI A,32
    CALL X_OUT
    MVI A,32
    CALL X_OUT
B_ROWS:
    LXI H,0x0103
    LXI D,0xfe50
B_ROWS_ERASE:
    RST RX_PENDING
    CALL P_ERASE_ROW
    CPI 8
    JC B_ROWS_ERASE
    JMP B_DRAIN
B_FULL:
    ; Drain between groups of rows so leaving the protocol screen at
    ; 2400 baud does not fill the receive queue during the LCD clear.
    CALL B_DRAIN
    CALL B_PREP
    MVI B,5
    CALL P_RANGE
    CALL B_DRAIN
    CALL B_ERASE
    CALL B_DRAIN
    LXI H,0x0102
    SHLD P_POS
    LXI H,X_MENU
    RST X_PRINT
    CALL B_PREFIX
    LDA B_SOURCE
    CPI 2
    JC B_RAM_HEADER
    LXI H,B_NEW_DEVICES
    RST X_PRINT
    CALL B_HAS_FILES
    LXI H,B_DISK_MENU
    JNZ X_PRINT
    LXI H,B_DISK_EMPTY
    JMP X_PRINT
B_RAM_HEADER:
    LXI H,0x0b02
    SHLD P_POS
    LXI H,B_DEVICES
    RST X_PRINT
    CALL B_HAS_FILES
    LXI H,B_RESCAN
    JZ X_PRINT
    LXI H,B_MANAGE
    JMP X_PRINT

; A is row-major slot 0..19. Return HL = column,row and DE = LCD mirror.
B_CELL:
    MOV B,A
    ANI 3
    CALL B_TEN
    INR A
    MOV H,A
    MOV A,B
    RRC
    RRC
    ANI 7
    ADI 3
    MOV L,A
    SHLD P_POS
    MOV A,B
    CALL B_TEN
    ADI 80
    MOV E,A
    MVI A,254
    JNC B_SLOT
    INR A
B_SLOT:
    MOV D,A
    RET
B_TEN:
    ADD A
    MOV D,A
    ADD A
    ADD A
    ADD D
    RET

; Redraw only the selected nine LCD cells. Clear their inverse bits
; (including trailing blanks) before any page change or exit.
B_HIGHLIGHT:
    MOV C,A
    CALL B_HAS_FILES
    RZ
    CALL BOOK_ACTIVE
    JZ BOOK_HIGHLIGHT
    LDA B_POS
    CALL B_CELL
    MVI B,9
B_INVERT:
    PUSH B
    MOV A,C
    MOV B,A
    LDAX D
    MOV C,A
    MOV A,B
    CALL P_STYLED
    POP B
    INX D
    INR H
    DCR B
    JNZ B_INVERT
    RET
B_PREFIX:
    LDA B_SOURCE
M_PREFIX:
    CPI 1
    LXI H,B_RAM
    JZ X_PRINT
    ADI 46
    CALL X_OUT
    MVI A,58
    JMP X_OUT
B_NAME:
    MVI B,6
B_BASE:
    MOV A,M
    CPI 32
    CNZ X_OUT
    INX H
    DCR B
    JNZ B_BASE
    MVI A,46
    CALL X_OUT
    MOV A,M
    CALL X_OUT
    INX H
    MOV A,M
    JMP X_OUT
B_EOL:
    MVI A,13
    CALL X_OUT
    MVI A,10
    JMP X_OUT

B_KEYS:
    CALL BOOK_ACTIVE
    JZ BOOK_PREVIEW
B_READ_KEY:
    MVI A,1
    CALL B_HIGHLIGHT
    CALL B_WAIT
    PUSH PSW
    XRA A
    CALL B_HIGHLIGHT
    CALL B_DRAIN
    CALL BOOK_ACTIVE
    JZ BOOK_KEY
    POP PSW
    JC B_FUNCTION
    CPI 27
    JZ B_EXIT
    CPI 13
    JZ B_SEND
    MVI B,4                ; Files has four columns. Book enters with B=1.
B_ARROWS:
    LHLD B_POS             ; L = selection, H = adjacent B_COUNT
    CPI 30
    JZ B_UP
    CPI 31
    JZ B_DOWN
    CPI 29
    JZ B_LEFT
    CPI 28
    JZ B_RIGHT
    DCR B
    JZ B_KEYS              ; Book ignores other characters
    ANI 0xdf
    CPI 78
    JZ E_NEW
    CPI 77
    JZ M_MENU
    CPI 83
    JZ B_TYPE
    CPI 82
    JZ B_LEGACY_RX
    JMP B_KEYS
B_FUNCTION:
    CPI 248
    JC B_KEYS
    SUI 247
    CPI 4
    JC B_DEVICE
    JZ B_TYPE
    CPI 5
    JZ B_SEND
    CPI 6
    JZ B_RX
    CPI 7
    JZ B_REFRESH
    LDA UI_PARENT
    STA B_RETURN
B_EXIT:
    CALL B_BEGIN
    LDA B_DEFAULT
    CPI M_LOCAL
    JNZ X_LOCAL
    LXI H,M_CLOSED
    JMP X_DONE
; Move within the cached grid. One unsigned check rejects both
; underflow at the top and empty cells in a partially filled row.
; In the two-column Book, stop at the seam between entries 4 and 5.
B_UP:
    MOV A,L
    CPI 5
    JNZ B_SUB
    DCR B
    JZ B_KEYS
    INR B
B_SUB:
    SUB B
    JMP B_CHOOSE
B_DOWN:
    MOV A,L
    CPI 4
    JNZ B_GRID_ADD
    DCR B
    JZ B_KEYS
    INR B
B_GRID_ADD:
    ADD B
B_CHOOSE:
    CMP H
    JNC B_KEYS
    STA B_POS
    JMP B_KEYS
B_LEFT:
    DCR B                  ; Column mask = 3 for Files.
    JZ BOOK_LEFT
    MOV A,L
    ANA B
    JZ B_PREVIOUS_PAGE
    MOV A,L
    DCR A
    JMP B_CHOOSE
B_PREVIOUS_PAGE:
    LDA B_TOP
    ORA A
    JZ B_KEYS
    SUI 20
    JMP B_TURN
B_RIGHT:
    DCR B
    JZ BOOK_RIGHT
    MOV A,L
    ANA B
    CMP B
    JZ B_NEXT_PAGE
    MOV A,L
    INR A
    JMP B_CHOOSE
B_NEXT_PAGE:
    LDA B_MORE
    ORA A
    JZ B_KEYS
    LDA B_TOP
    ADI 20
B_TURN:
    STA B_TOP
    ; Cross to the opposite column on the same row. B_PAINT already
    ; clamps to the last file if the next page is too short.
    MOV A,L
    XRI 3
    STA B_POS
    JMP B_SCAN
B_KEY:
    CALL B_WAIT
    RC
    CPI 27
    JZ X_LOCAL
    ORA A
    RET

; F4 and the legacy S shortcut keep the typed path / batch entry.
B_TYPE:
    XRA A
    STA B_AUTO
    JMP B_TX
B_SEND:
    CALL B_HAS_FILES
    JZ B_KEYS
    CALL B_SELECTED
    MVI A,1
    STA B_AUTO
B_TX:
    MVI A,83
    STA XDIR
    XRA A
    STA B_DEFAULT
    JMP B_PROTOCOL
B_RX:
    LDA B_SOURCE
    JMP B_RECEIVE
B_LEGACY_RX:
    XRA A
B_RECEIVE:
    STA B_DEFAULT
    XRA A
    STA B_AUTO
    MVI A,82
    STA XDIR
B_PROTOCOL:
    LHLD XSP
    SPHL
    CALL B_CLEAN
    CALL B_DRAIN
    CALL B_REDRAW
    CALL B_EOL
    CALL W_RECEIVING
    LXI H,B_RECEIVE_MSG
    JZ B_TITLE
    LXI H,B_SEND_MSG
B_TITLE:
    RST X_PRINT
    CALL B_AUTOMATIC
    JZ B_OPTIONS
    CALL B_FULL_NAME
B_OPTIONS:
    LXI H,X_PROTOCOL
    RST X_PRINT
B_PICK:
    CALL B_WAIT
    JC B_PICK_F
    CPI 27
    JZ B_EXIT
    JMP B_LETTER
B_PICK_F:
    CPI 255
    JZ B_SCAN
    SUI 248
    CPI 6
    JNC B_PICK
    MOV E,A
    MVI D,0
    LXI H,B_PROTOCOL_KEYS
    DAD D
    MOV A,M
B_LETTER:
    CPI 49
    JZ B_ACCEPT
    ANI 0xdf
    LXI H,B_PROTOCOL_KEYS
    MVI B,6
B_TEST:
    CMP M
    JZ B_ACCEPT
    INX H
    DCR B
    JNZ B_TEST
    JMP B_PICK
B_BITS:
    LDA 0xf65c
    CPI 0x38
    RZ
    LXI H,X_BITS
    JMP X_DONE
B_ACCEPT:
    PUSH PSW
    CALL B_BITS
    CALL B_BEGIN
    ; For a selected file this key starts the transfer. Leave any
    ; handshake already arriving during the redraw in the ROM queue.
    CALL B_AUTOMATIC
    JNZ B_READY
    CALL B_DRAIN
    CALL M_FOOT
B_READY:
    CALL P_ROW5
    CALL B_AUTOMATIC
    JZ B_TYPED_TITLE
    LXI H,B_SEND_MSG
    RST X_PRINT
    CALL B_FULL_NAME
    LDA X_EXT
    CALL W_EXTENSION
    JMP B_MANUAL
B_TYPED_TITLE:
    LDA B_DEFAULT
    ORA A
    JZ B_MANUAL
    LXI H,B_RECEIVING
    RST X_PRINT
    CALL B_PREFIX
B_MANUAL:
    POP PSW
    CPI 65
    JZ A_SELECT
    CPI 88
    JZ X_SELECTED
    JMP W_SELECT

; Clear borrowed label bytes before allocating protocol storage.
B_CLEAN:
    LXI H,W_BASE
    MVI B,30
    CALL CLEAR_KEYS
    STA XTYPE
    STA XDEVICE
    STA XSEEN
    STA XCAN
    STA XREJECT
    LHLD XSP
    SHLD W_LIMIT
    RET

B_PROTOCOL_KEYS:
    .text "AX1YZK"
B_NEW_DEVICES:
    .msg " F1 RAM F2 0 F3 1 "
    .hex 00
B_DEVICES:
    .msg " F1 RAM F2 0: F3 1:"
    .hex 00
B_DISK_MENU:
    .msg "M Manage N New"
    .hex 0d 0a 00
B_DISK_EMPTY:
    .msg "N New"
    .hex 0d 0a 00
B_MANAGE:
    .msg "  M Manage"
    .hex 0d 0a 00
B_RESCAN:
    .msg " F7 Refresh"
    .hex 0d 0a 00
B_EMPTY_ACTIONS:
    .lcd "F4 Type           "
    .hex 01
    .WORD B_COMMON
B_ACTIONS:
    .lcd "F4 Type  F5 Send  "
B_COMMON:
    .msg "F6 Receive  F8 Back  "
    .hex 00
B_RAM:
    .msg "RAM:"
    .hex 00
B_EMPTY:
    .msg "No .DO, .BA or .CO files"
    .hex 00
B_ERROR:
    .msg "Drive unavailable or directory busy"
    .hex 00
B_MEMORY:
    .msg "Not enough RAM to read directory"
    .hex 00
B_SEND_MSG:
    .msg "Send "
    .hex 00
B_RECEIVING:
    .msg "Default destination "
    .hex 00
B_RECEIVE_MSG:
    .msg "Receive"
    .hex 00

; Snapshot current flow state only when the final choice is made.
B_COMMIT:
    LHLD 0xff40
    SHLD X_FLOW
    LDA 0xff42
    STA X_ENABLE
    MVI A,1
    STA X_COMMITTED
    XRA A
    STA 0xff42
; Prompts reserve row eight. Leave row seven for protocol counters.
B_CLEAR_FOOT:
    LXI H,0x0108
    LXI D,0xff18
    JMP P_ERASE

; B_WAIT holds the live state until a key arrives. B_DRAIN services a
; bounded burst between directory sectors, outside the PPI transaction.
B_WAIT:
    PUSH B
    MVI B,0
    CALL B_LIVE
    POP B
    JMP READ_KEY
B_DRAIN:
    RST RX_PENDING
    RZ
    PUSH B
    MVI B,255
    CALL B_LIVE
    POP B
    RET
B_LIVE:
    PUSH D
    PUSH H
    RST RX_PENDING
    MVI A,1
    STA B_ACTIVE
    MOV A,B
    ORA A
    JNZ B_BURST             ; bounded catch-up during directory work
B_LOOP:
    CALL KEY_PENDING
    JNZ B_KEY_READY
    CALL TX_POLL             ; service replies even when the UART is idle
    ; Let the F7 wait loop drain up to 16 received bytes between key
    ; checks. The main terminal keeps its eight-byte budget.
    MVI A,16
    CALL RX_BURST
    JMP B_LOOP
B_KEY_READY:
    ; Catch up before a repaint, but do not starve a pending key.
    LDA 0xff86
    CPI 5
    JC B_RESTORE
    MVI A,128
B_BURST:
    CALL RX_BURST
B_RESTORE:
    ; Finish output before a key or disk operation.
    CALL TX_DRAIN
    XRA A
    STA B_ACTIVE
    RST RX_PENDING
    POP H
    POP D
    RET

; Unlike ordinary P_ERASE, even an entirely blank browser page needs
; interrupt windows. Five rows of skipped cells can exceed one byte
; time at 2400 baud. P_RANGE returns HL/DE at the next row.
B_PREP:
    CALL UI_HIDE
    XRA A
    STA P_ACTIVE
    LXI H,0x0103
    LXI D,0xfe50
    RET
B_BEGIN:
    CALL B_PREP
B_ERASE:
    RST RX_PENDING
    CALL P_ERASE_ROW
    CPI 9
    JC B_ERASE
    JMP P_ROW3

B_FULL_NAME:
    CALL B_PREFIX
    LXI H,XNAME
    JMP B_NAME
B_REDRAW:
    CALL B_BEGIN
    JMP B_DRAIN

B_SET_DEVICE:
    LDA B_SOURCE
    STA XDEVICE
    RET

B_COPY_OUT:
    LXI H,XNAME
    JMP COPY_NAME
B_COPY_IN:
    LXI D,XNAME
    JMP COPY_NAME

B_HAS_FILES:
    LDA B_COUNT
    ORA A
    RET

B_AUTOMATIC:
    LDA B_AUTO
    ORA A
    RET
