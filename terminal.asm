; Temporary system-call gate. The session keeps the stack below this copy.
; Only the system ROM runs with interrupts enabled.
BRIDGE:
BRIDGE_GATE:
    PUSH PSW
    LDA 0xff45
    ANI 0xfe
    OUT 0xe8
    POP PSW
    EI
BRIDGE_CALL:
    CALL 0
    DI
    PUSH PSW
    LDA 0xff45
    ORI 1
    OUT 0xe8
    POP PSW
    RET
; Change only the operand while a UTF-8 scalar is incomplete. Like the
; ROM gate, this runs from ALTLCD with interrupts masked in the option bank.
BRIDGE_CHAR:
    JMP DECODE_C
BRIDGE_END:

; Caller has a nonempty US ROM queue and has handled flow control.
; Carry means BREAK. NZ without carry sends errors to the ROM reader.
; BC, D, HL and flags are scratch. Only the system ROM can run the ISR.
DIRECT_READ:
    ; Test SHIFT+BREAK with the same matrix selection as the US ROM.
    ; Masked interrupts keep the row and port B updates atomic.
    IN 0xb9
    MOV C,A
    MVI A,255
    OUT 0xb9
    IN 0xba
    ANI 254
    MOV B,A
    OUT 0xba
    IN 0xe8
    MOV D,A
    MOV A,B
    INR A
    OUT 0xba
    MOV A,C
    OUT 0xb9
    MOV A,D
    ANI 0x81
    JNZ FAST_OK
    STC
    RET
FAST_OK:
    RIM
    ANI 0x70                 ; pending RST 5.5, 6.5 or 7.5
    CNZ RX_PENDING           ; service pending interrupts via the RAM gate
    LDA 0xff89
    ORA A
    RNZ
    LXI H,0xff86
FAST_DIRECT_POP:
    DCR M
    INX H
    MOV C,M                  ; use the old index, then advance modulo 64
    MOV A,C
    INR A
    ANI 63
    MOV M,A
    MOV A,C
    ADI 0x46                 ; byte lives at FF46h + old index
    MOV L,A
    MOV A,M
    CMP A
    RET

; Preserve input HL for SET_CURSOR and the flags from the ROM's
; status tests. The call operand is patched only in the RAM copy.
KEY_PENDING:
    ; Like GET, keep the live auto-off count disabled. Repeat because
    ; ROM keyboard and display calls reload it from the POWR setting.
    XRA A
    STA 0xf931
    PUSH H
    LXI H,0x13db
    ; Inline ROM_CALL here to save a jump on each poll during live I/O.
    SHLD TARGET
    POP H
    JMP GATE
READ_KEY:
    PUSH H
    LXI H,0x12cb
    JMP ROM_CALL
; CTS and RTS are active low. RST SEND saved PSW and sampled CTS.
; Keep the ROM interruptible while awaiting CTS. SHIFT+BREAK cancels.
FLOW_SEND:
    JZ CTS_READY
    CALL RTS_POLL
    PUSH H
    LXI H,0x729f
    SHLD TARGET
    POP H
    CALL GATE
    JNC CTS_WAIT
    POP PSW
    STC
    RET
CTS_READY:
    POP PSW
    PUSH H
    LXI H,0x6e32
    JMP ROM_CALL
CTS:
    LDA FLOW
    CPI 72
    JNZ A_NONE
    IN 0xbb
    ANI 16
    RET

; Leave room for bytes already queued at the sender. The bridge runs
; with interrupts masked here, so the other port B bits stay intact.
RTS_POLL:
    LDA FLOW
    CPI 72
    RNZ
    ; Keep RTS closed until history has drained its temporary input.
    LDA H_BUSY
    ORA A
    JNZ RTS_OFF
    LDA 0xff86
    CPI 3
    JC RTS_ON
    CPI 8
    RC
RTS_OFF:
    IN 0xba
    ORI 128
    OUT 0xba
    RET
RTS_ON:
    IN 0xba
    ANI 127
    OUT 0xba
    RET
RECEIVE:
    CALL RTS_POLL
    PUSH H
    LXI H,0x6d7e
    JMP ROM_CALL
DRAW_LABELS:
    PUSH H
    LXI H,0x42a8
    JMP DISPLAY_CALL
REAL_CURSOR:
    PUSH H
    LXI H,0x427c
    JMP DISPLAY_CALL
SCREEN_OUT:
    PUSH H
    LXI H,0x4b44
DISPLAY_CALL:
    CALL Q_DRAIN
ROM_CALL:
    SHLD TARGET
    POP H
    JMP GATE

ENTER:
    RST DVI_PRESENT
    RNZ
    CALL DISK
    RNZ
    LDA 0xf63c
    CPI COLS
    RNZ
    LDA CFG_ENC
    MOV L,A
    MVI H,80
    SHLD ENC
    XRA A
    STA B_ACTIVE
    STA Q_COUNT             ; the empty ring may start at any head position
    STA H_CAP
    STA H_VIEW
    STA H_MENU
    LDA 0xf63d
    STA OLD_LABELS
    ; Save Z with the label flag. BASIC has its own copy. The MENU
    ; launcher enters with all eight slots empty (ROM 5A79h).
    LXI H,0xf789
    LXI D,0xf80a
    MVI B,128
    CALL MATCH
    LDA 0xfaad
    PUSH PSW
    MVI A,0x55
    CALL DVI_ESCAPE
    CALL PREPARE_LABELS
    CALL IS_PET
    JNZ ENTER_RESET
    CALL PET_ENTER
    ; Preserve the configured PETSCII shift state across RESET.
    LDA G1
    PUSH PSW
    CALL RESET
    POP PSW
    STA G1
    STA SHIFT
    JMP START_DVI
ENTER_RESET:
    CALL RESET
    LDA MODE
    ORA A
    JZ START_DVI
    CPI 4
    JZ START_DVI
    CALL DRAW_LABELS
START_DVI:
    CALL P_START
    CALL RUN_SESSION
    LDA 0xf63c
    CPI 40
    CZ PET_LEAVE
    CALL P_CLEAR
    POP PSW
    STA 0xfaad
    CALL RESTORE_KEYS
    RST DVI_PRESENT
    RNZ
    LDA OLD_LABELS
    ORA A
    JNZ LABELS_ON
    CALL HIDE_LABELS
    JMP RESTORE_CURSOR
HIDE_LABELS:
    PUSH H
    LXI H,0x428a
    JMP DISPLAY_CALL

RUN_SESSION:
    XRA A
    STA TX_NEXT
    CALL SHOW_BANNER
    CALL H_START

POLL:
    RST DVI_PRESENT
    JZ CONNECTED
    ; Unwind to MENU without sending further CRT commands.
    CALL H_RELEASE
    RET
CONNECTED:
    LDA P_ACTIVE
    ORA A
    JZ CHECK_KEY
    CALL MENU_CELL
CHECK_KEY:
    JMP VARIANT_KEY
SESSION_KEY:
    CALL KEY_PENDING
    JZ POLL_SERIAL
    CALL ZD_FLUSH
    CALL TX_DRAIN
    CALL KEY
    JC LEAVE
POLL_SERIAL:
    ; Service the display after the keyboard gate has let the UART interrupt.
    CALL TX_POLL
    ; Bound the gap between keyboard, power timer and LCD checks even
    ; when the wire stays busy. Empty or paused queues return via ZD_IDLE.
    CALL RX_EIGHT
    JMP POLL

; Both the main terminal and the browser enter with live parser state.
; Return on an empty UART and display queue, BREAK, or budget exhaustion.
RX_EIGHT:
    MVI A,8
RX_BURST:
    STA RX_BUDGET
BURST_SERIAL:
    LDA 0xff86
    ORA A
    JZ ZD_IDLE
    ; Fetch the software enable flag and pause byte together.
    ; Preserve A (queue count) for the raw and hardware paths.
    LHLD 0xff41
    INR H
    DCR H
    JZ BURST_RAW
    INR L
    JZ ZD_IDLE
    ; With only one or two bytes left after XOFF, let the ROM send XON.
    LDA 0xff8a
    DCR A
    JNZ QUICK_READ
    LDA 0xff86
    CPI 3
    JNC QUICK_READ
    JMP POLL_READ
BURST_RAW:
    ; Each fast pop takes one byte. We must cross 2 on the way
    ; down. Other reads always sample RTS before dequeuing.
    CPI 2
    JC QUICK_READ
    CALL RTS_POLL
QUICK_READ:
    CALL DIRECT_READ
    RC
    JZ GOT_BYTE
POLL_READ:
    CALL RECEIVE
    RC
GOT_BYTE:
    MOV C,A
    ; Only a pending prefix or '*' requires the ZMODEM detector.
    LXI H,BANNER_VISIBLE
    LDA ZD_COUNT
    ORA M
    JNZ BANNER_SLOW
    MOV A,C
    CPI 42
    JZ SKIP_BANNER
    ; L = display bytes pending, H = serial reply pointer.
    LHLD Q_COUNT
    MOV A,H
    ORA L
    CNZ Q_SERVICE
    LDA MODE
    CPI 4
    JZ PET_BYTE
    CALL CHAR_GATE
BYTE_DONE:
    LXI H,RX_BUDGET
    DCR M
    RZ
    RST DVI_PRESENT
    JZ BURST_SERIAL
    RET

BANNER_SLOW:
    PUSH B
    CALL CLEAR_BANNER
    POP B
SKIP_BANNER:
    CALL TX_POLL
    MOV A,C
    CALL ZD_INPUT
    JMP BYTE_DONE
PET_BYTE:
    CALL PET_INPUT
    ; Give the DVI another byte between PETSCII input characters.
    LDA Q_COUNT
    ORA A
    CNZ Q_PUMP
    JMP BYTE_DONE

LEAVE:
    CALL H_RELEASE
    CALL CLEAR_BANNER
    ; Close the display mode but leave the ROM's open serial link alone.
    MVI A,DVI_NORMAL
    JMP H_ESCAPE

CURSOR_ON:
    MVI A,DVI_SHOW
    JMP DVI_ESCAPE

LABELS_ON:
    MVI A,0x54               ; ESC T: reserve bottom row
    CALL DVI_ESCAPE
    CALL DRAW_LABELS
RESTORE_CURSOR:
    MVI A,DVI_SHOW
    JMP REAL_ESCAPE

KEY:
    CALL READ_KEY
    PUSH PSW
    ; Every pasted character enters here. Check both history bytes
    ; together and keep the common case free of extra calls.
    LHLD H_VIEW
    MOV A,H
    ORA L
    JNZ LOCAL_HISTORY
    LDA P_LOCAL
    ORA A
    JNZ MENU_KEY
    POP PSW
    JC FUNCTION_KEY
    MOV C,A
    CALL IS_PET
    MOV A,C
    JZ PET_KEY
    ORA A
    JM OUT_HIGH
    RZ
    CPI 13
    JZ RETURN_KEY
    CPI 0x1C
    JC SEND_KEY
    CPI 0x20
    JNC SEND_KEY
    MOV C,A
    LDA MODE
    CPI 1
    MOV A,C
    JZ ASCII_ARROW
    SUI 0x1C
    LXI H,ARROWS
    CALL BYTE_AT
    PUSH PSW
    MVI A,27
    RST SEND
    LDA LEGACY
    ORA A
    JNZ ARROW_FINAL
    LDA APP_KEYS
    ORA A
    MVI A,0x5B
    JZ ARROW_PREFIX
    MVI A,0x4F
ARROW_PREFIX:
    RST SEND
ARROW_FINAL:
    POP PSW
SEND_KEY:
    RST SEND
; All three callers return with carry clear and A unchanged.
W_INVALID:
X_CLIP_BAD:
ASCII_ARROW:
    ORA A                    ; carry is reserved for the F8 exit
    RET

RETURN_KEY:
    LDA NEWLINE
    ORA A
    MVI A,13
    JZ SEND_KEY
    RST SEND
    MVI A,10
    JMP SEND_KEY

LOCAL_HISTORY:
    CALL LOCAL_ACTIVE
    JNZ H_FILENAME
    POP PSW
    JMP H_KEY
H_FILENAME:
    CPI 13
    JNC MENU_KEY
    POP PSW
    JC H_FILENAME_FUNC
    CPI 27
    JZ H_RESUME
    JMP S_KEY
H_FILENAME_FUNC:
    CPI 255
    JZ H_RESUME
    SUI 0xf8
    MOV C,A
    JMP S_FUNCTION
FUNCTION_KEY:
    MOV C,A
    XRA A
    STA UI_PARENT
    MOV A,C
    ; Count backwards from FF. The remaining F1..F4 now occupy FC..FF.
    INR A
    JZ EXIT_KEY
    INR A
    JZ TRANSFER
    INR A
    JZ MENU_OPEN
    INR A
    JZ H_FIVE
    SUI 0xfc
    JC ASCII_ARROW
    MOV C,A
    CALL IS_PET
    MOV A,C
    JZ PET_FUNC
    ADI 0x50
    MOV C,A
    LDA MODE
    CPI 2
    JC ASCII_ARROW
    MOV A,C
    PUSH PSW
    MVI A,27
    RST SEND
    LDA LEGACY
    ORA A
    JNZ ARROW_FINAL
    MVI A,0x4f
    JMP ARROW_PREFIX
EXIT_KEY:
    LDA H_CAP
    ORA A
    LXI H,EXIT_PROMPT
    JZ ASK_EXIT
    LXI H,EXIT_HISTORY
ASK_EXIT:
    MVI A,13
    JMP MENU_RENDER
EXIT_HISTORY:
    .msg "Discard history and exit to MENU?"
    .hex 0d 01
    .WORD EXIT_NOTE
EXIT_PROMPT:
    .msg "Exit to Model 100 MENU?"
    .hex 0d
EXIT_NOTE:
    .msg "The serial port will close."
    .hex 0d 0d
CONFIRM_KEYS:
    .lcd "Y Confirm           F8 Cancel"
    .hex 00

RESET:
    CALL RESET_PARSER
    JMP CLEAR_SCREEN
RESET_PARSER:
    CALL UTF_CLEAR
    CALL INIT_VT
    XRA A
    STA PARSER
    LXI H,0x0101
    SHLD SAVED_CURSOR
    MVI A,0x66              ; ESC f disables character blink
    CALL DVI_ESCAPE
    MVI A,DVI_NORMAL
    JMP SET_INK

SHOW_BANNER:
    MVI A,1
    STA BANNER_VISIBLE
    CALL IS_PET
    LXI H,NAME_PET
    CNZ LOOKUP
    CALL BANNER_CHAR
    CALL IS_PET
    LXI H,BANNER_END
    JNZ BANNER_CHAR
    LXI H,PET_BANNER
BANNER_CHAR:
    MOV A,M
    ORA A
    RZ
    CALL CHAR_OUT
    INX H
    JMP BANNER_CHAR

CLEAR_BANNER:
    LDA BANNER_VISIBLE
    ORA A
    RZ
    XRA A
    STA BANNER_VISIBLE
    JMP CLEAR_SCREEN

; The ZMODEM detector runs before this shortcut. Keep C intact for the
; full parser on controls, high bytes, pending wraps and the right edge.
DECODE:
    MOV C,A
    LDA MODE
    CPI 4
    JZ PET_INPUT
    JMP CHAR_GATE
; GOT_BYTE already selected non-PET and left MODE in A. Keep it
; in B through both range checks instead of loading it a second time.
DECODE_C:
    MOV B,A
    MOV A,C
    SUI 32
    CPI 95
    JNC NONPRINT
    MOV A,B
    CPI 1
    JZ ASCII_CELL
    LDA PARSER
    ORA A
    JNZ CONTROL_MODE
    LDA PENDING
    ORA A
    JNZ CONTROL_MODE
    LHLD 0xf639
    LDA 0xf63c
    CMP H
    JZ CONTROL_MODE
    MOV A,C
    CPI 0x5f
    JC FAST_PRINT
    MOV A,B
    ORA A
    JNZ MAP_CHAR
FAST_PRINT:
    MOV A,C
    STA GLYPH
    JMP DIRECT_CELL
NONPRINT:
    ; Subtracting 32 wrapped C0 into E0..FF. Preserve parser priority.
    CPI 224
    JNC CONTROL_MODE
    LDA PARSER
    ORA A
    JNZ CONTROL_MODE
    LDA ENC
    CPI 1
    RZ
    JC GROUND
    MOV B,A
    MOV A,C
    CPI 127
    RZ
    DCR B
    DCR B
    JZ PRINT_GLYPH
    ; Isolate C2..F4. Shift away the first two leading ones, rotating
    ; one into a marker that distinguishes the original prefix length.
UTF_START:
    SUI 0xc2
    CPI 51
    JNC UTF_UNKNOWN
    MOV A,C
    RLC
    ADD A
    STA UTF_NEED
    LXI H,UTF_MORE
UTF_ARM:
    SHLD CHAR_TARGET
    RET
CONTROL_MODE:
    MOV A,B
    CPI 1
    MOV A,C
    JC ANSI_INPUT
    JNZ VT_INPUT
    ; Plain ASCII discards ESC so host commands cannot reach the DVI.
    CPI 127
    RNC
    CPI 32
    JNC ASCII_CELL
    CPI 13
    JZ CHAR_OUT
    CPI 7
    RC
    CPI 11
    JC CHAR_OUT
    RET

; Printable ASCII uses firmware wrap at the right margin. ANSI and DEC
; already handle their own right edge before reaching DIRECT_CELL.
ASCII_CELL:
    LHLD 0xf639
    LDA 0xf63c
    CMP H
    JZ CELL_ROM
DIRECT_CELL:
    ; C is a printable byte before the right margin. The common case
    ; without recording still runs the same readiness test.
    PUSH H
    LXI H,H_CAP
    LDA PR_ON
    ORA M
    MOV L,A
    LDA 0xf646
    ORA L
    JNZ Q_OTHER
    MVI L,Q_COUNT_LOW       ; Q_COUNT shares the page with H_CAP
Q_CHECK:
    IN 0x82
    ANI 0x87
    XRI 0x80
    ORA M
    JNZ Q_CELL
    OUT 0x81
    MOV A,C
    OUT 0x80
    ; Mirror the active cursor, Disk BASIC's CRT cursor and the
    ; zero-based print column normally updated by ROM 4B44h.
Q_MIRROR:
    RIM
    ANI 0x70
    CNZ RX_PENDING
    LHLD 0xf639
    MOV A,H
    STA 0xf788
    INR H
    SHLD 0xf639
    SHLD 0xf642
    POP H
    RET
; Recording can use the direct writer after updating the live row.
Q_OTHER:
    LDA H_CAP
    ORA A
    JZ Q_ROM
    LDA 0xf639
    CALL H_LINE
; HL points to the row. PET_RECORD has already saved its source byte.
; The frozen viewer, printer and firmware escapes use CHAR_OUT.
Q_RECORD:
    LDA PR_ON
    MOV B,A
    LDA 0xf646
    ORA B
    MOV B,A
    LDA H_VIEW
    ORA B
    JNZ Q_ROM
    LDA VIDEO
    MOV B,A
    CALL H_PUT_ROW
    LXI H,Q_COUNT
    JMP Q_CHECK
Q_ROM:
    POP H
CELL_ROM:
    MOV A,C
    JMP CHAR_OUT

; A blocked UART must never prevent DVI delivery. Preserve input C.
TX_POLL:
    LHLD Q_COUNT
    MOV A,H
    ORA L
    RZ
Q_SERVICE:
    MOV A,L
    ORA A
    MOV A,H
    JZ TX_SERVICE
    ORA A
    CNZ TX_SERVICE
    JMP Q_PUMP
Q_CELL:
    CALL Q_APPEND
    JMP Q_MIRROR
; Append C at (head + count) mod 128 in FD80..FDFF. Q_FULL waits
; for one slot using the bounded raw writer and grants an ISR window.
Q_ADD:
    LXI H,Q_COUNT
Q_APPEND:                  ; DIRECT_CELL already points HL at Q_COUNT
    MOV A,M
    CPI Q_SIZE
    JZ Q_FULL
    INR M
    DCR L
    ADD M
    ORI 128
    MOV L,A
    MOV M,C
; Nonempty queue only. Send at most one byte, clobber A/flags and HL.
Q_PUMP:
    IN 0x82
    ANI 0x87
    XRI 0x80
    RNZ
    OUT 0x81
    CALL Q_GET
    OUT 0x80
    RET
; Head may wrap at 256. ORI maps both halves to the same 128 slots.
Q_GET:
    LXI H,Q_COUNT
    DCR M
    DCR L
    MOV A,M
    INR M
    ORI 128
    MOV L,A
    MOV A,M
    RET
Q_FULL:
    CALL Q_ONE
    JMP Q_ADD
Q_ONE:
    CALL Q_GET
    CALL H_RAW
    JMP H_SERVICE
; Synchronize before firmware output, readback and keyboard actions.
Q_DRAIN:
    PUSH PSW
    CALL RTS_POLL
    PUSH H
Q_LOOP:
    LDA Q_COUNT
    ORA A
    JZ Q_DONE
    CALL Q_ONE
    JMP Q_LOOP
Q_DONE:
    POP H
    POP PSW
    RET

ARROWS:
    .hex 43 44 41 42
BANNER_END:
    .text " ACTIVE   F8: EXIT TO MENU    "
    .hex 00
PET_BANNER:
    .text " ACTIVE 40x25  F8: EXIT  "
    .hex 00

; POP PSW restored Z from MATCH. Treat non-BASIC slots as blank,
; including direct POKEs that bypassed the BASIC key definitions.
RESTORE_KEYS:
    JNZ BLANK_KEYS
    LXI H,0xf80a
    LXI D,0xf789
    MVI B,128
    JMP COPY_BRIDGE
BLANK_KEYS:
    LXI H,0xf789
ZERO_128:
    MVI B,128
CLEAR_KEYS:
    XRA A
; Fill B bytes at HL with A. Returns HL just past the span and B zero.
FILL_BYTES:
    MOV M,A
    INX H
    DCR B
    JNZ FILL_BYTES
    RET
; Fill the visible prefixes of the 16-byte firmware label slots.
PREPARE_LABELS:
    CALL BLANK_KEYS
PET_WIDE_LABELS:
    LXI H,HISTORY_LABEL
    LXI D,0xf7c9
    MVI B,7
    CALL COPY_BRIDGE
    LXI H,MENU_LABEL
    LXI D,0xf7d9
    MVI B,4
    CALL COPY_BRIDGE
    LXI H,X_LABEL
    LXI D,0xf7e9
    MVI B,5
    CALL COPY_BRIDGE
    LXI H,EXIT_NAME
    LXI D,0xf7f9
    MVI B,9
    CALL COPY_BRIDGE
; Only touch the visible prefix of each key. History and the menu use
; the unused tails of the firmware label slots during a session.
UPDATE_PF:
    LXI H,PF_BLANK
    CALL IS_PET
    JZ PET_LABELS
    CPI 2
    JC COPY_PF
    LXI H,PF_NAMES
COPY_PF:
    LXI D,0xf789
    MVI C,4
PF_LOOP:
    MVI B,3
    CALL COPY_BRIDGE
    MOV A,E
    ADI 13
    MOV E,A
    DCR C
    JNZ PF_LOOP
    RET

REFRESH_MODE:
    CALL PICK_HIDDEN
    CNZ P_MODE
    LDA 0xf63d
    ORA A
    RZ
    JMP H_REFRESH
IS_PET:
    LDA MODE
    CPI 4
    RET
CURRENT_MODE:
    CALL IS_PET
    RZ
    CPI 2
    RC
    LDA LEGACY
    ADI 2
    RET
PF_NAMES:
    .text "PF1PF2PF3PF4"
PF_BLANK:
    .text "            "
MODE_NAMES:
    .WORD NAME_ANSI
    .WORD NAME_DUMB
    .WORD NAME_VT100
    .WORD NAME_VT52
    .WORD PET_LABEL
    .WORD MIX_LABEL
NAME_PET:
    .text "PETSCII"
    .hex 00
NAME_ANSI:
    .text "ANSI-BBS"
    .hex 00
NAME_DUMB:
    .text "DUMB"
    .hex 00
NAME_VT100:
    .text "VT100"
    .hex 00
NAME_VT52:
    .text "VT52"
    .hex 00
BAUD_TABLE:
    .text "75   110  300  600  1200 2400 4800 9600 19200Modem"

UTF_CLEAR:
    LXI H,DECODE_C
    JMP UTF_ARM
UTF_BROKEN:
    ; Reprocess an interrupted sequence's first non-continuation, even ESC.
    CALL UTF_CLEAR
    PUSH B
    CALL UTF_UNKNOWN
    POP B
    MOV A,C
    JMP DECODE
; UTF_NEED and UTF_MID are adjacent. Shift out the remaining leading
; ones of the prefix, then use the first zero to recognize the final byte.
UTF_MORE:
    MOV A,C
    SUI 128
    CPI 64
    JNC UTF_BROKEN
    MOV E,A
    LXI H,UTF_NEED
    MOV A,M
    ADD A
    MOV M,A
    JNC UTF_FINAL
    INX H
    MOV M,C
    RET
UTF_FINAL:
    CALL UTF_CLEAR
    MVI D,0
    ; The retained marker and payload end at 1Ch for C3,
    ; 28h for E2. Four-byte prefixes always end in 10h mod 32.
    CPI 0x1c
    LXI H,UTF_LATIN
    JZ UTF_TABLE
    CPI 0x28
    JNZ UTF_UNKNOWN
    LDA UTF_MID
    CPI 0x80
    JZ UTF_PUNCT
    SUI 0x94
    CPI 3
    JNC UTF_UNKNOWN
    RRC
    RRC
    ADD E
    ; U+250C..254B have one glyph per group of four. U+2500..250B
    ; and U+254C..254F alternate between horizontal and vertical pairs.
    SUI 80
    JC UTF_LIGHT
    CPI 33
    LXI H,UTF_BOX
    JC UTF_INDEX
    ; Reject the gap and everything beyond U+259F, then fold
    ; U+2596..259F onto one entry for medium shade.
    SUI 48
    CPI 32
    JNC UTF_UNKNOWN
    LXI H,UTF_BLOCK
    CPI 22
    JC UTF_INDEX
    MVI A,18
    JMP UTF_INDEX
UTF_PUNCT:
    MOV A,E
    SUI 16
    CPI 16
    JC UTF_HALF
UTF_UNKNOWN:
    MVI A,63
    JMP PRINT_GLYPH
UTF_LIGHT:
    ADI 68                   ; undo the bias of 80 and subtract 12
    CPI 64
    JC UTF_QUAD
    ANI 2
    ORI 16
; One table holds 16 groups of four lines, eight pairs of punctuation
; and two pairs of line segments. Double the pair index before /4.
UTF_HALF:
    ORI 32
    ADD A
UTF_QUAD:
    RRC
    RRC
    ANI 31
    LXI H,UTF_LINES
UTF_INDEX:
    MOV E,A
UTF_TABLE:
    DAD D
    MOV A,M
    JMP PRINT_GLYPH
UTF_LATIN:
    .hex 41 41 41 41 8e 8f 92 80 45 90 45 45 49 49 49 49
    .hex 3f a5 4f 4f 4f 4f 99 3f 3f 55 55 55 9a 59 3f e1
    .hex 85 a0 83 61 84 86 91 87 8a 82 88 89 8d a1 8c 8b
    .hex 3f a4 95 a2 93 6f 94 f6 3f 97 a3 96 81 79 3f 98
UTF_LINES:
    .hex da bf c0 d9 c3 c3 b4 b4 c2 c2 c1 c1 c5 c5 c5 c5
UTF_PAIRS:
    .hex 2d 2d 2d 3f 27 27 22 22 c4 b3
UTF_BOX:
    .hex cd ba d5 d6 c9 b8 b7 bb d4 d3 c8 be bd bc c6 c7
    .hex cc b5 b6 b9 d1 d2 cb cf d0 ca d8 d7 ce da bf d9 c0
UTF_BLOCK:
    .hex df dc dc dc dc dc db db db db db dd dd dd dd dd
    .hex de b0 b1 b2 df de

; Extended key and clipboard characters only. C holds the original
; keyboard byte. Neither file data nor terminal reports enter here.
OUT_HIGH:
    LDA ENC
    ORA A
    JZ OUT_CP
    CPI 3
    MOV A,C
    JNZ SEND_KEY
; A0..E0 are Latin-1 or escaped indices. E1..FF use the U+25xx page.
OUT_UTF:
    SUI 0xa0
    JC OUT_ICON
    ; Index 0..95. Subtracting 65 sets sign for A0..E0 only.
    ; BYTE_AT preserves sign (DAD changes just the carry).
    CPI 65
    LXI H,OUT_LOW
    CALL BYTE_AT
    MVI B,0xc0
    JM OUT_WEST
    MVI A,0xe2
    RST SEND
    MVI B,0x94
    MOV A,M
    JMP OUT_SHIFT
OUT_WEST:
    CPI 0xa0
    JC OUT_PAIR
OUT_SHIFT:
    RLC
    RLC
    ANI 3
    ORA B
    RST SEND
    MOV A,M
    ANI 63
    ORI 128
    JMP SEND_KEY
OUT_ICON:
    MOV A,C
    ADD A
OUT_PAIR:
    LXI H,OUT_SYMBOLS
    CALL BYTE_AT
    ; Suffix pairs, C0+ means literal, 80..BF implies E2 and
    ; bit 7 clear marks F0 9F with the high bit restored.
    CPI 0xc0
    JNC OUT_LAST
    ORA A
    MVI A,0xe2
    JM OUT_THREE
    MVI A,0xf0
    RST SEND
    MVI A,0x9f
OUT_THREE:
    RST SEND
    MOV A,M
    ORI 0x80
OUT_LAST:
    RST SEND
    INX H
OUT_SEND:
    MOV A,M
    JMP SEND_KEY

OUT_CP:
    ; A0..FF occupy the first 96 entries. The remaining supported
    ; symbols are in 88..91. All other low codes share the 8A fallback.
    LXI H,OUT_CP_TABLE
    MOV A,C
    SUI 0xa0
    JNC PET_SEND_MAP
    ADI 24
    CPI 10
    JC OUT_MATH
    MVI A,2
OUT_MATH:
    ADI 96
    JMP PET_SEND_MAP

; Only GRPH sends pi and the two available card suits. MIX starts
; at the common subset. E0..FF use the same table for both.
OUT_PET:
    SUI 0xe0
    LXI H,OUT_PET_DRAW
    JNC PET_SEND_MAP
    LDA SHIFT
    ORA A
    LXI H,OUT_PET_EXCEPT
    JZ OUT_SCAN
    LXI H,OUT_PET_COMMON
OUT_SCAN:
    MOV A,M
    INX H
    ORA A
    JZ OUT_SEND
    CMP C
    JZ OUT_SEND
    INX H
    JMP OUT_SCAN
OUT_PET_DRAW:
    .hex a0 be bc bb ac bf 3f 3f a2 a1 3f 3f 3f 3f 3f 3f
    .hex b0 60 ae b2 ab 7d ad bd b1 b3 7b a9 3f 3f 3f a6
OUT_CP_TABLE:
    .hex 3f 85 87 9c 3f e6 f8 3f 3f 3f 3f 3f ac 3f ab 3f
    .hex 9d 8e 99 9a 9b 3f 84 94 81 e1 3f 82 97 8a 3f 9f
    .hex 83 88 8c 93 96 3f 89 8b a0 a1 a2 a3 ad a4 3f 3f
    .hex 92 91 8f 86 3f 3f a5 90 3f 3f 3f 3f a8 3f 3f 3f
    .hex ff 3f 3f 3f 3f 3f 3f df dc dd de 3f 3f 3f 3f db
    .hex da c4 bf c2 c3 b3 c0 d9 c1 b4 c5 3f 3f 3f 3f b1
    ; 88..91 follow the A0..FF range. 8A is the fallback slot.
    .hex e3 fb 3f e4 f7 f1 3f 3f 3f ef
OUT_PET_EXCEPT:
    .hex 88 7e 9d 7a 9e 61
OUT_PET_COMMON:
    .hex 98 5e 9b 5f a3 5c 00 3f
OUT_LOW:
    .hex b4 e0 e7 a3 40 b5 b0 42 44 a7 ae a9 bc be bd b6
    .hex a5 c4 d6 dc a2 46 e4 f6 fc df 48 e9 f9 e8 a8 4a
    .hex e2 ea ee f4 fb 4c eb ef e1 ed f3 fa a1 f1 e3 f5
    .hex c6 e6 c5 e5 d8 f8 d1 c9 c1 cd d3 da bf d9 c8 c0
    .hex a0 98 9d 96 97 9a 9e 80 84 8c 90 9b 9c 99 9f 88
    .hex 0c 00 10 2c 1c 02 14 18 34 24 3c e4 e2 e5 e3 92
OUT_SYMBOLS:
    .hex 98 8e 13 ac 15 bb 8e 84 1a 97 1b a8 8c 82 06 83
    .hex cf 80 88 9a 89 a0 88 91 89 88 c2 b1 88 ab 97 80
    .hex 8d be 88 a9 86 95 2f 85 2f 88 99 82 99 80 84 85
    .hex 86 91 86 93 86 92 86 90 99 a7 99 a2 99 a1 99 a4
    .hex 80 98 96 bc 80 a0 cb 9c 84 a2 c6 92 cb 86
