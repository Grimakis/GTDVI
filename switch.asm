; GTDVI. US Model 100, 32K, Disk BASIC.
; CALL 63012 has already disabled interrupts and issued RST 0.
    JMP ENTRY
; CALL 63012 enters with interrupts disabled. The bridge enables them
; only in the system bank. Use the option bank restart slots directly
; for frequent leaf helpers, leaving 0003h and 0007h at FF.
; Short helpers fit after the vector returns. Each .org guards the next slot.
    .org 0x08
CRT_SEND:
    PUSH PSW
CRT_CTS_WAIT:
    CALL CRT_CTS
    JMP CRT_FLOW_SEND
    .org 0x10
CRT_RX_PENDING:
    PUSH H
    LXI H,0x6d6d
    JMP CRT_ROM_CALL
    .org 0x18
CRT_X_LESS:
    MOV A,L
    SUB E
    MOV A,H
    SBB D
    RET
CRT_PARAM_SATURATE:
    MVI M,255
    RET
    .org 0x20
CRT_X_EQUAL:
    MOV A,H
    CMP D
    RNZ
    MOV A,L
    CMP E
    RET
CRT_END_CLIPPED:
    CMP A
    RET
    .org 0x28
; Use the three remaining bytes of this slot for the LCD print entry.
CRT_X_PRINT:
    JMP CRT_X_PRINT_LOOP
CRT_UNWRAP:
    XRA A
    STA CRT_PENDING
    RET
    .org 0x30
CRT_LAST_ROW:
    LDA 0xf63d
    ADI CRT_ROWS
    RET
CRT_A_NONE:
CRT_W_EOF:
    XRA A
    RET
    .org 0x38
; Same read-only presence test as the US system ROM at 7685h.
; A floating bus reads FF. Do not reinitialize the PPI or consume data.
DVI_PRESENT:
    IN 0x82
    ANI 7
    RET
CRT_PET_UPPER:
    SUI 32
    RET
    .org 0x40
    .text "  GTDVI "
; Stable marker for MENU launchers, independent of the ROM release.
LAUNCH_ID:
    .text "GTDVIROM"
PLAIN_TOP:
    .hex f0 f5 c9
TITLE:
    .hex 0c
    .text "George's Terminal for DVI "
    .version
    .hex 0d 0a 00
; Use the nine bytes before the fixed CP437 table.
PET_LABEL:
    .text "PET GRPH"
    .hex 00
    .org 0x80
; 80..AF accented letters, currency, fractions and punctuation.
; B0..DF preserve connectivity for single, mixed and double lines.
; Light and dark shades use opposite polarities of the same texture.
; E0..FF math, Greek approximations and nonbreaking space.
CP437:
    .hex a2 b8 bb c0 b6 a1 61 a2  ; 80
    .hex c1 c6 bd c7 c2 69 b1 41  ; 88
    .hex d7 61 41 c3 b7 6f c4 bc  ; 90
    .hex 79 b2 b3 b4 a3 b0 50 bf  ; 98
    .hex c8 c9 ca cb cd 4e 61 6f  ; A0
    .hex 3f 3f 3f ae ac 21 3c 3e  ; A8
    .hex 8c ff 8c f5 f9 f9 f9 f2  ; B0
    .hex f2 f9 f5 f2 f7 f7 f7 f2  ; B8
    .hex f6 f8 f3 f4 f1 fa f4 f4  ; C0
    .hex f6 f0 f8 f3 f4 f1 fa f8  ; C8
    .hex f8 f3 f3 f6 f6 f0 f0 fa  ; D0
    .hex fa f7 f0 ef e8 e9 ea e7  ; D8
    .hex 61 b9 72 70 8b 73 a5 74  ; E0
    .hex 4f 4f 91 64 38 6f 45 6e  ; E8
    .hex 3d 8d 3e 3c 89 89 2f 8c  ; F0
    .hex a6 2e 2e 89 6e 32 85 20  ; F8
    .org 0x100
ENTRY:
    POP D
    ; Suppress automatic Disk BASIC bootstrap on subsequent warm resets.
    ; CALL 6CD6h deliberately clears this byte when BOOT authorizes a load.
    MVI A,255
    STA 0xfffc
    JMP START
SHOW_MENU:
    ; Avoid routing menu text through a disconnected CRT.
    RST DVI_PRESENT
    JZ MENU_TITLE
    LDA 0xf63c
    CPI 80
    JZ EXIT
MENU_TITLE:
    LXI H,TITLE
    CALL PRINT
    CALL DISK
    JZ DISK_MENU
    CALL PLAIN
    JNZ BLOCKED
    RST DVI_PRESENT
    JNZ NO_DVI
    LXI H,BOOT_TEXT
    JMP PRINT_OPTION
NO_DVI:
    LXI H,DVI_REQUIRED
    JMP PRINT_OPTION
DISK_MENU:
    RST DVI_PRESENT
    CZ OFFER_TERMINAL
    LXI H,DISK_TEXT
    JMP PRINT_OPTION
BLOCKED:
    LXI H,UNSUPPORTED
PRINT_OPTION:
    CALL PRINT
PROMPT:
    CALL OFFER_LAUNCHER
    JZ SKIP_OFFER
    LXI H,INSTALL_TEXT
    CALL PRINT
SKIP_OFFER:
    LXI H,EXIT_TEXT
    CALL PRINT
SWITCH_KEY:
    CALL READ
    CPI 0x54
    JZ START_TERMINAL
    CPI 0x44
    JZ BOOT
    CPI 0x4c
    JZ INSTALL_LAUNCHER
    CPI 0x55
    JZ UNLOAD
    CPI 0x51
    JNZ SWITCH_KEY
    JMP SWITCH_BACK
UNKNOWN:
    LXI H,UNSUPPORTED
PRINT_EXIT:
    CALL PRINT
    JMP EXIT
; Enter the same interpreter path as a direct line after keyboard input.
; Only replace the line buffer when abandoning the current CALL.
DIRECT:
    LXI D,0xf685
COPY_LINE:
    MOV A,M
    STAX D
    INX D
    INX H
    ORA A
    JNZ COPY_LINE
EXECUTE_LINE:
    LXI H,EXECUTE
    JMP RUN_RAM

; Stock US ROM has EI / RET at 0363h. Restore the standard bank there.
EXIT:
    LDA 0xff45
    ANI 0xfe
    JMP RETURN_BANK

MATCH_FIVE:
    MVI B,5
    JMP MATCH
MATCH_NAME:
    MVI B,8
; Z if the two buffers at HL and DE match for B bytes.
MATCH:
    LDAX D
    CMP M
    RNZ
MATCH_NEXT:
    INX H
    INX D
    DCR B
    JNZ MATCH
    RET

; A resident timer can block boot without affecting the plain BASIC
; file layout. Do not offer a directory change in an unknown layout.
OFFER_LAUNCHER:
    CALL PLAIN_LAYOUT
    JZ FIND_LAUNCHER
    CALL DISK
    JZ FIND_LAUNCHER
    XRA A
    RET
PLAIN_LAYOUT:
    LXI H,PLAIN_TOP
    LXI D,0xf5f4
    MVI B,3
    JMP MATCH
PLAIN:
    CALL PLAIN_LAYOUT
    RNZ
    LXI H,0xfada
    LXI D,0x7ff3
    MVI B,29
    CALL CHECK_WORDS
    RNZ
    LXI D,0x08db
    MVI B,19
    CALL CHECK_WORDS
    JMP CHECK_LAST
CHECK_WORDS:
    MOV A,M
    CMP E
    RNZ
    INX H
    MOV A,M
    CMP D
    RNZ
    INX H
    DCR B
    JNZ CHECK_WORDS
    RET
DISK:
    LXI H,DISK_TOP
    CALL CHECK_LAYOUT
    RNZ
    JMP CHECK_DISK_HOOKS
CHECK_LAYOUT:
    LXI D,0xf5f4
    CALL MATCH_FIVE
CHECK_LAST:
    RNZ
    LDA 0xf5ff
    CPI 0xc9
    RET
CHECK_DISK_HOOKS:
    LXI H,DISK_HOOKS
    LXI D,0xfada
    MVI B,96
    JMP MATCH

CONFIRM:
    CALL PRINT
    CALL READ
    CPI 0x59
    RET
READ:
    LXI H,GET
    CALL RUN_RAM
    MOV A,C
    ANI 0xdf
    RET
PRINT:
    MOV A,M
    ORA A
    RZ
    INX H
    PUSH H
    MOV C,A
    LXI H,PUT
    CALL RUN_RAM
    POP H
    JMP PRINT

; Keep the option bank selected for logic only. Put the small gate
; on the stack so the system vectors and F605 scratch area stay intact.
RUN_RAM:
    XCHG
    LXI H,0xffd0
    DAD SP
    SPHL
    XCHG
    MVI B,48
    CALL COPY_BRIDGE
    LXI H,0
    DAD SP
    PCHL
RELEASE:
    LXI H,48
    DAD SP
    SPHL
    RET

PUT:
    LDA 0xff45
    ANI 0xfe
    OUT 0xe8
    EI
    MOV A,C
    RST 4
    DI
    LDA 0xff45
    ORI 1
    OUT 0xe8
    JMP RELEASE
PUT_END:
GET:
    ; CHGET can block indefinitely. The timer ISR skips a zero count
    ; (1B59h). Reload the configured timeout after the key arrives.
    XRA A
    STA 0xf931
    LDA 0xff45
    ANI 0xfe
    OUT 0xe8
    EI
    CALL 0x12cb
    DI
    MOV C,A
    CALL 0x1bb1
    LDA 0xff45
    ORI 1
    OUT 0xe8
    JMP RELEASE
GET_END:
EXECUTE:
    LXI H,48
    DAD SP
    SPHL
    LXI H,0xffff
    SHLD 0xf67a
    LXI H,0xf684
    LDA 0xff45
    ANI 0xfe
    OUT 0xe8
    EI
    JMP 0x0523
EXECUTE_END:
; Keep the shared checks and boot paths below the fixed return gate.
CRT_LAYOUT:
    LXI H,DISK_TOP
    JMP CHECK_LAYOUT

COPY_NAME:
    MVI B,8
COPY_BRIDGE:
    MOV A,M
    STAX D
    INX D
    INX H
    DCR B
    JNZ COPY_BRIDGE
    RET

BOOT:
    RST DVI_PRESENT
    JNZ SHOW_MENU
    CALL PLAIN
    JNZ SWITCH_KEY
    LXI H,READY
    CALL CONFIRM
    JNZ EXIT
    RST DVI_PRESENT
    JNZ EXIT
    CALL PLAIN
    JNZ UNKNOWN
    LXI H,RESTART
    JMP DIRECT
UNLOAD:
    CALL DISK
    JNZ SWITCH_KEY
    LXI H,OFF_TEXT
    CALL CONFIRM
    JNZ EXIT
    CALL DISK
    JNZ UNKNOWN
    ; Copy the direct line, reset gate and shared RAM entry together.
    LXI H,REMOVE_DISK
    LXI D,LAUNCH_BASE
    MVI B,REMOVE_SIZE
    CALL COPY_BRIDGE
    LXI H,EXECUTE_REMOVE
    JMP RUN_RAM

DVI_REQUIRED:
    .text "DVI required for terminal"
    .hex 0d 0a 00
BOOT_TEXT:
    .text "D  Start Disk BASIC for terminal"
    .hex 0d 0a 00
; Pack short strings into the space before the fixed bank return gate.
EXIT_TEXT:
    .text "Q  Back    > "
    .hex 00
RESTART:
    .text "CLEAR256,MAXRAM:CALL27862"
    .hex 00
LAUNCH_MENU:
    .text "MENU"
    .hex 00
SERIAL_LABEL:
    .text "  "
    .hex 00
NEW_LINE:
    .hex 0d 0a 00
    .org 0x361
RETURN_BANK:
    OUT 0xe8


DISK_TEXT:
    .text "U  Unload Disk BASIC"
    .hex 0d 0a 00
INSTALL_TEXT:
    .text "L  Add GTDVI to MENU"
    .hex 0d 0a 00
READY:
    .hex 0d 0a
    .text "DVI ready? Restart clears variables."
    .hex 0d 0a
    .text "Y to restart > "
    .hex 00
UNSUPPORTED:
    .text "Start blocked: check hooks or HIMEM."
    .hex 0d 0a 00

OFF_TEXT:
    .hex 0d 0a
    .text "Unload Disk BASIC, clear variables? Y/N"
    .hex 00
EXECUTE_REMOVE:
    LXI H,48
    DAD SP
    SPHL
    LDA 0xff45
    ANI 0xfe
    OUT 0xe8
    EI
    JMP LAUNCH_REMOVE_RAM
EXECUTE_REMOVE_END:

; A resident launcher can start the switcher from a running BASIC
; line with its timer still installed. Return to MENU in this case
; instead of resuming that line after the ROM selection has changed.
; A direct BASIC CALL (FFFFh) still returns to the interpreter.
SWITCH_BACK:
    LDA 0xf5ff
    CPI 0xc9
    JZ EXIT
    LHLD 0xf67a
    INX H
    MOV A,H
    ORA L
    JZ EXIT
SWITCH_MENU:
    LXI H,LAUNCH_MENU
    JMP DIRECT
