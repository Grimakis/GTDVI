; ANSI-BBS parser and display operations.
ANSI_INPUT:
    ; C holds the byte. Dispatch ordinary printable input before
    ; testing for control-string cancellation and embedded controls.
    CPI 32
    JC ANSI_C0
    LDA PARSER
    ORA A
    JZ GROUND
    CPI 5
    JZ CANCEL_SEQUENCE
    CPI 3
    JNC STRING_STATE
    MOV B,A
    MOV A,C
    CPI 127
    RZ
    DCR B
    JZ ESCAPE
    JMP CSI
ANSI_C0:
    ANI 0xfd               ; CAN (18h) and SUB (1Ah) both cancel
    CPI 0x18
    JZ CANCEL_SEQUENCE
    LDA PARSER
    SUI 3
    CPI 2
    JC STRING_STATE
    MOV A,C
    CPI 27
    JNZ ANSI_CONTROL
START_ESCAPE:
    MVI A,1
    STA PARSER
    RET

CANCEL_SEQUENCE:
    XRA A
STORE_PARSER:
    STA PARSER
    RET

ANSI_CONTROL:
    CPI 7
    JZ CHAR_OUT
    CPI 8
    RC
    CPI 14
    RNC
    CALL UNWRAP
    MOV A,C
    CPI 9
    JZ ANSI_HT
    CPI 8
    JZ CHAR_OUT
    CPI 13
    JZ CHAR_OUT
    JMP LINE_FEED
ANSI_HT:
    MVI A,9
    CALL PR_TAP
    MVI B,1
    LHLD 0xf639
    JMP TAB_FORWARD
; Shared with the CP437 input path.
GROUND:
    MOV A,C
    CPI 0x7F
    JNZ PRINT_GLYPH
DISPLAY_DEL:
    MVI A,0x2A               ; CP437 house approximation
PRINT_GLYPH:
    ; Save the source byte so REP can reapply the cell modifier to new SGR.
    STA GLYPH
    LDA PENDING
    ORA A
    JZ ANSI_WRITE
    LDA MODE
    ORA A
    JZ ANSI_NEXT_LINE
    CALL VT_NEXT
    JMP ANSI_WRITE
ANSI_NEXT_LINE:
    CALL NEXT_LINE
ANSI_WRITE:
    LDA GLYPH
    MOV C,A
    CPI 128
    JC DRAW_CELL
    CALL H_SERVICE          ; allow serial interrupts before CP437 lookup and inversion
    LDA ENC
    CPI 2
    JZ DRAW_CELL
    MOV A,C
    JMP MAP_CELL

ESCAPE:
    CALL CANCEL_SEQUENCE
    MOV A,C
ESC_FINAL:
    CPI 0x5B                 ; [
    JZ START_CSI
    CPI 0x5D                 ; ] OSC and other control strings
    JZ START_STRING
    CPI 0x50                 ; P
    JZ START_STRING
    CPI 0x58                 ; SOS
    JZ START_STRING
    CPI 0x5e                 ; PM
    JZ START_STRING
    CPI 0x5F                 ; _
    JZ START_STRING
    CPI 0x48
    JZ SET_TAB
    CPI 0x37
    JZ VT_SAVE
    CPI 0x38
    JZ VT_RESTORE
    CPI 0x44
    JZ LINE_FEED
    CPI 0x45
    JZ NEXT_LINE
    CPI 0x4D
    JZ VT_REVERSE
    CPI 0x63
    JZ ANSI_RESET
    ANI 0xfe
    CPI 0x28
    RNZ
START_DESIGNATOR:
    MVI A,5
    JMP STORE_PARSER

ANSI_RESET:
    CALL RESET
    JMP CURSOR_ON

START_STRING:
    MVI A,3
    JMP STORE_PARSER

STRING_STATE:
    MOV A,C
    CPI 7
    JZ CANCEL_SEQUENCE
    CPI 27
    JZ STRING_ESCAPE
    LDA PARSER
    CPI 4
    RNZ
    MOV A,C
    CPI 0x5C
    JZ CANCEL_SEQUENCE       ; ST = ESC backslash
    ; A new escape supersedes an unterminated control string.
    CALL START_ESCAPE
    MOV A,C
    JMP DECODE
STRING_ESCAPE:
    MVI A,4
    JMP STORE_PARSER

START_CSI:
    LXI H,PARAMS
    SHLD PARAM_PTR
    MVI B,8
    XRA A
    STA UNSUPPORTED_CSI
    STA PRIVATE_CSI
    STA CSI_EXTRA
    STA SGR_GROUP
    LDA COLOR
    STA SGR_PENDING
    XRA A
CLEAR_PARAMS:
    MOV M,A
    INX H
    DCR B
    JNZ CLEAR_PARAMS
    MVI A,2
    STA PARSER
    RET

CSI:
    MOV A,C
    CPI 0x40
    JNC CSI_FINAL
    CPI 32
    RC
    CPI 0x3B
    JZ NEXT_PARAMETER
    CPI 0x3a
    JZ SGR_COLON
    CPI 0x3F
    JZ MARK_PRIVATE
    SUI 0x30
    CPI 10
    JNC MARK_UNSUPPORTED
    MOV E,A
    LHLD PARAM_PTR
    MOV A,M
    CPI 25                   ; saturate at 255 for large size probes
    JC PARAM_DIGIT
    JNZ PARAM_SATURATE
    MOV A,E
    CPI 6
    JNC PARAM_SATURATE
    MOV A,M
PARAM_DIGIT:
    ADD A
    MOV D,A
    ADD A
    ADD A
    ADD D
    ADD E
    MOV M,A
    RET

NEXT_PARAMETER:
    CALL H_SERVICE
    CALL SGR_ACCUMULATE
    LHLD PARAM_PTR
    LXI D,END_PARAMS
    MOV A,L
    CMP E
    JNZ ADVANCE_PARAMETER
    MOV A,H
    CMP D
    JNZ ADVANCE_PARAMETER
    ; Longer lists are safe only for streaming SGR. Reuse slot eight.
    MVI A,1
    STA CSI_EXTRA
    MVI M,0
    RET
ADVANCE_PARAMETER:
    INX H
    SHLD PARAM_PTR
    RET

MARK_PRIVATE:
    MVI A,1
    STA PRIVATE_CSI
    RET

MARK_UNSUPPORTED:
    MVI A,1
    STA UNSUPPORTED_CSI
    RET

CSI_FINAL:
    CALL H_SERVICE          ; reopen interrupts before dispatch in the option bank
    CALL CANCEL_SEQUENCE
    LDA UNSUPPORTED_CSI
    ORA A
    RNZ
    LDA PRIVATE_CSI
    ORA A
    JNZ PRIVATE_COMMAND
    MOV A,C
    CPI 0x6d
    JZ ATTRIBUTES
    LDA CSI_EXTRA
    ORA A
    RNZ
    LDA MODE
    CPI 2
    JNC VT_COMMAND
    MOV A,C
    CPI 0x6e                ; DSR and REP must see the pending wrap
    JZ ANSI_STATUS
    CPI 0x62
    JZ ANSI_COMMAND
    CPI 0x73
    JZ ANSI_COMMAND
    CALL UNWRAP
ANSI_COMMAND:
    LXI H,COMMANDS
FIND_COMMAND:
    MOV A,M
    ORA A
    RZ
    INX H
    CMP C
    JZ DISPATCH
    INX H
    INX H
    JMP FIND_COMMAND
DISPATCH:
    XCHG
    LHLX
    PUSH H
COMMAND_ARGS:
    LDA PARAMS
    ORA A
    MOV B,A
    JNZ COMMAND_READY
    INR B                  ; default movement or position
COMMAND_READY:
    LHLD 0xf639
    RET

PRIVATE_COMMAND:
    LDA CSI_EXTRA
    ORA A
    RNZ
    JMP VT_PRIVATE

; Keep CUP, EL and ED first. Scroll and cursor commands need to reach
; SET_CURSOR's UART service within a frame. Tabs yield in TAB_AGAIN.
; DSR bypasses the command scan and captures the absolute cursor.
COMMANDS:
    .BYTE 0x48
    .WORD POSITION
    .BYTE 0x4B
    .WORD ERASE_LINE
    .BYTE 0x4A
    .WORD ERASE_SCREEN
    .BYTE 0x72
    .WORD MARGINS
    .BYTE 0x40
    .WORD EDIT_CELLS
    .BYTE 0x50
    .WORD EDIT_CELLS
    .BYTE 0x58
    .WORD EDIT_CELLS
    .BYTE 0x53
    .WORD PAN_UP
    .BYTE 0x54
    .WORD PAN_DOWN
    .BYTE 0x64
    .WORD ROW
    .BYTE 0x47
    .WORD COLUMN
    .BYTE 0x66
    .WORD POSITION
    .BYTE 0x62
    .WORD REPEAT_GLYPH
    .BYTE 0x41
    .WORD UP
    .BYTE 0x42
    .WORD DOWN
    .BYTE 0x43
    .WORD RIGHT
    .BYTE 0x44
    .WORD LEFT
    .BYTE 0x45
    .WORD NEXT_ROW
    .BYTE 0x46
    .WORD PREV_ROW
    .BYTE 0x67
    .WORD CLEAR_TAB
    .BYTE 0x4C
    .WORD INSERT_LINES
    .BYTE 0x4D
    .WORD DELETE_LINES
    .BYTE 0x49
    .WORD TAB_FORWARD
    .BYTE 0x5a
    .WORD TAB_BACKWARD
    .BYTE 0x73
    .WORD VT_SAVE
    .BYTE 0x75
    .WORD VT_RESTORE
    .BYTE 0

NEXT_ROW:
    MVI H,1
DOWN:
    MOV A,L
    ADD B
    JC MAX_ROW
    CPI ROW_LIMIT
    JC SET_ROW
MAX_ROW:
    MVI A,ROWS
SET_ROW:
    MOV B,A
    RST LAST_ROW
    CMP B
    JC ROW_CLIPPED
    MOV A,B
ROW_CLIPPED:
    MOV L,A
    JMP SET_CURSOR

PREV_ROW:
    MVI H,1
UP:
    MOV A,L
    SUB B
    JC MIN_ROW
    JNZ SET_ROW
MIN_ROW:
    MVI A,1
    JMP SET_ROW

RIGHT:
    MOV A,H
    ADD B
    JC MAX_COLUMN
SET_COLUMN:
    CALL CLAMP_COL
MOVE_COLUMN:
    MOV H,A
    JMP SET_CURSOR

MAX_COLUMN:
    LDA 0xf63c
    JMP MOVE_COLUMN
LEFT:
    MOV A,H
    SUB B
    JC MIN_COLUMN
    JNZ MOVE_COLUMN
MIN_COLUMN:
    MVI A,1
    JMP MOVE_COLUMN

COLUMN:
    MOV A,B
    JMP SET_COLUMN

CLAMP_COL:
    MOV E,A
    LDA 0xf63c
    CMP E
    RC
    MOV A,E
    RET
POSITION:
    LDA SECOND_PARAM
    ORA A
    JNZ POSITION_COLUMN
    INR A
POSITION_COLUMN:
    CALL CLAMP_COL
POSITION_ROW:
    MOV H,A
ROW:
    MOV A,B
    CPI ROW_LIMIT
    JC SET_ROW
    JMP MAX_ROW

SAVE_CURSOR:
    LHLD 0xf639
    SHLD SAVED_CURSOR
    RET

; VT_RESTORE has already loaded the saved column and row into HL.
LOAD_CURSOR:
    MOV A,L
    JMP SET_ROW

ERASE_SCREEN:
    CPI 2
    JZ CLEAR_KEEP_CURSOR
    CPI 1
    JZ ERASE_TO_TOP
    ORA A
    RNZ
    MVI A,0x4A
    JMP DVI_ESCAPE
CLEAR_KEEP_CURSOR:
    PUSH H
    CALL CLEAR_SCREEN
    POP H
    JMP SET_CURSOR
CLEAR_SCREEN:
    MVI A,0x45
    JMP DVI_ESCAPE

ERASE_LINE:
    CPI 1
    JZ ERASE_TO_LEFT
    CPI 2
    JZ CLEAR_LINE
    ORA A
    RNZ
    MVI A,0x4B
    JMP DVI_ESCAPE
ERASE_TO_TOP:
    PUSH H
    LXI H,0x0101
ERASE_TOP_ROW:
    XTHL
    MOV A,L
    XTHL
    CMP L
    JZ ERASE_TOP_LAST
    PUSH H
    CALL SET_CURSOR
    MVI A,0x4B
    CALL DVI_ESCAPE
    POP H
    INR L
    JMP ERASE_TOP_ROW
ERASE_TOP_LAST:
    POP H
ERASE_TO_LEFT:
    ; Blank the prefix without printing in the last column of the screen.
    PUSH H
    MOV B,H
    MVI H,1
    PUSH B
    CALL SET_CURSOR
    POP B
ERASE_PREFIX:
    LDA 0xf63c
    CMP B
    JZ ERASE_LAST_CELL
    MVI A,32
    PUSH B
    CALL H_CHAR             ; erase fill is local, never echoed
    POP B
    DCR B
    JNZ ERASE_PREFIX
    JMP RESTORE_ERASE_CURSOR
CLEAR_LINE:
    PUSH H
    MVI H,1
    CALL SET_CURSOR
ERASE_LAST_CELL:
    MVI A,0x4B
    CALL DVI_ESCAPE
RESTORE_ERASE_CURSOR:
    POP H
    JMP SET_CURSOR

; Leave room for a whole reply before the ROM ISR reaches its 40-byte
; XOFF threshold. A competing ISR transmission can clobber a data byte
; or block reception. The ROM helper checks FF42 and its own pause flag.
PAUSE_REPLY:
    PUSH H
    LXI H,0x6e1e
    JMP ROM_CALL
ANSI_STATUS:
    LHLD 0xf639
    LDA PARAMS
STATUS:
    PUSH PSW
    RST RX_PENDING
    CALL TX_DRAIN
    LDA 0xff86
    CPI 24
    JC STATUS_READY
    CALL PAUSE_REPLY
STATUS_READY:
    POP PSW
    CPI 6
    JZ REPORT_CURSOR
    CPI 5
    RNZ
    LXI H,OK_REPLY
    JMP SEND_STRING
REPORT_CURSOR:
    ; Format the current coordinates before decoding any more input.
    LXI D,TX_BUFFER
    MOV A,E
    STA TX_NEXT
    MVI A,27
    STAX D
    INR E
    MVI A,0x5b
    STAX D
    INR E
    MOV A,L
    CALL SEND_DECIMAL
    MVI A,0x3B
    STAX D
    INR E
    MOV A,H
    CALL SEND_DECIMAL
    MVI A,0x52
    STAX D
    LDA TX_NEXT
    JMP TX_SERVICE

SEND_DECIMAL:
    MVI B,0x30
    CPI 10
    JC SEND_UNITS
TENS:
    SUI 10
    INR B
    CPI 10
    JNC TENS
    MOV C,A
    MOV A,B
    STAX D
    INR E
    MOV A,C
SEND_UNITS:
    ADI 0x30
    STAX D
    INR E
    RET

; A = low byte of the next unsent reply character. Poll with interrupts
; masked. Remote XOFF only matters if software flow control is enabled.
TX_SERVICE:
    MOV L,A
    MVI H,TX_PAGE
    IN 0xd8
    ANI 0x10
    RZ
    LDA 0xff42
    ORA A
    JZ TX_CTS
    LDA 0xff40
    ORA A
    RNZ
TX_READY:
    ; Only the last byte of a cursor reply can be R.
    MOV A,M
    OUT 0xc8
    CPI 0x52
    JZ TX_DONE
    INR L
    MOV A,L
TX_STORE:
    STA TX_NEXT
    RET
TX_CTS:
    CALL CTS
    RNZ
    JMP TX_READY
TX_DONE:
    XRA A
    JMP TX_STORE

; Complete earlier output before another reply, local key or modal I/O.
TX_DRAIN:
    ; Cursor reports can mark the end of a display update. Submit
    ; earlier bytes before replying or returning to a local menu.
    CALL Q_DRAIN
    LDA TX_NEXT
    ORA A
    RZ
    PUSH H
    MVI H,TX_PAGE
    MOV L,A
TX_MORE:
    MOV A,M
    RST SEND
    MOV A,M
    INR L
    CPI 0x52
    JNZ TX_MORE
    POP H
    JMP TX_DONE

NEXT_LINE:
    CALL UNWRAP
    MVI A,13
    CALL CHAR_OUT
LINE_FEED:
    ; Keep the DVI native LF for the full page (and for PETSCII).
    LDA MODE
    ORA A
    JNZ NATIVE_LF
    LDA REGION_TOP
    DCR A
    JNZ INDEX
    RST LAST_ROW
    MOV E,A
    LDA BOTTOM
    CMP E
    JC INDEX
NATIVE_LF:
    CALL UNWRAP
    MVI A,10
    JMP CHAR_OUT

SEND_STRING:
    CALL TX_DRAIN
TX_STRING:
    MOV A,M
    ORA A
    RZ
    PUSH H
    RST SEND
    POP H
    INX H
    JMP TX_STRING

REAL_ESCAPE:
    PUSH PSW
    MVI A,27
    CALL RAW_CHAR
    POP PSW
RAW_CHAR:
    PUSH B
    PUSH D
    PUSH H
    CALL SCREEN_OUT
    POP H
    POP D
    POP B
    RET
CHAR_OUT:
    PUSH B
    MOV C,A
    LDA PR_ON
    ORA A
    MOV A,C
    CNZ PR_TAP
    PUSH D
    PUSH H
    CALL H_PRINT_C
    POP H
    POP D
    POP B
    RET

OK_REPLY:
    .BYTE 27,0x5B,0x30,0x6E,0
