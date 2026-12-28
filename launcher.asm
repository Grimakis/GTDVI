; MENU dispatches by directory type. Use a native machine-code file
; with a blank extension so the space-padded name appears as GTDVI.
; Z = name taken, NZ = DE holds a free entry or zero for directory full.
FIND_LAUNCHER:
    LXI H,0xf9ba
    LXI D,0
    MVI C,19
FIND_NEXT:
    MOV A,M
    CPI 128
    JC FIND_FREE
    PUSH D
    PUSH H
    INX H
    INX H
    INX H
    LXI D,LAUNCH_NAME
    MVI B,6
    CALL MATCH
    POP H
    POP D
    RZ
    JMP FIND_SKIP
FIND_FREE:
    MOV A,D
    ORA E
    JNZ FIND_SKIP
    MOV D,H
    MOV E,L
FIND_SKIP:
    PUSH D
    LDHI 11
    XCHG
    POP D
    DCR C
    JNZ FIND_NEXT
    MVI A,1
    ORA A
    RET
INSTALL_LAUNCHER:
    CALL OFFER_LAUNCHER
    JZ SWITCH_KEY
    MOV A,D
    ORA E
    JZ LAUNCH_FULL
    PUSH D
    ; Follow SAVEM at 2304h: insert at the end of the CO arena,
    ; preserve the DO boundary and publish the directory type last.
    LHLD 0xfbb0
    PUSH H
    LHLD 0xfbb2
    PUSH H
    LXI H,LAUNCH_INSERT
    CALL RUN_RAM
    POP D
    POP H
    SHLD 0xfbb0
    POP H
    MOV A,C
    ORA A
    JNZ LAUNCH_FULL
    PUSH H
    XCHG
    INX D
    SHLX
    INX D
    INX D
    PUSH H
    LXI H,LAUNCH_NAME
    CALL COPY_NAME
    POP D
    LXI H,LAUNCH_FILE
    ; COPY_BRIDGE counts down an 8-bit register, so zero copies 256.
    MVI B,0
    CALL COPY_BRIDGE
    MVI B,LAUNCH_TAIL
    CALL COPY_BRIDGE
    POP H
    MVI M,0xa0
    JMP SWITCH_MENU
LAUNCH_FULL:
    LXI H,LAUNCH_ERROR
    JMP PRINT_EXIT
; Stay DI through the entire insertion and directory update. The shared
; release gate changes carry, so pass the ROM allocation result in C.
LAUNCH_INSERT:
    LDA 0xff45
    ANI 0xfe
    OUT 0xe8
    LHLD 0xfbb2
    LXI B,LAUNCH_LENGTH
    CALL 0x6b6d
    SBB A
    MOV C,A
    LDA 0xff45
    ORI 1
    OUT 0xe8
    JMP RELEASE
LAUNCH_INSERT_END:
LAUNCH_ERROR:
    .hex 0d 0a
    .text "Directory or RAM full."
    .hex 0d 0a 00
LAUNCH_NAME:
    .text "GTDVI   "
LAUNCH_FILE:
    .WORD LAUNCH_BASE
    .WORD LAUNCH_SIZE
    .WORD LAUNCH_CODE_RAM
; US BASIC direct line at F680h, as emitted by the tokenizer at 0646h.
; WIDTH40:SCREEN0,0:CALL63203:CLEAR256,MAXRAM:MENU
LAUNCH_DATA:
REMOVE_DISK:
    .hex 3a 90 34 30 3a be 30 2c 30
LAUNCH_OFFLINE:
    .hex 3a b9
    .text "63203"
    .hex 3a a7
    .text "256,"
    .hex b7 52 41 4d 3a ba 00 00 00
; RAM equivalent of DISK. MATCH advances DE on success,
; so the five layout bytes and all 48 hook words must be contiguous.
LAUNCH_DISK:
    LDA 0xf5ff
    CPI 0xc9
    RNZ
    LXI H,0xf5f4
    LXI D,LAUNCH_TOP_RAM
    MVI B,5
    CALL LAUNCH_MATCH_RAM
    RNZ
    LXI H,0xfada
    MVI B,96
LAUNCH_MATCH:
    LDAX D
    CMP M
    RNZ
    INX H
    INX D
    DCR B
    JNZ LAUNCH_MATCH_RAM
    RET
LAUNCH_MARKER:
    .text "GTDVIROM"
LAUNCH_CONFIRM:
    .hex 0d 0a
    .text "Clear vars? Y/N"
    .hex 00
LAUNCH_PLAIN:
    .text "Pick ROM"
    .hex 00
; Same single-byte commit as TEXT. Before the STA, warm reset runs
; Disk BASIC at E6E8h. Afterwards F5F6h jumps to F6E8h, completing
; hook restoration even on repeated resets. Retire the jump last.
LAUNCH_ARM:
    MVI A,0xf6
    STA 0xf5f8
LAUNCH_COMMIT:
    CALL 0x7ec6
    LXI H,0xf5f0
    SHLD 0xf5f4
    MVI A,0xc9
    STA 0xf5f6
    RET
; MENU loads at F680h but starts here. Only a compatible option ROM
; may run. Restore MENU's empty key definitions before handing off.
LAUNCH_CODE:
    DI
    LDA 0xff45
    MOV C,A
    ORI 1
    OUT 0xe8
    LXI H,LAUNCH_ID
    LXI D,LAUNCH_MARKER_RAM
    MVI B,8
    CALL LAUNCH_MATCH_RAM
    MOV A,C
    OUT 0xe8
    JNZ LAUNCH_FAIL_RAM
    CALL 0x5a79
    MVI H,0
    JMP 0xf624
; No card commands. Ignore function-key strings and suppress LABEL
; while using MENU's temporary label table. MENU rebuilds it on exit.
LAUNCH_FAIL:
    MVI A,64
    STA 0xf650
    XRA A
    STA 0xfaad
    EI
    LXI H,LAUNCH_TITLE_RAM
    CALL 0x5a58
    CALL LAUNCH_DISK_RAM
    JZ LAUNCH_OFFER_RAM
    LDA 0xf5f6
    CPI 0xc9
    LXI H,LAUNCH_BLOCK_RAM
    JNZ LAUNCH_ASK_RAM
    LXI H,LAUNCH_PLAIN_RAM
LAUNCH_ASK:
    CALL 0x5a58
    JMP 0x5d64
LAUNCH_OFFER:
    LXI H,LAUNCH_OPTIONS_RAM
    CALL LAUNCH_ASK_RAM
    CPI 0x55
    RNZ
    LXI H,LAUNCH_CONFIRM_RAM
    CALL LAUNCH_ASK_RAM
    CPI 0x59
    RNZ
    DI
    CALL LAUNCH_DISK_RAM
    EI
    RNZ
; The ROM switcher and MENU recovery both enter here in the system bank.
; At 054Fh BASIC expects HL on the colon before the first statement and
; carry clear. Like DVI_PRESENT, sample the port without touching the PPI.
; WIDTH and SCREEN would raise ?IO Error with the DVI disconnected.
LAUNCH_REMOVE:
    LXI H,0xffff
    SHLD 0xf67a
    LXI H,LAUNCH_BASE
    IN 0x82
    ANI 7
    JZ 0x054f
    LXI H,LAUNCH_OFFLINE_RAM
    JMP 0x054f
LAUNCH_TITLE:
    .text "No GTDVI ROM"
    .hex 0d 0a 00
LAUNCH_BLOCK:
    .text "Blocked"
    .hex 00 00    ; keep LAUNCH_OPTIONS at F789h
LAUNCH_OPTIONS:
    .text "U Unload Disk BASIC "
    .text "Q Back"
    .hex 00
LAUNCH_TOP:
DISK_TOP:
    .hex 97 e3 c3 e8 e6
DISK_HOOKS:
    .hex 87 e4 b3 e4 1c e7 f3 7f 5b e5 9f e6 96 e9 de e4
    .hex f3 7f e2 e4 d6 e4 f3 7f f3 7f f3 7f d1 e4 cd e4
    .hex da e4 fc e4 bb eb 00 e5 f3 7f f3 7f f3 7f ba e4
    .hex f3 7f f3 7f f3 7f f3 7f f3 7f 10 e5 ff e5 76 e6
    .hex 5c e6 db 08 66 e6 db 08 db 08 db 08 db 08 ed f2
    .hex c7 f2 e6 e4 f4 e4 f8 e4 ea e4 ef e4 84 f3 d3 f3
LAUNCH_END:
