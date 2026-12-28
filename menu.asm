; F6 local menu. P_LOCAL = 0 for host input, 1 for the main menu,
; 2 for the mode picker, 3 for Save and 4/5 for disk filenames, 6 for ZRQINIT.
; 7 selects printer output, 8/9 print the CRT/history.
; 10 stages a raw ASCII dial command on LCD rows 6 and 7.
; 11 lends the LCD to the address book, 12 marks a completed save.
; 13..16 confirm exit, reset, history off and history clear.
MENU_KEY:
    LDA P_LOCAL
    CPI 13
    JC NORMAL_MENU
    MOV B,A
    POP PSW
    CALL CONFIRM_KEY
    JC CONFIRM_CANCEL
    JNZ ASCII_ARROW
    MOV A,B
    CPI 14
    RC                      ; only confirmed Exit returns carry
    JZ MENU_RESET
    XRA A
    STA P_LOCAL
    STA P_ACTIVE
    LDA H_VIEW
    ORA A
    JZ H_DROP               ; low-memory screen has no frozen page
    MOV A,B
    SUI 13                  ; H_LIVE actions 2 = disable, 3 = clear
    STA H_MENU
    JMP H_LIVE
; Same READ_KEY result for the live menus and the Files frame.
; Check carry (cancel) first, then zero (confirm). Ignore other keys.
CONFIRM_KEY:
    JC CONFIRM_FN
    CPI 27
    JZ CONFIRM_ESC
    ANI 0xdf
    XRI 89                  ; Y or y, clear carry
    RET
H_WORK_FAIL:
CONFIRM_ESC:
    STC
    RET
CONFIRM_FN:
    ADI 1                   ; only F8 (FFh) sets carry
    RET
CONFIRM_CANCEL:
    MOV A,B
    CPI 14
    JC MENU_CLOSE
    JZ MENU_OPEN
    XRA A
    STA P_LOCAL
    LDA H_VIEW
    ORA A
    JZ H_NO_VIEW
    JMP H_RESUME
NORMAL_MENU:
    CPI 10
    JZ DIAL_KEY
    POP PSW                  ; original ROM key and function-key carry
    JC MENU_FUNCTION
    CPI 27
    JZ MENU_CLOSE
MENU_LETTER:
    MOV C,A
    CALL MENU_PAGE_6
    JZ ZD_KEY
    CPI 7
    JZ PR_KEY
    CPI 4
    MOV A,C
    JNC S_KEY
    ANI 0xdf
    MOV C,A
    LDA P_LOCAL
    CPI 3
    JZ S_CHOICE
    CPI 2
    MOV A,C
    JZ MODE_KEY
    CPI 68                   ; D
    JZ DIAL_OPEN
    CPI 80                   ; P
    JZ PR_MENU
    CPI 83                   ; S
    JZ S_MENU
    CPI 72                   ; H
    JZ MENU_HISTORY
    CPI 70                   ; F
    JZ MENU_FILES
    CPI 82                   ; R
    JZ ASK_RESET
    CPI 84                   ; T
    JNZ ASCII_ARROW
    MVI A,2
    JMP PICK_OPEN
MENU_FUNCTION:
    CPI 0xff
    JZ MENU_BACK
    SUI 0xf8
    JC ASCII_ARROW
    MOV C,A
    LDA P_LOCAL
    CPI 2
    JZ PICK_KEY
    LXI H,MENU_KEYS
    JC MENU_TRANSLATE        ; main menu, F1..F7
    LXI H,MENU_SH
    CPI 3
    JZ MENU_TRANSLATE
    CPI 6
    JC S_FUNCTION            ; filename screens 4 and 5
    JNZ MENU_TRANSLATE       ; printer
    DCX H                    ; ZRQINIT only accepts R
MENU_TRANSLATE:
    MOV E,C
    MVI D,0
    DAD D
    MOV A,M
    JMP MENU_LETTER
MENU_KEYS:
    .text "TSPRHDF"
    .text "R"
MENU_SH:
    ; Save ignores E, printer accepts it. Both ignore spaces.
    .text "SHE    "
MENU_BACK:
    LDA P_LOCAL
    CPI 7
    JZ MENU_OPEN
    CPI 6
    JZ MENU_CLOSE
    CPI 4
    JNC S_MENU
    CPI 1
    JZ MENU_CLOSE
MENU_OPEN:
    CALL PICK_RESTORE
    MVI A,1
    LXI H,LOCAL_TEXT
MENU_RENDER:
    STA P_LOCAL
    SHLD P_TEXT
    CPI 1
    JZ MENU_TOP
    CALL UI_HIDE
    LXI H,0x0104
    SHLD P_CELL_POS
    LXI H,0xfe78
MENU_INIT:
    SHLD P_MIRROR
    XRA A
    STA LCD_OFFSET
    RET

; Paint at most one changed LCD cell per poll. P_ACTIVE is the high
; byte of the ROM text pointer. A new page replaces an unfinished one.
; CR pads to the end of a row, NUL blanks the rest of the panel.
MENU_CELL:
    LHLD P_TEXT
    MOV C,M
    MOV A,C
    ORA A
    JZ MENU_PAD
    JM MENU_SPACES
    CPI 32
    JNC MENU_ADVANCE
    CPI 13
    JZ MENU_PAD
    JC MENU_SETTING
    ; F, 6 and 7 are encoded as ASCII minus 40 so the four label
    ; cells can be blanked in Dial and whenever PET locks the format.
    ADI 40
    MOV C,A
    CALL PICK_EDITABLE
    JNZ MENU_ADVANCE
    MVI C,32
MENU_ADVANCE:
    INX H
    SHLD P_TEXT
    JMP MENU_DRAW
; Emit one character per poll even inside a phrase. MENU_INIT discards
; a partial expansion whenever a key replaces the unfinished page.
MENU_SETTING:
    CPI 5
    JNZ FORMAT_CELL
    PUSH H
    MVI D,0
    LDA B_DEFAULT
    LXI H,FLOW_PICK
    CALL FLOW_EFFECTIVE
    CPI 69
    LXI H,FLOW_OFF
    JC MENU_PHRASE
    LXI H,FLOW_SW
    JZ MENU_PHRASE
    LXI H,FLOW_HW
    JMP MENU_PHRASE
MENU_WORD:
    PUSH H
    CALL LCD_WORD
MENU_PHRASE:
    LDA LCD_OFFSET
    MOV E,A
    DAD D
    MOV A,M
    MOV C,A
    POP H
    ORA A
    JM MENU_LAST
    LXI H,LCD_OFFSET
    INR M
    JMP MENU_DRAW
MENU_LAST:
    ANI 127
    MOV C,A
    XRA A
    STA LCD_OFFSET
    JMP MENU_ADVANCE
MENU_SPACES:
    CPI 169
    JNC MENU_WORD
    ; Leave the text pointer on a padding token until its last space.
    LDA P_CELL_COLUMN
    ORI 128
    CMP C
    MVI C,32
    JNC MENU_ADVANCE
MENU_PAD:
    MVI C,32
MENU_DRAW:
    LHLD P_MIRROR
    MOV A,M
    INX H
    SHLD P_MIRROR
    LHLD P_CELL_POS
    CMP C
    JZ MENU_NEXT
    LDA P_LOCAL
    CPI 10
    JZ DIAL_PROTECT
    ; Typed filename bytes can arrive before this redraw reaches row 6.
    MOV A,L
    CPI 6
    JNZ MENU_PAINT
    CALL MENU_PAGE_6
    JNC MENU_PAINT
    CPI 4
    JC MENU_PAINT
    LDA S_LEN
    CMP H
    JNC MENU_NEXT
MENU_PAINT:
    CALL P_CELL
MENU_NEXT:
    INR H
    MOV A,H
    CPI 41
    JC MENU_SAVE
    INR L
    MOV A,L
    CPI 9
    JZ MENU_DONE
    MVI H,1
    PUSH H
    LHLD P_TEXT
    MOV A,M
    CPI 13
    JNZ MENU_SAME
    INX H
    MOV A,M
    ; CR 04h selects the current Save format, including on retries.
    CPI 4
    JZ S_OPTIONS
    ; CR 01h followed by a word continues in a shared block.
    DCR A
    JZ MENU_JUMP
    ; CR 02h selects a continuation by panel. Mode/Save use the first
    ; address, Dial/Printer the second. Other bytes begin ordinary rows.
    DCR A
    JNZ MENU_ROW
    LDA P_LOCAL
    CPI 4
    JC MENU_JUMP
    INX H
    INX H
MENU_JUMP:
    INX H
    XCHG
    LHLX
MENU_ROW:
    ; Both picker continuations can start with the same notice token.
    MOV A,M
    CPI 3
    JNZ MENU_SET
    LHLD PICK_MESSAGE
MENU_SET:
    SHLD P_TEXT
MENU_SAME:
    POP H
MENU_SAVE:
    SHLD P_CELL_POS
    RET
MENU_DONE:
    XRA A
    STA P_ACTIVE
    CALL PICK_ACTIVE
    RNZ
    ; Change attributes only after the underlying text is complete.
    CALL PICK_CLEAR
    CALL PICK_PET
    JNZ PICK_MARK
    LDA B_SOURCE
    ADI 4
PICK_MARK:
    INR A
    STA B_AUTO
    MVI C,1
    JMP PICK_SPAN

; Book also owns the header, while it temporarily borrows the panel.
PICK_HIDDEN:
    CALL BOOK_ACTIVE
    RZ
PICK_ACTIVE:
    LDA P_LOCAL
    ANI 247
    CPI 2                   ; Mode 2 or Dial 10
    RET
PICK_RESTORE:
    CALL PICK_ACTIVE
    RNZ
    CALL PICK_CLEAR
    LXI H,0x0101
    LXI D,0xfe00
    MVI B,2
    CALL P_RANGE
    CALL P_HEADER_ONLY
    ; Restore printer echo or its auto-stop warning in column 40.
    LXI H,0x2801
    MVI C,80
    LDA PR_ON
    ORA A
    JNZ P_CELL
    LDA PR_CR
    INR A
    MVI C,33
    RNZ
    JMP P_CELL
; B_AUTO is the last painted span, 1..6, or zero during initial paint.
; It can lag B_DEFAULT if another key arrives during a repaint.
PICK_CLEAR:
    CALL B_AUTOMATIC
    RZ
    MVI C,0
PICK_SPAN:
    DCR A
    MOV E,A
    ADD A
    ADD E
    MOV E,A
    MVI D,0
    LXI H,PICK_SPANS
    DAD D
    MOV B,M
    INX H
    MOV E,M
    INX H
    MOV H,M
    MOV A,E
    CPI 120                 ; row 3 before FE78, row 4 otherwise
    SBB A
    ADI 4
    MOV L,A
    MVI D,254
    JMP B_INVERT
; Length, offset in the FE00 LCD mirror, one-based column.
PICK_SPANS:
    .BYTE 8,84,5
    .BYTE 4,104,25
    .BYTE 5,124,5
    .BYTE 4,130,11
    .BYTE 4,148,29
    .BYTE 3,153,34

MENU_HISTORY:
    CALL MENU_CHILD
    JMP H_FIVE
MENU_FILES:
    CALL MENU_CHILD
    JMP TRANSFER
MENU_CHILD:
    MVI A,1
    STA UI_PARENT
    XRA A
    STA P_LOCAL
    RET
MENU_CLOSE:
    CALL PICK_RESTORE
    XRA A
    STA P_LOCAL
    LXI H,P_SHORTCUTS
    SHLD P_TEXT
MENU_TOP:
    LXI H,0x0102
    SHLD P_CELL_POS
    LXI H,0xfe28
    JMP MENU_INIT

MODE_KEY:
    CPI 13
    JZ MODE_COMMIT
    LXI H,MODE_KEYS
    MVI C,5
    CALL CODE_INDEX
    JNZ ASCII_ARROW
    MOV A,C
    ; Legacy mode letters still apply immediately unless history
    ; would be lost. Stage that case just like a function key.
    CALL PICK_STORE
    CALL WIDTH_HISTORY
    JNZ MODE_WARNING
    LDA B_DEFAULT
    JMP MODE_SET
MODE_KEYS:
    .text "PTVSA"
MODE_SET:
    MOV B,A
    LHLD ENC_PICK
    SHLD ENC
    CALL DIAL_WIDTH
    JZ MODE_KEEP
MODE_WIDTH:
    LDA H_CAP
    ORA A
    JZ MODE_RESIZE
    ; Both widths use 90-byte rows, so
    ; retain the allocation and pointer map. RESET blanks live rows
    ; at the new width. Include row 25 even when LABEL hides it.
    PUSH B
    XRA A
    STA H_COUNT
    STA H_BACK
    MVI A,25
    STA H_HEAD
    CALL H_BLANK_LINE
    POP B
MODE_RESIZE:
    MOV A,B
    STA MODE
    CPI 4
    JZ MODE_NARROW
    LDA 0xf63d
    PUSH PSW
    CALL LEAVE_PET_STYLE
    LDA WIDTH_PREF
    CPI 40
    JZ MODE_40
    CALL WIDE
    JMP MODE_LABELS
MODE_40:
    CALL NARROW
MODE_LABELS:
    CALL PET_WIDE_LABELS
    POP PSW
    ORA A
    CNZ LABELS_ON
    JMP WIDTH_RESET
MODE_NARROW:
    CALL PET_ENTER
    JMP WIDTH_RESET
MODE_KEEP:
    MOV A,B
    STA MODE
    CALL CLEAR_BANNER
    CALL RESET_PARSER
    CALL IS_PET
    JZ MENU_REFRESH
    ; DEC modes end at row 24 even when LABEL is off.
    LDA MODE
    CPI 2
    JC MENU_REFRESH
    LHLD 0xf639
    MOV A,L
    CPI VT_LIMIT
    JC MENU_REFRESH
    MVI L,VT_ROWS
    CALL SET_CURSOR
    JMP MENU_REFRESH
ASK_RESET:
    MVI A,14
    LXI H,RESET_QUESTION
    JMP MENU_RENDER
RESET_QUESTION:
    .msg "Reset terminal and clear the DVI?"
    .hex 0d 0d 0d 01
    .WORD CONFIRM_KEYS
MENU_RESET:
    ; Respect a VT52/100 transition initiated by the host.
    CALL CURRENT_MODE
    STA MODE
WIDTH_RESET:
    XRA A
    STA BANNER_VISIBLE
    CALL RESET
MENU_REFRESH:
    CALL CURSOR_ON
    CALL UPDATE_PF
    CALL REFRESH_MODE
    JMP MENU_CLOSE

LOCAL_TEXT:
    .msg "Local menu"
    .hex 0d
    .lcd "F1 Mode    F2 Save   F3 Print  F4 Reset"
    .hex 0d
    .lcd "F5 History F6 Dial   F7 Files  F8 Back"
    .hex 0d 0d
    .lcd "Reset clears the DVI.         Esc Close"
    .hex 00
MODE_TEXT:
    .lcd "             TERMINAL MODE"
    .hex 0d 0d 01
    .WORD PICK_KEYS
DIAL_TEXT:
    .lcd "            DIAL CONNECTION"
    .hex 0d
; Row 2 of Dial and row 6 of Mode. Only non-PET Mode offers F6/F7.
; 06..0A copy the five encoding cells, 95 pads through column 21,
; and 0B emits the width tens digit before the literal zero.
PICK_FORMAT:
    .hex 20 1e 0e
    .msg " Encoding "
    .hex 06 07 08 09 0a
    .hex 95 1e 0f
    .msg " Width "
    .hex 0b 30 0d 02
    .WORD PICK_NOTE
    .WORD PICK_KEYS
PICK_KEYS:
    .lcd " F1 ANSI-BBS         F2 DUMB"
    .hex 0d
    .lcd " F3 VT100/VT52       F4 PET GRPH/MIX"
    .hex 0d 02
    .WORD MODE_FLOW
    .WORD PICK_NOTE
MODE_FLOW:
    .msg " F5 Flow "
    .hex 05 0d 01
    .WORD PICK_FORMAT
PICK_NOTE:
    .hex 03
MODE_RESTART:
    .msg " History restarts."
MODE_CLEAR:
    .msg " DVI clears."
PICK_BLANK:
    .hex 0d 02
    .WORD MODE_FOOT
    .WORD DIAL_ROWS
MODE_FOOT:
    .lcd " Enter Apply        F8 Back   Esc Close"
    .hex 00
MENU_FOOTER:
    .lcd "F8 Back             Esc Close"
    .hex 00

; Files and Dial never overlap. Book preserves B_DEFAULT for
; the target, B_SOURCE for staged PETSCII case, S_LEN for the command length and the LCD mirror for bytes.
DIAL_OPEN:
    XRA A
    STA S_LEN
    MVI A,10
PICK_OPEN:
    STA P_LOCAL
    LHLD ENC
    SHLD ENC_PICK
    LDA FLOW
    STA FLOW_PICK
    XRA A
    STA B_AUTO
    LDA SHIFT
    STA B_SOURCE
    CALL CURRENT_MODE
    STA B_DEFAULT
PICK_SELECT:
    CALL PICK_STORE
DIAL_REDRAW:
    CALL DIAL_WIDTH
    JNZ PICK_CHANGE
    ; Only an empty Dial command needs the input hint.
    LDA P_LOCAL
    XRI 10
    LXI H,S_LEN
    ORA M
    LXI H,PICK_BLANK
    JNZ PICK_LAYOUT
    LXI H,DIAL_BODY
    JMP PICK_LAYOUT
PICK_CHANGE:
    LDA H_CAP
    ORA A
    LXI H,MODE_CLEAR
    JZ PICK_LAYOUT
MODE_WARNING:
    LXI H,MODE_RESTART
PICK_LAYOUT:
    SHLD PICK_MESSAGE
    LDA P_LOCAL
    CPI 2
    LXI H,MODE_TEXT
    JZ PICK_TITLE
    LXI H,DIAL_TEXT
PICK_TITLE:
    SHLD P_TEXT
    LXI H,0x0101
    SHLD P_CELL_POS
    LXI H,0xfe00
    JMP MENU_INIT
DIAL_KEY:
    POP PSW
    JC DIAL_FUNCTION
    CPI 27
    JZ MENU_CLOSE
    CPI 13
    JZ DIAL_GO
    CPI 8
    JZ DIAL_BS
    CPI 127
    JZ DIAL_BS
    JNC ASCII_ARROW
    CPI 32
    JC ASCII_ARROW
    MOV C,A
    LDA S_LEN
    CPI 80
    JNC DIAL_OVER
    INR A
    STA S_LEN
    JMP DIAL_WRITE
DIAL_FUNCTION:
    CPI 252
    JZ BOOK_OPEN
    CPI 255
    JZ MENU_OPEN
    SUI 248
    MOV C,A
PICK_KEY:
    MOV A,C
    CPI 5
    JC PICK_NORMAL
    ; Only Mode has F6 and F7, Dial uses these keys separately.
    CALL PICK_EDITABLE
    JZ ASCII_ARROW
    LXI H,ENC_PICK
    MOV A,C
    CPI 6
    JZ PICK_WIDTH
    MOV A,M
    INR A
    ANI 3
    MOV M,A
    JMP DIAL_REDRAW
PICK_WIDTH:
    INX H                   ; WIDTH_PICK follows ENC_PICK
    MOV A,M
    XRI 120
    MOV M,A
    JMP DIAL_REDRAW
PICK_NORMAL:
    CPI 4
    JZ FLOW_CYCLE
    CPI 2
    JC PICK_SELECT
    JZ PICK_DEC
    CPI 3
    JNZ ASCII_ARROW
    ; F4 enters PET GRPH, then alternates GRPH/MIX.
    CALL PICK_PET
    MVI A,0
    JNZ DIAL_STAGE
    LDA B_SOURCE
    XRI 1
DIAL_STAGE:
    STA B_SOURCE
    MVI A,4
    JMP PICK_SELECT
PICK_DEC:
    ; Only VT100 advances to VT52. Every other choice selects VT100.
    LDA B_DEFAULT
    CPI 2
    MVI A,2
    JNZ PICK_SELECT
    INR A
    JMP PICK_SELECT
DIAL_BS:
    LDA S_LEN
    ORA A
    RZ
    DCR A
    STA S_LEN
    INR A
    CPI 81
    JZ DIAL_REDRAW
    MVI C,32
DIAL_WRITE:
    ; Repaint on the first character and on erasing the last one.
    CPI 1
    JNZ DIAL_COLUMN
    PUSH B
    CALL DIAL_REDRAW
    POP B
    MVI A,1
DIAL_COLUMN:
    CPI 41
    JC S_EDIT
    SUI 40
    MOV H,A
    MVI L,7
    CALL P_CELL
    ORA A
    RET
DIAL_OVER:
    MVI A,81
    STA S_LEN
    LXI H,DIAL_LONG
    JMP PICK_LAYOUT

; Keep typed characters during incremental painting.
DIAL_PROTECT:
    MOV A,L
    CPI 6
    JZ DIAL_FIRST
    CPI 7
    JNZ MENU_PAINT
    MOV A,H
    ADI 40
    JMP DIAL_COMPARE
DIAL_FIRST:
    MOV A,H
DIAL_COMPARE:
    MOV B,A
    LDA S_LEN
    CMP B
    JNC MENU_NEXT
    JMP MENU_PAINT

WIDTH_HISTORY:
    LDA H_CAP
    ORA A
    RZ
DIAL_WIDTH:
    LDA MODE
    MOV H,A
    LDA B_DEFAULT
    XRA H
    ANI 4
    RNZ
    CALL PICK_COLS
    MOV H,A
    LDA 0xf63c
    CMP H
    RET
PICK_COLS:
    CALL PICK_PET
    LDA WIDTH_PICK
    RNZ
    MVI A,40
    RET
PICK_STORE:
    LXI H,B_DEFAULT
    CMP M
    RZ
    MOV M,A
    CPI 1                   ; ANSI -> 0 (CP437), all others -> 1 (ASCII)
    SBB A
    INR A
    STA ENC_PICK
    RET
DIAL_GO:
    LDA S_LEN
    ORA A
    RZ
    CPI 81
    JNC DIAL_OVER
    MOV B,A
    LXI H,0xfec8
DIAL_SEND:
    PUSH B
    PUSH H
    MOV A,M
    RST SEND
    ; Service echo on long commands before the terminating CR.
    RST RX_PENDING
    JZ DIAL_NEXT
    CALL RECEIVE
    JC DIAL_NEXT
    PUSH PSW
    CALL CLEAR_BANNER
    POP PSW
    CALL DECODE
    CALL TX_DRAIN
DIAL_NEXT:
    POP H
    POP B
    INX H
    DCR B
    JNZ DIAL_SEND
    ; A fast modem can fill the ROM receive queue during a DVI resize.
    ; Finish resizing before CR starts the call. SEND_KEY sends the
    ; literal CR even in PET MIX or DEC newline mode.
    CALL DIAL_WIDTH
    JZ DIAL_SAME_WIDTH
    LDA B_DEFAULT
    CALL PICK_COMMIT
    MVI A,13
    JMP SEND_KEY
DIAL_SAME_WIDTH:
    MVI A,13
    RST SEND
PICK_CHANGED:
    CALL CURRENT_MODE
    MOV B,A
    LDA B_DEFAULT
    CMP B
    JNZ PICK_COMMIT
    STA MODE
    CPI 4
    JZ PICK_PET_APPLY
    CALL PICK_ENCODING
    MOV M,A
    CNZ UTF_CLEAR
    JMP MENU_CLOSE
PICK_PET_APPLY:
    CALL MENU_CLOSE
    JMP DIAL_APPLY
; Emulation A, flow preference at HL. PET cannot use XON/XOFF.
FLOW_EFFECTIVE:
    CPI 4
    MOV A,M
    RNZ
    ANI 254                 ; E becomes D, D and H are unchanged
    RET
; Like LCD_WORD, the final character in each flow name has bit 7 set.
FLOW_OFF:                    ; Off
    .text "Of"
    .hex e6
FLOW_SW:                     ; XON/XOFF
    .text "XON/XOF"
    .hex c6
FLOW_HW:                     ; RTS/CTS
    .text "RTS/CT"
    .hex d3
FLOW_CYCLE:
    LDA FLOW_PICK
    CPI 72
    MVI A,68
    JZ FLOW_STAGE
    CALL PICK_PET
    JZ FLOW_HARD
    LDA FLOW_PICK
    INR A
    CPI 69
    JZ FLOW_STAGE
FLOW_HARD:
    MVI A,72
FLOW_STAGE:
    STA FLOW_PICK
    JMP DIAL_REDRAW
FLOW_SOFT:
    LDA FLOW
    ANI 1                  ; only E has bit 0 set
    JZ FLOW_STORE
    MVI A,175              ; same enable value as ROM 6F31h
FLOW_STORE:
    STA 0xff42
    RET
PICK_ENCODING:
    LDA ENC_PICK
    LXI H,ENC
    CMP M
    RET
MODE_COMMIT:
    LDA FLOW_PICK
    LXI H,FLOW
    CMP M
    JZ FLOW_SAME
    MOV M,A
    CALL RTS_ON
    ; Release a prior local XOFF before disabling software flow.
    LXI H,0x6e0b
    SHLD TARGET
    CALL GATE
    LXI H,0
    SHLD 0xff40
    CALL IS_PET
    CNZ FLOW_SOFT
    CALL DIAL_WIDTH
    JNZ FLOW_SAME
    CALL PICK_ENCODING
    JZ PICK_CHANGED
FLOW_SAME:
    LDA B_DEFAULT
PICK_COMMIT:
    CPI 4
    JNZ MODE_SET
    CALL MODE_SET
DIAL_APPLY:
    ; Width changes reset the parser. Apply case after reset and before
    ; returning to the serial poll. Do not remap an existing screen.
    LDA B_SOURCE
    STA G1
    CALL PET_SHIFT
    ORA A
    RET
DIAL_LONG:
    .msg " 80 byte limit."
    .hex 0d 01
    .WORD DIAL_ROWS
DIAL_BODY:
    .msg " Command or F5 for Book"
    .hex 0d
DIAL_ROWS:
    .hex 0d 0d
    .lcd " F5 Book  Enter Dial  F8 Back  Esc Close"
    .hex 00

; Fixed five-character names. Emit one cell on each incremental paint.
FORMAT_CELL:
    CPI 11
    JZ WIDTH_DIGIT
    SUI 6
    MOV B,A
    PUSH H
    CALL PICK_PET
    LDA ENC_PICK
    JNZ FORMAT_INDEX
    MVI A,4
FORMAT_INDEX:
    LXI H,FORMATS
    CALL FIVE_INDEX
    MOV E,B
    DAD D
    MOV C,M
    POP H
    JMP MENU_ADVANCE
WIDTH_DIGIT:
    PUSH H
    CALL PICK_COLS
    POP H
    ANI 16                  ; 40/80 -> 0/16 -> 0/4 -> ASCII 4/8
    RRC
    RRC
    ADI 52
    MOV C,A
    JMP MENU_ADVANCE
FORMATS:
    .text "CP437ASCIIM100 UTF-8PET  "

; Z if the format row is read-only. Dial=10, Mode=2.
PICK_EDITABLE:
    LDA P_LOCAL
    CPI 10
    RZ
PICK_PET:
    LDA B_DEFAULT
    CPI 4
    RET

LOCAL_ACTIVE:
    LDA P_LOCAL
    ORA A
    RET

; ZMODEM confirmation is page 6, immediately after both Save filenames.
MENU_PAGE_6:
    LDA P_LOCAL
    CPI 6
    RET
