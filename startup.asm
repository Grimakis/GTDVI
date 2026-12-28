START_TERMINAL:
    RST DVI_PRESENT
    JNZ SHOW_MENU
    CALL DISK
    JNZ SWITCH_KEY
    ; Leave 256 bytes below E000h for the ordinary stack.
    LHLD 0xfbb6
    LXI D,DIRECT_LIMIT
    RST CRT_X_LESS
    JNC NO_SESSION_SPACE
    LXI H,START_COMMAND
    JMP DIRECT
START_COMMAND:
    .text "SCREEN1,1:WIDTH80:CALL63012,0,42246"
    .hex 00
NO_SESSION_SPACE:
    LXI H,LOW_MEMORY
    JMP PRINT_EXIT
DIRECT_SESSION:
    RST DVI_PRESENT
    JNZ EXIT
    CALL DISK
    JNZ UNKNOWN
    LDA 0xf63c
    CPI 80
    JNZ EXIT
    LHLD 0xfb9d
    LXI D,DIRECT_TOP
    RST CRT_X_LESS
    JC UNKNOWN
    LHLD 0xfbb6
    LXI D,DIRECT_LIMIT
    RST CRT_X_LESS
    JNC UNKNOWN
    CALL READ_CONFIG
    LXI H,CFG_STAT
    LXI D,0xf65b
    CALL COPY_FIVE
    ; Save the preferred flow. The stock parser accepts only D/E.
    ; D and H have bit zero clear, E has it set.
    DCX D
    LDAX D
    STA CRT_FLOW
    ANI 1
    ORI 68
    STAX D
    ; Abandon the direct command. Keep the stack separate from ALTLCD.
    LXI H,DIRECT_TOP
    SPHL
    LXI H,CRT_BRIDGE
    LXI D,CRT_BASE
    MVI B,CRT_SIZE
    CALL COPY_BRIDGE
    LDA CFG_MODE
    CALL SPLIT_MODE
START_PROFILE:
    STA CRT_MODE
    MOV A,B
    STA CRT_G1
    ; STAT has already passed the RS-232 validator. Carry selects
    ; the serial path of the US ROM parser, avoiding modem setup.
    CALL START_STAT
    MVI A,64
    STA 0xf650
    LXI H,0
    SHLD 0xfac2
    MVI A,255
    STA 0xfaad
    CALL CRT_ENTER
    ; Resume normal auto-off on every terminal exit, including DVI loss.
    LDA 0xf657
    STA 0xf931
    LXI H,0
    SHLD 0xfac2
    MOV A,L
    STA 0xf650
    ; Return through serial shutdown, modem cleanup and stock MENU.
    ; MENU reinitializes its stack. No pointer to our gate survives.
    LXI H,0x5797
    PUSH H
    LXI H,0x52bb
    PUSH H
    LXI H,0x6ecb
    PUSH H
    JMP EXIT
; Only PET MIX (5) maps to profile 4 with the alternate case bit.
SPLIT_MODE:
    MVI B,0
    CPI 5
    RNZ
    DCR A
    INR B
    RET
START_STAT:
    LXI H,0xf65b
    PUSH H
    LXI H,0x17e6
    STC
    JMP CRT_ROM_CALL

READ_CONFIG:
    LXI H,CONFIG_DEFAULTS
    LXI D,CFG_MODE
    CALL COPY_NAME
    LXI H,0xf9ba
    MVI C,19
CONFIG_SLOT:
    MOV A,M
    CPI 192
    JNZ CONFIG_NEXT
    PUSH H
    INX H
    INX H
    INX H
    LXI D,CRT_BOOK_FILE
    CALL MATCH_NAME
    POP H
    JZ CONFIG_FILE
CONFIG_NEXT:
    LDHI 11
    XCHG
    DCR C
    JNZ CONFIG_SLOT
    RET
CONFIG_FILE:
    LDHI 1
    LHLX
    XCHG
    LHLD 0xfbae
    XCHG
    RST CRT_X_LESS
    RC
    ; Require the same quoted, printable 0..8 byte prefix as Dial.
    PUSH H
    CALL CONFIG_LINE
    POP H
    RC
    CALL CONFIG_PREFIX
    RNZ
    MVI C,2
CONFIG_OPTION:
    MOV A,M
    CPI 26
    RZ
    INX H
    CPI 13
    JNZ CONFIG_START
    CALL CONFIG_BOUND
    RNC
    MOV A,M
    CPI 10
    JNZ CONFIG_START
CONFIG_LF:
    INX H
CONFIG_START:
    PUSH H
    CALL CONFIG_LINE
    POP D
    RC
    PUSH H
    PUSH B
    XCHG
    CALL CONFIG_KEY
    POP B
    POP D
    ORA A
    RZ
    PUSH B
    PUSH D
    CPI 2
    JZ CONFIG_STAT
    CALL CONFIG_PROFILE
    JMP CONFIG_MORE
CONFIG_STAT:
    CALL CONFIG_SERIAL
CONFIG_MORE:
    POP H
    POP B
    DCR C
    JNZ CONFIG_OPTION
    RET

; B printable bytes at HL. Z on success, DE points into the quotes,
; C is the prefix length, HL is just past the closing quote.
CONFIG_PREFIX:
    MOV A,B
    SUI 9
    CPI 9
    JC PREFIX_LENGTH
    ORA A
    RET
PREFIX_LENGTH:
    MOV C,A
    LXI D,CRT_BOOK_HEADER
    CALL MATCH_NAME
    RNZ
    PUSH H
    MOV B,C
    INR B
PREFIX_NEXT:
    MOV A,M
    INX H
    CPI 34
    JZ PREFIX_QUOTE
    DCR B
    JNZ PREFIX_NEXT
    POP D
    INR B
    RET
PREFIX_QUOTE:
    POP D
    DCR B
    RET

CONFIG_BOUND:
    XCHG
    LHLD 0xfbb0
    XCHG
    RST CRT_X_LESS
    RET
; Carry on invalid or unterminated header. B = length excluding CR/LF.
CONFIG_LINE:
    CALL CONFIG_BOUND
    MVI B,0
CONFIG_BYTE:
    RST CRT_X_LESS
    JNC CONFIG_BAD
    MOV A,M
    CPI 32
    JC LINE_END
    CPI 127
    JNC CONFIG_BAD
    INX H
    INR B
    MOV A,B
    CPI 18
    JC CONFIG_BYTE
CONFIG_BAD:
    STC
    RET

; Z and no carry for a terminator. Other control bytes are invalid.
LINE_END:
    CPI 26
    RZ
    CPI 13
    RZ
    CPI 10
    RZ
    STC
    RET

; First two settings after PREFIX, in either order. A comma always
; makes a record, even in a host name that starts with TERM= or STAT=.
CONFIG_KEY:
    MOV A,B
    CPI 5
    JC CONFIG_NONE
    PUSH H
    PUSH B
CONFIG_COMMA:
    MOV A,M
    CPI 44
    JZ CONFIG_RECORD
    INX H
    DCR B
    JNZ CONFIG_COMMA
    POP B
    POP H
    PUSH H
    LXI D,TERM_KEY
    CALL MATCH_FIVE
    POP D
    MVI A,1
    RZ
    XCHG
    LXI D,STAT_KEY
    CALL MATCH_FIVE
    MVI A,2
    RZ
    XRA A
    RET
CONFIG_RECORD:
    POP B
    POP H
CONFIG_NONE:
    XRA A
    RET

CONFIG_PROFILE:
    XCHG
    CALL CRT_PROFILE
    RNC
    MOV D,A
    MOV A,B
    CPI 6                   ; TERM= plus exactly one mode digit
    RNZ
    MOV A,D
    STA CFG_MODE
    MOV A,C
    STA CFG_ENC
    RET

; Validate all five bytes before publishing any of them. RS-232 only.
CONFIG_SERIAL:
    MOV A,B
    CPI 10
    RNZ
    MOV A,M
    SUI 49
    CPI 9
    RNC
    INX H
    MOV A,M
    SUI 54
    CPI 3
    RNC
    INX H
    MOV A,M
    CPI 69
    JZ CONFIG_PARITY
    ANI 254                 ; N/O differ only in bit zero
    CPI 78
    RNZ
CONFIG_PARITY:
    INX H
    MOV A,M
    SUI 49
    CPI 2
    RNC
    INX H
    MOV A,M
    CPI 72
    JZ CONFIG_FLOW
    SUI 68
    CPI 2
    RNC
CONFIG_FLOW:
    LXI D,0xfffc
    DAD D
    LXI D,CFG_STAT
COPY_FIVE:
    MVI B,5
    JMP COPY_BRIDGE

CONFIG_DEFAULTS:
    .hex 01
    .text "68N1D"
    .hex 00 01
TERM_KEY:
    .text "TERM="
STAT_KEY:
    .text "STAT="
