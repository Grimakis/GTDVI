; DEC sessions use the same serial gate and CSI tokenizer as ANSI-BBS.
; MODE is the installed profile. LEGACY can change during a connection.
INIT_VT:
    XRA A
    LXI H,0
    SHLD GLYPH             ; GLYPH, COLOR
    SHLD LEGACY            ; LEGACY, APP_KEYS
    STA NEWLINE
    STA PENDING
    STA SHIFT
    SHLD G0                ; G0, G1
    MVI H,DVI_NORMAL
    SHLD ORIGIN            ; ORIGIN, VIDEO
    MVI A,1
    STA REGION_TOP
    STA WRAP
    CALL PAGE_ROWS
    STA BOTTOM
    LXI H,TABS
    MVI B,10
    MVI A,1
    CALL FILL_BYTES
    CALL SAVE_STATE
    LDA MODE
    CPI 3
    RNZ
    JMP INIT_52
; A local GRPH press changes the resident preference too. A host
; DECANM or ESC < still changes only the active parser (LEGACY).
DEC_TOGGLE:
    CALL CANCEL_SEQUENCE
    CALL CURRENT_MODE
    XRI 1
    STA MODE
    CPI 3
    JZ DEC_TO_52
    CALL TO_100
    JMP SESSION_KEY
DEC_TO_52:
    CALL TO_52
    JMP SESSION_KEY
TO_52:
    CALL INIT_52
    JMP REFRESH_MODE
INIT_52:
    MVI A,1
    STA LEGACY
    STA REGION_TOP
    MVI A,VT_ROWS
    STA BOTTOM
    XRA A
    STA ORIGIN
    STA WRAP
    STA NEWLINE
    STA PENDING
    STA SHIFT
    STA G0
    STA APP_KEYS
    RET
TO_100:
    MVI A,1
    STA WRAP
    XRA A
    STA LEGACY
    STA SHIFT
    STA G0
    STA G1
    JMP REFRESH_MODE

VT_INPUT:
    MOV A,C
    CPI 127
    RNC
    CPI 27
    JZ VT_ESC
    CPI 0x18
    JZ CANCEL_SEQUENCE
    CPI 0x1a
    JZ CANCEL_SEQUENCE
    LDA PARSER
    CPI 3
    JZ STRING_STATE
    CPI 4
    JZ STRING_STATE
    MOV A,C
    CPI 32
    JC VT_CONTROL
    LDA PARSER
    ORA A
    JZ VT_PRINT
    CPI 2
    JZ CSI
    CPI 5
    JZ VT_DESIGNATOR
    CPI 6
    JZ Y_ROW
    CPI 7
    JZ Y_COL
    CPI 8
    JZ CANCEL_SEQUENCE
    CALL CANCEL_SEQUENCE
    LDA LEGACY
    ORA A
    JNZ ESC_52
    MOV A,C
    ANI 0xfe
    CPI 0x28
    MOV A,C
    JZ VT_DESIGNATE
    CPI 0x23
    JZ EAT_NEXT
    CPI 0x63
    JZ RESET_DEC
    CPI 0x5a
    JZ IDENTIFY
    CPI 0x44
    JZ INDEX
    CPI 0x45
    JZ VT_NEXT
    ; ESC H, 7, 8 and M share ANSI handlers. PARSER is already clear.
    JMP ESC_FINAL
RESET_DEC:
    CALL RESET
    CALL TO_100
    JMP CURSOR_ON
VT_ESC:
    LDA PARSER
    CPI 3
    JZ STRING_ESCAPE
    JMP START_ESCAPE
EAT_NEXT:
    MVI A,8
    JMP STORE_PARSER
VT_DESIGNATE:
    ANI 1
    STA DESIGNATE
    JMP START_DESIGNATOR
VT_DESIGNATOR:
    CALL CANCEL_SEQUENCE
    LDA DESIGNATE
    ORA A
    LXI H,G0
    JZ VT_SET_FONT
    INX H
VT_SET_FONT:
    MVI M,0
    MOV A,C
    CPI 0x30
    RNZ
    INR M
    RET

VT_CONTROL:
    CPI 7
    JZ CHAR_OUT
    CPI 14
    JZ SHIFT_OUT
    CPI 15
    JZ SHIFT_IN
    CPI 8
    RC
    CPI 14
    RNC
    CALL UNWRAP
    LHLD 0xf639
    MVI B,1
    MOV A,C
    CPI 8
    JZ LEFT
    CPI 9
    JZ ANSI_HT
    CPI 13
    JZ CHAR_OUT
    LDA NEWLINE
    ORA A
    JZ INDEX
VT_NEXT:
    MVI A,13
    CALL CHAR_OUT
    JMP INDEX
SHIFT_OUT:
    MVI A,1
    STA SHIFT
    RET
SHIFT_IN:
    XRA A
    STA SHIFT
    RET

VT_PRINT:
    CALL VT_DELAY
    JMP MAP_CHAR
VT_DELAY:
    LDA PENDING
    ORA A
    RZ
    PUSH B
    CALL VT_NEXT
    POP B
    RET
MAP_CHAR:
    LDA SHIFT
    ORA A
    LDA G0
    JZ FONT_READY
    LDA G1
FONT_READY:
    ORA A
    JZ WRITE_VT
    MOV A,C
    SUI 0x5f
    JC WRITE_VT
    MOV E,A
    MVI D,0
    LDA LEGACY
    ORA A
    LXI H,DEC_FONT
    JZ FONT_INDEX
    LXI H,LEGACY_FONT
FONT_INDEX:
    DAD D
    MOV C,M
WRITE_VT:
    MOV A,C
    STA GLYPH
    LHLD 0xf639
    LDA 0xf63c
    CMP H
    MOV A,C
    JNZ DIRECT_CELL
VT_EDGE:
    ; The CRT has a spare row. Undo firmware advance until another
    ; printable byte arrives.
    LDA WRAP
    STA PENDING
    MOV A,L
    CPI VT_ROWS
    JNZ CRT_EDGE
    LDA 0xf63d
    ORA A
    JZ CRT_EDGE
    ; Borrow the label row for the firmware's automatic advance.
    ; Restore the cursor before re-protecting the unchanged labels.
    MVI A,0x55
    CALL DVI_ESCAPE
    CALL CRT_EDGE
    MVI A,0x54
    JMP DVI_ESCAPE
CRT_EDGE:
    PUSH H
    MOV A,C
    CALL CHAR_OUT
    POP H
    JMP SET_CURSOR
; ASCII approximations indexed by bytes 5F..7E.
DEC_FONT:
    .text " *#ffffo+nn+++++----_++++|<>p!=."
LEGACY_FONT:
    .text "_ #bcdeo+><^v-------_tuvwxyz{|}~"

ESC_52:
    CALL UNWRAP
    LHLD 0xf639
    MVI B,1
    MOV A,C
    CPI 0x41
    JZ VT_UP
    CPI 0x42
    JZ VT_DOWN
    CPI 0x43
    JZ RIGHT
    CPI 0x44
    JZ LEFT
    CPI 0x46
    JZ GRAPHICS_52
    CPI 0x47
    JZ ASCII_52
    CPI 0x48
    JZ VT_HOME
    CPI 0x49
    JZ VT_REVERSE
    CPI 0x4a
    JZ DVI_ESCAPE
    CPI 0x4b
    JZ DVI_ESCAPE
    CPI 0x59
    JZ START_Y
    CPI 0x5a
    JZ ID_52
    CPI 0x3c
    JZ TO_100
    RET
GRAPHICS_52:
    MVI A,1
    STA G0
    RET
ASCII_52:
    XRA A
    STA G0
    RET
ID_52:
    LXI H,REPLY_52
    JMP SEND_STRING
REPLY_52:
    .hex 1b 2f 5a 00
START_Y:
    MVI A,6
    JMP STORE_PARSER
Y_ROW:
    MOV A,C
    SUI 31
    CPI VT_LIMIT
    JC Y_STORE
    MVI A,VT_ROWS
Y_STORE:
    STA VT_Y
    MVI A,7
    JMP STORE_PARSER
Y_COL:
    CALL CANCEL_SEQUENCE
    LDA VT_Y
    MOV L,A
    MOV A,C
    SUI 31
    JMP SET_COLUMN

VT_COMMAND:
    MOV A,C
    CPI 0x6e
    JZ VT_STATUS
    CPI 0x63
    JZ VT_ID
    CPI 0x62
    JZ ANSI_COMMAND
    CPI 0x72
    JZ MARGINS
    CPI 0x67
    JZ CLEAR_TAB
    CPI 0x68
    JZ SET_LNM
    CPI 0x6c
    JZ SET_LNM
    CALL UNWRAP
    CALL COMMAND_ARGS
VT_MOVEMENT:
    MOV A,C
    CPI 0x41
    JZ VT_UP
    CPI 0x42
    JZ VT_DOWN
    CPI 0x48
    JZ VT_POSITION
    CPI 0x66
    JZ VT_POSITION
    CPI 0x64
    JZ VT_ROW
    CPI 0x45
    JZ VT_CNL
    CPI 0x46
    JZ VT_CPL
    CPI 0x43
    JZ RIGHT
    CPI 0x44
    JZ LEFT
    CPI 0x47
    JZ COLUMN
    JMP ANSI_COMMAND
VT_CNL:
    MVI H,1
    JMP VT_DOWN
VT_CPL:
    MVI H,1
    JMP VT_UP
VT_ID:
    LDA PARAMS
    ORA A
    RNZ
IDENTIFY:
    LXI H,REPLY_100
    JMP SEND_STRING
REPLY_100:
    .hex 1b 5b 3f 31 3b 30 63 00
VT_STATUS:
    LHLD 0xf639
    LDA ORIGIN
    ORA A
    JZ STATUS_ABS
    LDA REGION_TOP
    MOV B,A
    MOV A,L
    SUB B
    INR A
    MOV L,A
STATUS_ABS:
    LDA PARAMS
    JMP STATUS
SET_LNM:
    LDA PARAMS
    CPI 20
    RNZ
    MOV A,C
    CPI 0x68
    MVI A,0
    JNZ STORE_LNM
    INR A
STORE_LNM:
    STA NEWLINE
    RET

VT_PRIVATE:
    MOV A,C
    MVI B,1
    CPI 0x68
    JZ PRIVATE_LIST
    CPI 0x6c
    RNZ
    DCR B
PRIVATE_LIST:
    LXI H,PARAMS
PRIVATE_ITEM:
    PUSH H
    PUSH B
    LDA MODE
    ORA A
    MOV A,M
    CALL DEC_SWITCH
    POP B
    POP H
    XCHG
    LHLD PARAM_PTR
    MOV A,L
    CMP E
    JNZ MORE_MODES
    MOV A,H
    CMP D
    RZ
MORE_MODES:
    XCHG
    INX H
    JMP PRIVATE_ITEM
DEC_SWITCH:
    JZ DISPLAY_SWITCH        ; BBS accepts only wrap and visibility
    CPI 1
    JZ KEYS_MODE
    CPI 2
    JZ ANSI_MODE
    CPI 6
    JZ ORIGIN_MODE
DISPLAY_SWITCH:
    CPI 7
    JZ WRAP_MODE
    CPI 25
    RNZ
    MOV A,B
    ORA A
    JNZ CURSOR_ON
    MVI A,DVI_HIDE
    JMP DVI_ESCAPE
KEYS_MODE:
    MOV A,B
    STA APP_KEYS
    RET
ANSI_MODE:
    MOV A,B
    ORA A
    JZ TO_52
    RET
ORIGIN_MODE:
    MOV A,B
    STA ORIGIN
    JMP VT_HOME
WRAP_MODE:
    MOV A,B
    STA WRAP
    JMP UNWRAP

; ANSI uses all 25 rows unless LABEL reserves the last one. Keep
; the requested margin so hiding LABEL can restore row 25.
PAGE_ROWS:
    LDA MODE
    ORA A
    MVI A,ROWS
    RZ
    MVI A,VT_ROWS
    RET
; Return effective bottom in A, Z if it reaches the last usable DVI row.
REGION_END:
    LDA BOTTOM
    MOV E,A
    RST LAST_ROW
    CMP E
    JC END_CLIPPED
    MOV A,E
    RET

MARGINS:
    ; Accept at most two parameters, including omitted defaults.
    LHLD PARAM_PTR
    LXI D,SECOND_PARAM
    XCHG
    RST X_LESS
    RC
    LDA PARAMS
    ORA A
    JNZ TOP_READY
    INR A
TOP_READY:
    MOV B,A
    LDA SECOND_PARAM
    ORA A
    JNZ CHECK_BOTTOM
    CALL PAGE_ROWS
    MOV C,A
    JMP VALID_BOTTOM
CHECK_BOTTOM:
    MOV C,A
    CALL PAGE_ROWS
    CMP C
    RC
    RST LAST_ROW
    CMP C
    RC
VALID_BOTTOM:
    RST LAST_ROW
    CMP B
    RC
    RZ
    MOV A,C
    CMP B
    RC
    RZ
    STA BOTTOM
    MOV A,B
    STA REGION_TOP
VT_HOME:
    CALL UNWRAP
    MVI H,1
    MVI B,1
    JMP VT_ROW
VT_POSITION:
    LDA SECOND_PARAM
    ORA A
    JNZ VT_COL
    INR A
VT_COL:
    CALL CLAMP_COL
VT_COL_OK:
    MOV H,A
VT_ROW:
    LDA ORIGIN
    ORA A
    JZ ABS_ROW
    LDA REGION_TOP
    DCR A
    ADD B
    MOV B,A
    LDA BOTTOM
    JC SET_ROW
    JMP LIMIT_ROW
ABS_ROW:
    MVI A,VT_ROWS
LIMIT_ROW:
    CMP B
    JC SET_ROW
    MOV A,B
    JMP SET_ROW
VT_UP:
    LDA REGION_TOP
    CMP L
    JC UP_BOUND
    RZ
    MVI A,1
UP_BOUND:
    MOV C,A
    MOV A,L
    SUB B
    JC UP_CLIP
    CMP C
    JNC SET_ROW
UP_CLIP:
    MOV A,C
    JMP SET_ROW
VT_DOWN:
    LDA BOTTOM
    CMP L
    RZ
    JNC DOWN_BOUND
    MVI A,VT_ROWS
DOWN_BOUND:
    MOV C,A
    MOV A,L
    ADD B
    JC DOWN_CLIP
    CMP C
    JC SET_ROW
DOWN_CLIP:
    MOV A,C
    JMP SET_ROW

; Paired delete/insert protects lines below a partial scroll region.
INDEX:
    MVI A,10
    CALL PR_TAP
    CALL UNWRAP
    LHLD 0xf639
    CALL REGION_END
    CMP L
    JZ SCROLL_UP
    CALL PAGE_ROWS
    CMP L
    RZ
    RST LAST_ROW
    CMP L
    RZ
    INR L
    JMP SET_CURSOR
SCROLL_UP:
    PUSH H
    CALL H_CAPTURE
    LDA REGION_TOP
    CALL DELETE_AT
    CALL REGION_END
    JZ END_SCROLL
    CALL INSERT_AT
    JMP END_SCROLL
VT_REVERSE:
    CALL UNWRAP
    LHLD 0xf639
    LDA REGION_TOP
    CMP L
    JZ SCROLL_DOWN
    DCR L
    RZ
    JMP SET_CURSOR
SCROLL_DOWN:
    PUSH H
    CALL REGION_END
    JZ INSERT_TOP
    CALL DELETE_AT
INSERT_TOP:
    LDA REGION_TOP
    CALL INSERT_AT
END_SCROLL:
    POP H
    JMP SET_CURSOR
DELETE_AT:
    MOV L,A
    MVI H,1
    CALL SET_CURSOR
    MVI A,0x4d
    JMP DVI_ESCAPE
INSERT_AT:
    MOV L,A
    MVI H,1
    CALL SET_CURSOR
    MVI A,0x4c
    JMP DVI_ESCAPE

VT_SAVE:
    ; CSI s/u are at the end of COMMANDS. Let the UART interrupt
    ; after dispatch, before copying the terminal state at 9600.
    RST RX_PENDING
    CALL SAVE_CURSOR
SAVE_STATE:
    LDA COLOR
    STA SAVED_COLOR
    LDA WRAP
    STA SAVED_WRAP
    LXI H,ORIGIN
    LXI D,SAVED_STATE
    MVI B,5
    JMP COPY_BRIDGE
VT_RESTORE:
    RST RX_PENDING
    LDA SAVED_COLOR
    STA COLOR
    CALL UNWRAP
    LXI H,SAVED_STATE
    LXI D,ORIGIN
    MVI B,5
    CALL COPY_BRIDGE
    LDA SAVED_WRAP
    STA WRAP
    LDA VIDEO
    CALL SET_INK
    ; Both SET_INK and SET_CURSOR can write directly to the DVI.
    ; Reopen interrupts between the two escape sequences at 9600.
    CALL H_SERVICE
    LHLD SAVED_CURSOR
    LDA MODE
    ORA A
    JZ LOAD_CURSOR
    LDA ORIGIN
    ORA A
    JZ SET_CURSOR
    LDA REGION_TOP
    CMP L
    JNC SET_ROW
    LDA BOTTOM
    CMP L
    JC SET_ROW
    JMP SET_CURSOR

; One bit per column, least significant bit first.
TAB_BIT:
    DCR A
    MOV B,A
    RRC
    RRC
    RRC
    ANI 31
    MOV E,A
    MVI D,0
    LXI H,TABS
    DAD D
    MOV A,B
    ANI 7
    MOV B,A
    MVI A,1
    RZ
TAB_SHIFT:
    RLC
    DCR B
    JNZ TAB_SHIFT
    RET
SET_TAB:
    LDA 0xf63a
    CALL TAB_BIT
    ORA M
    MOV M,A
    RET
CLEAR_TAB:
    LDA PARAMS
    ORA A
    JZ CLEAR_ONE
    CPI 3
    RNZ
    LXI H,TABS
    MVI B,10
    JMP CLEAR_KEYS
CLEAR_ONE:
    LDA 0xf63a
    CALL TAB_BIT
    CMA
    ANA M
    MOV M,A
    RET
