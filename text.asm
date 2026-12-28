; Native TEXT edits the real RAM file. Keep the DVI screen in place.
T_OPTION:
    .hex 0d 0a
    .lcd "F4 Edit      F8 ends TEXT edit"
    .hex 00
T_ALLOWED:
    LDA XTYPE
    ORA A
    RET
T_CHOOSE:
    CALL T_ALLOWED
    JNZ M_PICK
    MVI A,4
    STA M_ACTION
    JMP M_START

; M_SOURCE has checked the directory type, start and Ctrl-Z boundary.
; XSTART is the private stack ceiling. Keep room above it for the RAM
; return gate and snapshots, below it for TEXT calls and the edit gap.
T_EDIT:
    CALL T_ALLOWED
    JNZ X_BAD_NAME
    CALL T_CHECK
    ; Warm reset calls F5F6 before MENU scans the file arena. CRT_LAYOUT
    ; requires JMP E6E8. Align recovery to xxE8 so one byte arms it.
    CALL E_CHECK
    ; Older downloads can directly precede a CO file. Avoid the
    ; zero scan at 6383h even if the next file is another DO.
    CALL X_CLIP
    JNC X_BAD_NAME
    LHLD XEND
    INX H
    RST X_LESS
    JNC T_UNSAFE
    MOV A,M
    ORA A
    JZ T_UNSAFE
    LHLD XSP
    JMP T_NO_COPY
T_UNSAFE:
    LXI H,T_BOUNDARY
    JMP M_RESULT
T_BOUNDARY:
    .hex 0d 0a
    .msg "Unsafe TEXT boundary"
    .hex 00

T_REGION:
    ; Only disk edits borrow resident file space and need rollback.
    SHLD XNUM
    MOV B,H
    MOV C,L
    LHLD 0xfbb6
    DSUB
    JC X_MEMORY
    MOV A,H
    ORA L
    JZ X_MEMORY
    SHLD T_LENGTH
    MOV B,H
    MOV C,L
    LHLD XSP
    DSUB
    JC X_MEMORY
T_NO_COPY:
    LXI D,T_RESERVE
    DAD D
    JNC X_MEMORY
    MOV A,L
    CPI 232
    JNC T_ALIGN
    DCR H
T_ALIGN:
    MVI L,232
    SHLD XSTART
    SHLD W_LIMIT
    LXI D,65024
    DAD D
    XCHG
    LHLD 0xfbb6
    CALL W_DEVICE
    JC T_SPACE
    LHLD XEND
T_SPACE:
    RST X_LESS
    JNC X_MEMORY
    CALL B_DRAIN
    LHLD XSTART
    XCHG
    LXI H,T_RAM_RESET
    MVI B,T_OFFSET_END
    CALL COPY_BRIDGE
    XRA A
    CALL T_CONTEXT
    CALL W_DEVICE
    JNC T_DISK_SAVE
    ; Keep the reset entry's PUSH of E6E8h. For resident files
    ; replace the disk restore with its hook cleanup and RET.
    LHLD XSTART
    LDHI T_OFFSET_ROLLBACK
    LXI H,T_RAM_HOOK
    MVI B,T_HOOK_SIZE
    CALL COPY_BRIDGE
    JMP T_ARM
T_DISK_SAVE:
    LHLD XSTART
    LXI D,T_IMAGE
    DAD D
    XCHG
    LXI H,0xf999
    MVI B,243
    CALL COPY_BRIDGE
    LXI H,0xfbae
    MVI B,10
    CALL COPY_BRIDGE
    LHLD T_LENGTH
    MOV B,H
    MOV C,L
    LHLD XNUM
T_BACKUP:
    MOV A,M
    STAX D
    INX H
    INX D
    DCX B
    MOV A,B
    ORA C
    JNZ T_BACKUP
T_ARM:
    LHLD 0xfade
    SHLD T_GET
    LHLD XSTART
    MOV A,H
    STA 0xf5f8
    CALL W_DEVICE
    JNC E_STAGE
T_READY:
    XRA A
    STA 0xf638
    STA 0xf63d
    STA 0xf648
    STA 0xf651
    STA 0xfac7
    STA 0xf62d
    LXI H,65535
    SHLD 0xf62e
    LXI H,0x0101
    SHLD 0xf639
    LXI H,0x2808
    SHLD 0xf63b
    MVI A,14
    STA 0xf676
    LXI H,0
    SHLD 0xf6e7
    LHLD XSTART
    LDHI T_OFFSET_KEY
    XCHG
    SHLD 0xfade
    XCHG
    LDHI T_OFFSET_RETURN
    XCHG
    SHLD XPREV
    CALL T_CALL
    CALL W_DEVICE
    JNC ED_RETURN
    ; Rebuild file addresses as MENU does after native TEXT.
    LXI H,0x2146
    CALL T_CALL_ROM
T_COMMIT:
    MVI A,1
    CALL T_CONTEXT
    ; Disarm only after the keyboard hook has been restored.
    MVI A,230
    STA 0xf5f8
    ; Disk BASIC hid the CRT cursor on the first LCD character.
    LDA H_VISIBLE
    CALL REAL_ESCAPE
    CALL P_START
    CALL W_DEVICE
    JNC E_DIALOG
    JMP B_SCAN
T_ROLLBACK:
    LHLD XSTART
    LDHI T_OFFSET_ROLLBACK
    XCHG
T_CALL_ROM:
    PUSH H
    JMP ROM_CALL
T_CALL:
    PUSH H
    LHLD XSTART
    LDHI T_OFFSET_ENTRY
    XCHG
    JMP ROM_CALL
; These instructions execute in RAM with the system ROM visible.
; TEXT resets SP from FB9Dh on every command, including F8.
; F5F6 executes in the system bank with the warm-reset stack. Restore
; from immutable bytes, even if a second reset interrupts this copy.
; 6BDBh copies BC bytes from HL to DE, leaving HL at the next range.
T_RAM_RESET:
    LXI H,0xe6e8
    PUSH H
T_RAM_ROLLBACK:
    LHLD XSTART
    LXI D,T_IMAGE
    DAD D
    LXI D,0xf999
    LXI B,243
    CALL 0x6bdb
    LXI D,0xfbae
    LXI B,10
    CALL 0x6bdb
    PUSH H
    LHLD T_LENGTH
    MOV B,H
    MOV C,L
    LHLD XNUM
    XCHG
    POP H
    CALL 0x6bdb
T_RAM_HOOK:
    LHLD T_GET
    SHLD 0xfade
    MVI A,230
    STA 0xf5f8
    RET
T_RAM_ENTRY:
    LXI H,0
    DAD SP
    SHLD XNEXT
    LHLD W_LIMIT
    SPHL
    SHLD 0xfb9d
    LHLD XPTR
    PUSH H
    LHLD XPREV
    MVI A,1
    JMP 0x5f71
T_RAM_RETURN:
    DI
    LHLD XNEXT
    SPHL
    RET
; CHGET normally tests the DVI route here. TEXT owns the LCD only.
; Filter Load/Save including Ctrl-V/Ctrl-G, and relabel the exit key.
T_RAM_KEY:
    POP H
    LXI H,0x2020
    SHLD 0xf799
    SHLD 0xf79b
    SHLD 0xf7a9
    SHLD 0xf7ab
    LXI H,0x6142
    SHLD 0xf7f9
    LXI H,0x6b63
    SHLD 0xf7fb
    ; Suspend auto-off during TEXT's blocking CHGET, as in GET.
    XRA A
    STA 0xf931
    CALL 0x12d6
    PUSH PSW
    CALL 0x1bb1
    POP PSW
    RC
    XRI 7
    RZ
    XRI 17
    RZ
    XRI 22
    RET
T_RAM_END:

; Save and restore only the ranges borrowed by the editor. Leave
; interrupts, clocks and serial ring contents alone.
T_CONTEXT:
    STA D_CMD
    LHLD XSTART
    LXI D,T_SNAPSHOT
    DAD D
    XCHG
    LXI H,T_RANGES
T_RANGE:
    MOV B,M
    MOV A,B
    ORA A
    RZ
    INX H
    MOV C,M
    INX H
    MOV A,M
    INX H
    PUSH H
    MOV H,A
    MOV L,C
    LDA D_CMD
    ORA A
    JZ T_SAVE
    XCHG
    CALL COPY_BRIDGE
    XCHG
    JMP T_NEXT
T_SAVE:
    CALL COPY_BRIDGE
T_NEXT:
    POP H
    JMP T_RANGE
T_RANGES:
    ; Count, little-endian address. Key expansion, display and editor
    ; scratch, PF labels, then the editor variables and stack limits.
    .hex 04 2c f6 23 38 f6 69 76 f6
    .hex aa df f6 81 89 f7 99 8a f8
    .hex 01 ad fa 0b c0 fa 02 de fa
    .hex 57 44 fb 02 9d fb 00
T_RANGES_END:

; Do not replace a document that overlaps a different RAM file.
; Require a clean start and an exact match to the next boundary.
T_CHECK:
    LHLD 0xfbb6
    XCHG
    LHLD 0xfbb0
    RST X_LESS
    JC T_ORDER
    RST X_EQUAL
    JNZ X_BAD_NAME
T_ORDER:
    SHLD T_END
    CALL W_DO_START
    RST X_EQUAL
    JZ T_SLOTS
    DCX H
    MOV A,M
    CPI 26
    JNZ X_BAD_NAME
T_SLOTS:
    LXI H,0xf999
    MVI B,22
T_SLOT:
    MOV A,M
    ANI 0x90
    CPI 128
    JNZ T_SKIP
    PUSH H
    XCHG
    LHLD XSLOT
    RST X_EQUAL
    JZ T_POP
    INX D
    LHLX
    XCHG
    LHLD XPTR
    RST X_EQUAL
    JZ X_BAD_NAME
    RST X_LESS
    JNC T_POP
    LHLD T_END
    RST X_LESS
    JC T_POP
    XCHG
    SHLD T_END
T_POP:
    POP H
T_SKIP:
    LDHI 11
    XCHG
    DCR B
    JNZ T_SLOT
    MOV A,M
    CPI 255
    JNZ X_BAD_NAME
    LHLD XEND
    INX H
    XCHG
    LHLD T_END
    RST X_EQUAL
    JNZ X_BAD_NAME
    RET

; The private free-chain walk and ownership checks from Delete completed.
E_OPEN:
    CALL E_CHECK
    CALL D_RESTORE_FAT
    CALL E_BUFFER
    XCHG
    LHLD XSP
    LXI B,2560
    DSUB
    RST X_LESS
    JC X_MEMORY
    XCHG
    SHLD M_PTR
    CALL E_READ
    SHLD D_LENGTH
    JMP E_LOADED
E_CHECK:
    CALL CRT_LAYOUT
    JNZ X_BAD_NAME
    LDA 0xf651
    ORA A
    JNZ X_BAD_NAME
    RET
; Compute the same CRC again before replacing a document. The FAT
; and directory alone cannot distinguish two otherwise similar disks.
E_READ:
    LXI H,0
    SHLD XPREV
    CALL D_LOAD
E_SPAN:
    CALL W_SOURCE
    JZ E_CRC
E_BYTE:
    MOV A,M
    ORA A
    JZ X_INVALID
    MOV B,A
    INX H
    SHLD XPTR
    PUSH D
    LHLD XPREV
    CALL X_UPDATE
    SHLD XPREV
    POP D
    LDA M_ACTION
    CPI 6
    JZ E_NEXT
    LHLD M_PTR
    MOV M,B
    INX H
    SHLD M_PTR
    LHLD XSP
    MOV A,H
    SUI 10
    LXI H,M_PTR
    INX H
    CMP M
    JC X_MEMORY
E_NEXT:
    LHLD XPTR
    RST X_EQUAL
    JNZ E_BYTE
    JMP E_SPAN
E_CRC:
    LHLD XPREV
    RET
E_NEW:
    LDA B_SOURCE
    CPI 2
    JC B_KEYS
    LHLD XSP
    SPHL
    CALL B_CLEAN
    XRA A
    STA B_AUTO
    CALL B_SET_DEVICE
    STA M_DEST
    MVI A,M_LOCAL
    STA W_PROTO
    STA B_DEFAULT
    MVI A,4
    STA M_ACTION
    CALL E_EMPTY_NAME
    CALL E_CHECK
    LHLD 0xfbb6
    LXI D,4096
    DAD D
    JC X_MEMORY
    XCHG
    LHLD XSP
    RST X_LESS
    JC X_MEMORY
    LHLD 0xfbb6
    INR H
    MOV A,H
    STA D_PAGE
    CALL E_BUFFER
    SHLD M_PTR
E_LOADED:
    LHLD M_PTR
    MVI M,26
    INX H
    MVI M,26
    INX H
    SHLD XEND
    CALL E_BUFFER
    SHLD XPTR
    LHLD 0xfac0
    JMP T_REGION

; Stock TEXT rebuilds the directory from FAC0 during clipboard operations.
; Never change FAC0 (warm start checks it). Once recovery is armed, put
; a temporary empty BASIC program, document and clipboard at that origin.
; Reserve the displacement below TEXT's stack so moving the result back
; up cannot reach the reset gate, even after a Memory full message.
E_STAGE:
    LHLD XNUM
    MVI M,0
    INX H
    SHLD 0xf99a
    MVI M,0
    INX H
    MVI M,0
    INX H
    SHLD 0xfbae
    SHLD 0xf9bb
    MVI A,192
    STA 0xf9ba
    MVI A,255
    STA 0xf9c5
    MOV B,H
    MOV C,L
    LHLD XPTR
    DSUB
    SHLD XSLOT
    MOV B,H
    MOV C,L
    LHLD XSTART
    DSUB
    SHLD W_LIMIT
    CALL W_DO_START
E_MOVE:
    MOV A,M
    STAX D
    INX H
    INX D
    CPI 26
    JNZ E_MOVE
    XCHG
    SHLD 0xf9a5
    MVI M,26
    INX H
    SHLD 0xfbb0
    MVI M,26
    INX H
    SHLD 0xfbb2
    SHLD 0xfbb4
    SHLD 0xfbb6
    LHLD 0xfbae
    SHLD XPTR
    JMP T_READY
ED_RETURN:
    LHLD XSLOT
    XCHG
    LHLD 0xfbb0
    DAD D
    SHLD XEND
    XCHG
    LHLD 0xfbae
    MOV B,H
    MOV C,L
    LHLD 0xfbb0
    PUSH H
    DSUB
    MOV B,H
    MOV C,L
    POP H
    DCX D
    DCX H
    ; Copy backwards through the last byte of the clipboard.
ED_LOOP_BACK:
    MOV A,M
    STAX D
    DCX H
    DCX D
    DCX B
    MOV A,B
    ORA C
    JNZ ED_LOOP_BACK
    CALL T_ROLLBACK
    JMP T_COMMIT
E_DIALOG:
    CALL B_REDRAW
    LXI H,E_TITLE
    RST X_PRINT
    CALL B_PREFIX
    LDA XNAME
    CPI 32
    LXI H,XNAME
    CNZ B_NAME
    CALL P_ROW8
    LXI H,E_FOOT
    RST X_PRINT
    CALL M_DEFAULT_NAME
    JMP M_NEW
E_PREFILL:
    MOV A,M
    CPI 32
    JZ M_TYPE
    CALL X_OUT
    INX H
    INR B
    MOV A,B
    CPI 6
    JC E_PREFILL
    JMP M_TYPE
E_DISCARD:
    LXI H,E_DROP
    CALL E_CONFIRM
    JC E_DIALOG
    JMP B_SCAN
E_CONFIRM:
    PUSH H
    CALL B_BEGIN
    POP H
    RST X_PRINT
    LXI H,M_CONFIRM_KEYS
    RST X_PRINT
M_ASK:
    CALL B_WAIT
    CALL CONFIRM_KEY
    RC
    JNZ M_ASK
    RET
E_STORE:
    LXI H,XNAME
    LXI D,M_NAME
    CALL MATCH_NAME
    JNZ E_CREATE
    LXI H,E_REPLACE
    CALL E_CONFIRM
    JC E_DIALOG
    CALL E_PREP
    JMP D_OPEN
E_REOPEN:
    LDA D_CLUSTER
    STA XTRY
    CALL D_RESTORE_FAT
    CALL E_READ
    XCHG
    LHLD D_LENGTH
    RST X_EQUAL
    JNZ D_UNSAFE
    CALL D_RESTORE_FAT
    MVI A,255
    STA D_CLUSTER
    CALL E_CLEAR
    CALL D_BUFFER
    SHLD XEND
    JMP ED_WRITE
E_CREATE:
    CALL E_PREP
    MVI A,5
    STA M_ACTION
    JMP M_TARGET
E_PREP:
    LHLD XEND
    SHLD M_END
    MVI A,6
    STA M_ACTION
    LHLD XSP
    SHLD W_LIMIT
    CALL B_BEGIN
    LXI H,M_WORK
    RST X_PRINT
    RET
E_CLEAR:
    XRA A
    STA D_INDEX
    STA D_STATE
    STA D_KIND
    RET
E_BUFFER:
    CALL D_SCRATCH
    INR H
    RET
ED_WRITE:
    CALL E_BUFFER
ED_LOOP:
    XCHG
    LHLD M_END
    RST X_LESS
    JC X_INVALID
    RST X_EQUAL
    JZ X_INVALID
    XCHG
    MOV A,M
    CPI 26
    JZ D_FINISH
    CALL S_BYTE
    INX H
    JMP ED_LOOP
; Publish the new chain before switching the directory and only then
; release the original. The DVI has no atomic multi-sector commit.
E_PUBLISH:
    LXI D,10
    DAD D
    LDA D_FIRST
    MOV M,A
    CALL D_INVALIDATE
    CALL D_WRITE_FATS
E_DIRECTORY:
    CALL D_WRITE_DIR
    CALL D_FAT
    LDA XTRY
E_RELEASE:
    MOV L,A
    MOV A,M
    MVI M,255
    CPI 80
    JC E_RELEASE
    CALL D_WRITE_FATS
E_SAVED:
    LXI H,E_DONE
    JMP M_NAMED
E_DONE:
    .hex 0d 0a
    .msg "Saved to "
    .hex 00
; A failed write may have changed allocation or directory sectors.
; Keep the private text, but require a fresh destination on retry.
E_ERROR:
    LDA M_ACTION
    CPI 5
    JC M_RESULT
    XCHG
    LHLD XSP
    SPHL
    XCHG
    CALL M_REPORT
    CALL P_ROW8
    LXI H,E_RETRY
    RST X_PRINT
E_WAIT:
    CALL B_WAIT
    JNC E_WAIT
    CPI 255
    JNZ E_WAIT
    LHLD M_END
    SHLD XEND
    MVI A,4
    STA M_ACTION
    CALL E_EMPTY_NAME
    JMP E_DIALOG
E_EMPTY_NAME:
    LXI H,E_BLANK
    JMP B_COPY_IN
E_RETRY:
    .lcd "F8 Save As                             "
    .hex 00
E_BLANK:
    .text "      DO"
E_TITLE:
    .msg "Save As  "
    .hex 00
E_FOOT:
    .lcd "Enter Save          F8 Discard"
    .hex 00
E_DROP:
    .msg "Discard edits?"
    .hex 00
E_REPLACE:
    .msg "Replace original?"
    .hex 00
