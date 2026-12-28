; Direct DVI storage for the CRT profile. Five page-aligned buffers above
; BASIC's free pointer: sector, working FAT, directory, original FAT, scratch.
; The option bank stays selected during each bounded 8255 transaction.
; No Disk BASIC error exit may unwind into the terminal session stack.
D_OPEN:
    LHLD 0xfbb6
    INR H
    MVI L,0
    MOV A,H
    STA D_PAGE
    LXI D,1536
    DAD D
    JC X_DISK_ROOM
    XCHG
    CALL LOCAL_ACTIVE
    LHLD XSP
    JNZ D_ROOM
    LHLD W_LIMIT
D_ROOM:
    RST X_LESS
    JC X_DISK_ROOM
    XRA A
    STA D_INDEX
    STA D_STATE
    STA XFIRST
    STA D_DIRSEC
    STA D_KIND
    MVI A,255
    STA D_CLUSTER
    LDA XTYPE
    ORA A
    JZ D_CHECK_CACHE
    CPI 0x42
    MVI A,1
    JNZ D_SET_KIND
    MVI A,128
D_SET_KIND:
    STA D_KIND
    MVI A,1
    STA D_STATE
D_CHECK_CACHE:
    CALL D_CACHE
    INX H
    MOV A,M
    ORA A
    JNZ D_UNSAFE
    CALL D_ORIGINAL
    MVI C,16
    CALL D_META_READ
    MVI L,40
    MOV A,M
    CPI 254
    JNZ D_UNSAFE
    INX H
    MOV A,M
    CPI 254
    JNZ D_UNSAFE
    ; Check for links into unallocated or reserved space before
    ; trusting FFh as free. The supported geometry is 80 clusters.
    MVI L,0
D_VALIDATE:
    CALL D_SERVICE
    MOV A,M
    CPI 254
    JNC D_VALID
    CPI 80
    JC D_TARGET
    CPI 0xc1
    JC D_UNSAFE
    CPI 0xca
    JNC D_UNSAFE
    JMP D_VALID
D_TARGET:
    CMP L
    JZ D_UNSAFE
    MOV E,L
    MOV L,A
    CALL D_CHECK_USED
    MOV L,E
D_VALID:
    INR L
    MOV A,L
    CPI 80
    JC D_VALIDATE
    ; Compare allocation bytes only. Disk BASIC may leave different
    ; scratch contents in the unused portion of each FAT sector.
    MVI C,17
    CALL D_COMPARE_FATS
    CALL D_RESTORE_FAT
    CALL S_SERVICE
    MVI C,1
D_DIR_NEXT:
    CALL D_DIRECTORY
    CALL D_META_READ
D_ENTRY:
    MOV A,M
    CPI 255
    JZ D_UNUSED
    ORA A
    JZ D_DELETED
    ; An active directory entry must never name a free cluster.
    PUSH H
    LDHI 10
    LDAX D
    CALL D_CHECK_CLUSTER
    MOV E,A
    CALL D_ORIGINAL
    MOV L,E
    CALL D_CHECK_USED
    POP H
    PUSH H
    LXI D,XNAME
    CALL MATCH_NAME
    POP H
    JNZ D_ADVANCE
    LDHI 8
    LDAX D
    CPI 32
    JZ D_FOUND
    JMP D_ADVANCE
D_DELETED:
    CALL D_REMEMBER
D_ADVANCE:
    CALL S_SERVICE
    MOV A,L
    ADI 16
    MOV L,A
    JNC D_ENTRY
    INR C
    MOV A,C
    CPI 15
    JC D_DIR_NEXT
    JMP D_NOT_FOUND
D_REMEMBER:
    LDA D_DIRSEC
    ORA A
    RNZ
    MOV A,C
    STA D_DIRSEC
    MOV A,L
    STA D_OFFSET
    RET
D_UNUSED:
    CALL D_REMEMBER
D_NOT_FOUND:
    CALL W_SENDING
    LXI H,X_NOT_FOUND
    JZ W_ERROR
    LDA D_DIRSEC
    ORA A
    JZ D_FULL
    MOV C,A
    CALL D_DIRECTORY
    CALL D_META_READ
    CALL D_BUFFER
    SHLD XPTR
    SHLD XEND
    CALL LOCAL_ACTIVE
    JNZ S_WRITE
    CALL M_MODE
    JNZ X_RECEIVE
    LDA M_ACTION
    CPI 5
    JZ ED_WRITE
    JMP M_NEXT
D_FOUND:
    ; DE is at byte 8. Keep the entry base in DE for M_DISK.
    CALL W_RECEIVING
    JZ X_EXISTS
    XCHG
    INX H
    LDA D_KIND
    CMP M
    JNZ X_BAD_NAME
    INX H
    MOV A,M
    STA D_CLUSTER
    CALL M_MODE
    JZ M_DISK
    CALL D_LOAD
    JMP X_TRANSMIT

D_BUFFER:
    LDA D_PAGE
    JMP D_MAKE_PTR
D_FAT:
    LDA D_PAGE
    INR A
    JMP D_MAKE_PTR
D_DIRECTORY:
    LDA D_PAGE
    ADI 2
    JMP D_MAKE_PTR
D_ORIGINAL:
    LDA D_PAGE
    ADI 3
    JMP D_MAKE_PTR
D_SCRATCH:
    LDA D_PAGE
    ADI 4
D_MAKE_PTR:
    MOV H,A
    MVI L,0
    RET
D_AT_END:
    LDA D_STATE
    CPI 9
    RET
D_CACHE:
    CALL W_DEVICE
    LXI H,0xf548
    RZ
    LXI H,0xf59d
    RET

; Transfer drive codes 2 and 3 map to hardware units 0 and 1.
; OUT 81h selects command (3) or payload (2), OUT 80h writes one byte.
; The DVI returns status before read data and after write data.
D_META_READ:
    MVI B,20
D_READ:
    MVI A,2
    JMP D_IO
D_META_WRITE:
    MVI B,20
D_VERIFY_WRITE:
    CALL D_WRITE
    PUSH H
    CALL D_SCRATCH
    CALL D_READ
    XCHG
    POP H
    CALL D_MATCH_PAGE
    JNZ D_IO_ERROR
    RET
D_WRITE:
    MVI A,1
D_IO:
    STA D_CMD
    PUSH B
    PUSH H
    ; Set the command/data phase only after the previous byte has
    ; been consumed. Changing it early can turn a command into data.
    MVI A,3
    STA D_PHASE
    LDA D_CMD
    CALL D_OUT
    MVI A,1
    CALL D_OUT
    LDA XDEVICE
    SUI 2
    CALL D_OUT
    MOV A,B
    CALL D_OUT
    MOV A,C
    CALL D_OUT
    LDA D_CMD
    CPI 2
    JZ D_READING
    MVI A,2
    STA D_PHASE
D_WRITE_LOOP:
    CALL D_SERVICE
    MOV A,M
    CALL D_OUT
    INR L
    JNZ D_WRITE_LOOP
    CALL D_STATUS
    ORA A
    JNZ D_IO_ERROR
    JMP D_IO_OK
D_READING:
    CALL D_STATUS
    ORA A
    JNZ D_IO_ERROR
D_READ_LOOP:
    CALL D_SERVICE
    CALL D_IN
    MOV M,A
    INR L
    JNZ D_READ_LOOP
D_IO_OK:
    POP H
    POP B
    RET
D_OUT:
    PUSH PSW
    LXI D,0
D_OUT_WAIT:
    IN 0x82
    ANI 128
    JNZ D_OUT_READY
    DCX D
    MOV A,E
    ANI 31
    JNZ D_OUT_WAIT
    CALL S_SERVICE
    MOV A,D
    ORA E
    JNZ D_OUT_WAIT
    JMP D_IO_ERROR
D_OUT_READY:
    LDA D_PHASE
    OUT 0x81
    POP PSW
    OUT 0x80
    RET
; An empty drive takes about 13.5M host cycles to report not-ready.
; Consume that reply before issuing another command or the DVI can
; block both disk and CRT output. D_IO has saved BC on the stack.
D_STATUS:
    MVI B,5
    JMP D_INPUT
D_IN:
    MVI B,1
D_INPUT:
    LXI D,0
D_IN_WAIT:
    IN 0x82
    ANI 32
    JNZ D_IN_READY
    DCX D
    MOV A,E
    ANI 31
    JNZ D_IN_WAIT
    CALL S_SERVICE
    MOV A,D
    ORA E
    JNZ D_IN_WAIT
    DCR B
    JNZ D_IN_WAIT
    JMP D_IO_ERROR
D_IN_READY:
    IN 0x80
    RET
; Local saves and ZMODEM receives queue incoming data separately.
; Other transfers leave the next UART byte for the protocol reader.
D_SERVICE:
    MOV A,L
    ANI 7
    RNZ
S_SERVICE:
    CALL LOCAL_ACTIVE
    JNZ H_SERVICE
    ; A peer can request CRC while the first sector is still loading.
    ; Let the ROM queue requests without consuming protocol bytes.
    CALL W_SENDING
    JZ RX_PENDING
    CALL M_PROTOCOL
    JZ RX_PENDING
    CPI 254                  ; directory scan, drain between sectors
    JZ RX_PENDING
    CPI 65
    JZ RX_PENDING
    CPI 90
    RNZ
    JMP Z_SERVICE
D_IO_ERROR:
    CALL LOCAL_ACTIVE
    JNZ D_LOCAL_ERROR
    LDA W_PROTO
    CPI 254
    JZ B_IO
D_LOCAL_ERROR:
    LXI H,D_IO_MSG
    JMP X_STOP
D_FULL:
    LXI H,D_FULL_MSG
    JMP X_STOP
; Out-of-range or unallocated clusters abort the operation via X_STOP.
D_CHECK_CLUSTER:
    CPI 80
    RC
    JMP D_UNSAFE
D_CHECK_USED:
    MOV A,M
    CPI 254
    RC
D_UNSAFE:
    LXI H,D_BAD_MSG
    JMP X_STOP
D_IO_MSG:
    .hex 0d 0a
    .msg "DVI drive error"
    .hex 0d 0a 00
D_BAD_MSG:
    .hex 0d 0a
    .msg "DVI disk changed or invalid"
    .hex 0d 0a 00
D_FULL_MSG:
    .hex 0d 0a
    .msg "Disk or directory full"
    .hex 0d 0a 00

; A 256-byte copy or compare can outlast one UART character at
; 2400 baud. Yield between quarter pages while interrupts are gated.
D_MATCH_PAGE:
    CALL S_SERVICE
    MVI B,64
    CALL MATCH
    RNZ
    MOV A,L
    ORA A
    JNZ D_MATCH_PAGE
    RET

D_COMPARE_FATS:
    CALL D_SCRATCH
    CALL D_META_READ
    XCHG
    CALL D_ORIGINAL
    CALL S_SERVICE
    ; MATCH leaves both pointers at the first mismatch, B inclusive.
    MVI B,80
    CALL MATCH
    CNZ D_SPLIT
    INR C
    MOV A,C
    CPI 19
    JC D_COMPARE_FATS
    RET

; Each cluster contains nine sectors, two clusters per physical track.
D_ADDRESS:
    LDA D_CLUSTER
    CALL D_CHECK_CLUSTER
    CPI 40
    JZ D_UNSAFE
    CPI 41
    JZ D_UNSAFE
    ORA A
    RAR
    MOV B,A
    LDA D_INDEX
    JNC D_EVEN
    ADI 9
D_EVEN:
    INR A
    MOV C,A
    JMP D_BUFFER

D_LOAD:
    CALL D_FAT
    LDA D_CLUSTER
    CALL D_CHECK_CLUSTER
    MOV L,A
    MOV A,M
    CPI 80
    JC D_CHAIN
    CPI 0xc1
    JC D_UNSAFE
    CPI 0xca
    JNC D_UNSAFE
    SUI 0xc0
    JMP D_SECTORS
D_CHAIN:
    MVI A,9
D_SECTORS:
    MOV B,A
    LDA D_INDEX
    CMP B
    JC D_GET_SECTOR
    ; Mark traversed clusters to catch loops without altering the disk.
    MOV A,M
    CALL D_CHECK_CLUSTER
    STA D_CLUSTER
    MVI M,254
    XRA A
    STA D_INDEX
    JMP D_LOAD
D_GET_SECTOR:
    CALL D_ADDRESS
    CALL D_READ
    LDA D_INDEX
    INR A
    STA D_INDEX
    CALL D_BUFFER
    SHLD XPTR
    MVI B,128
    CALL D_FILTER
    CALL D_AT_END
    JZ D_LOADED
    MVI B,128
    CALL D_FILTER
D_LOADED:
    SHLD XEND
    RET

; No writes to allocated clusters. Extend a private FAT in RAM, then
; publish it only after the peer sends EOT and the file is complete.
D_ALLOCATE:
    CALL D_FAT
D_FREE_LOOP:
    CALL D_SERVICE
    MOV A,M
    CPI 255
    JZ D_CLAIM
    INR L
    MOV A,L
    CPI 80
    JC D_FREE_LOOP
    JMP D_FULL
D_CLAIM:
    MOV C,L
    LDA D_CLUSTER
    CPI 255
    JZ D_INITIAL
    MOV L,A
    MOV M,C
    JMP D_SELECTED
D_INITIAL:
    MOV A,C
    STA D_FIRST
D_SELECTED:
    MOV A,C
    STA D_CLUSTER
    XRA A
    STA D_INDEX
    RET
D_FLUSH:
    LDA D_CLUSTER
    CPI 255
    JZ D_NEED_CLUSTER
    LDA D_INDEX
    CPI 9
D_NEED_CLUSTER:
    CZ D_ALLOCATE            ; cluster FFh or index 9
    CALL D_ADDRESS
    CALL M_MODE
    JNZ D_FAST_WRITE
    LDA M_ACTION
    CPI 5
    JC D_FAST_WRITE
    CALL D_VERIFY_WRITE
    JMP D_UPDATE_FAT
D_FAST_WRITE:
    CALL D_WRITE
D_UPDATE_FAT:
    CALL D_FAT
    LDA D_CLUSTER
    MOV L,A
    LDA D_INDEX
    INR A
    STA D_INDEX
    ADI 0xc0
    MOV M,A
    CALL D_BUFFER
    SHLD XPTR
    SHLD XEND
    RET

; Consume one validated 128-byte slice at XPTR. Return after the
; second half is flushed, or when the current sector is still partial.
D_ACCEPT:
    CALL D_AT_END
    JZ X_INVALID
    LHLD XPTR
    MVI B,128
    CALL D_FILTER
    SHLD XEND
    CALL D_AT_END
    JNZ D_HALF
    ; YMODEM and ZMODEM report exact byte counts. A binary file must end at
    ; precisely the remote EOF, even on a partial final half-sector.
    LDA W_EXACT
    ORA A
    JZ D_PADDING
    LDA D_KIND
    ORA A
    JZ D_PADDING
    LHLD XNEXT
    LDA XREJECT
    ORA A
    JZ D_EXACT
    MOV C,A
    LDA XEND
    CMP C
    JNZ X_INVALID
    JMP D_HALF
D_EXACT:
    XCHG
    LHLD XEND
    RST X_EQUAL
    JNZ X_INVALID
    JMP D_HALF
D_PADDING:
    ; Only padding may follow the logical end in this block.
    LHLD XNEXT
    XCHG
    LHLD XEND
D_PAD:
    RST X_EQUAL
    JZ D_HALF
    MOV A,M
    CPI 26
    JZ D_PAD_NEXT
    ORA A
    JNZ X_INVALID
D_PAD_NEXT:
    INX H
    JMP D_PAD
D_HALF:
    LHLD XEND
    SHLD XPTR
    LDA D_PAGE
    CMP H
    RZ
    JMP D_FLUSH

; Walk a half-sector. HL returns just beyond the last file byte.
; State 9 is EOF. Native disks append 1Ah even to BASIC and CO files.
D_FILTER:
    LDA D_KIND
    ORA A
    JZ D_TEXT
    CPI 1
    JZ D_CO
    JMP D_BASIC
D_TEXT:
    CALL D_SERVICE
    MOV A,M
    CPI 26
    JZ D_EOF
    INX H
    DCR B
    JNZ D_TEXT
    RET
D_EOF:
    MVI A,9
    STA D_STATE
    RET

; CO on disk stores [load, end-exclusive, entry]. XMODEM uses the
; native RAM header [load, length, entry]. All words are little endian.
D_CO:
    LDA D_STATE
    CPI 1
    JNZ D_CO_BODY
    MVI A,2
    STA D_STATE
    MOV E,M
    INX H
    MOV D,M
    INX H
    CALL W_RECEIVING
    JZ D_CO_DISK
    MOV A,M
    SUB E
    MOV M,A
    INX H
    MOV A,M
    SBB D
    MOV M,A
    DCX H
D_CO_DISK:
    MOV C,M
    CALL W_RECEIVING
    JNZ D_CO_LEN
    MOV A,C
    ADD E
    MOV M,A
    INX H
    MOV A,M
    MOV E,A
    ADC D
    MOV M,A
    JMP D_CO_SAVE
D_CO_LEN:
    INX H
    MOV E,M
D_CO_SAVE:
    MOV A,C
    STA D_COUNT
    MOV A,E
    STA D_COUNT_HI
    INX H
    INX H
    INX H
    MVI B,122
D_CO_BODY:
    RST RX_PENDING            ; cover the gap before the next disk command
    ; Consume the entire slice at once. Counting 128 bytes in a loop
    ; kept interrupts masked for more than two 9600-baud characters.
    MOV C,B
    MVI B,0
    XCHG
    LHLD D_COUNT
    DSUB
    JC D_CO_END
    MOV A,H
    ORA L
    JZ D_CO_END
    SHLD D_COUNT
    XCHG
    DAD B
    RET
D_CO_END:
    DAD B                    ; restore the bytes left at slice entry
    DAD D                    ; end pointer, including exact boundaries
    JMP D_EOF

; Stream tokenized lines across block and cluster boundaries. Treat a
; nonzero source link as a marker only, as Disk BASIC relinks on LOAD.
D_BASIC:
    LDA D_STATE
    CPI 1
    JZ D_LINK_LOW
    CPI 2
    JZ D_LINK_HIGH
    CPI 3
    JZ D_NUM_LOW
    CPI 4
    JZ D_NUM_HIGH
    MOV A,M
    ORA A
    JZ D_END_LINE
    LDA D_LENGTH
    INR A
    JZ X_INVALID
    STA D_LENGTH
    JMP D_BA_NEXT
D_END_LINE:
    LDA D_LENGTH
    ORA A
    JZ X_INVALID
    MVI A,1
    JMP D_BA_STATE
D_LINK_LOW:
    MOV A,M
    STA D_LINK
    MVI A,2
    JMP D_BA_STATE
D_LINK_HIGH:
    LDA D_LINK
    ORA M
    JNZ D_NUMBER
    INX H
    JMP D_EOF
D_NUMBER:
    MVI A,3
    JMP D_BA_STATE
D_NUM_LOW:
    MOV A,M
    STA D_LINE
    MVI A,4
    JMP D_BA_STATE
D_NUM_HIGH:
    MOV A,M
    MOV D,A
    LDA D_LINE
    MOV E,A
    MOV A,D
    CPI 255
    JNZ D_ORDER
    MOV A,E
    CPI 250
    JNC X_INVALID
D_ORDER:
    PUSH H
    LDA XFIRST
    ORA A
    JZ D_FIRST_NUM
    LHLD XPREV
    RST X_LESS
    JNC X_INVALID
D_FIRST_NUM:
    XCHG
    SHLD XPREV
    POP H
    MVI A,1
    STA XFIRST
    XRA A
    STA D_LENGTH
    MVI A,5
D_BA_STATE:
    STA D_STATE
D_BA_NEXT:
    CALL D_SERVICE
    INX H
    DCR B
    JNZ D_BASIC
    RET

D_FINISH:
    LDA D_KIND
    ORA A
    JZ D_TERMINATE
    CALL D_AT_END
    JNZ X_INVALID
D_TERMINATE:
    LHLD XEND
    MVI M,26
    INR L
    JZ D_LAST
D_ZERO:
    CALL D_SERVICE
    MVI M,0
    INR L
    JNZ D_ZERO
D_LAST:
    CALL D_FLUSH
    CALL D_RECHECK
    CALL M_MODE
    JNZ D_REGULAR
    LDA M_ACTION
    CPI 6
    JZ E_PUBLISH
D_REGULAR:
    XCHG
    CALL B_COPY_OUT
    XCHG
    MVI M,32
    INX H
    LDA D_KIND
    MOV M,A
    INX H
    LDA D_FIRST
    MOV M,A
    MVI B,5
D_UNUSED_BYTES:
    INX H
    MVI M,255
    DCR B
    JNZ D_UNUSED_BYTES
    CALL D_INVALIDATE
    CALL D_WRITE_FATS
    CALL D_WRITE_DIR
    CALL LOCAL_ACTIVE
    JNZ S_SUCCESS
    JMP W_CONFIRMED
D_INVALIDATE:
    ; Invalidate Disk BASIC's track hint and FAT cache before publishing.
    CALL D_CACHE
    DCX H
    DCX H
    MVI M,0
    INX H
    MVI M,0
    INX H
    MVI M,255
    INX H
    MVI M,0
    INX H
    MVI M,0
    RET
D_WRITE_FATS:
    MVI C,18
D_SAVE_FAT:
    CALL D_FAT
    CALL D_META_WRITE
    DCR C
    MOV A,C
    CPI 16
    JNC D_SAVE_FAT
    RET
D_WRITE_DIR:
    LDA D_DIRSEC
    MOV C,A
    CALL D_DIRECTORY
    JMP D_META_WRITE

; Refresh the working FAT after validation or an ownership walk.
D_RESTORE_FAT:
    CALL D_FAT
    XCHG
    CALL D_ORIGINAL
D_COPY_PAGE:
    CALL S_SERVICE
    MVI B,64
    CALL COPY_BRIDGE
    MOV A,L
    ORA A
    JNZ D_COPY_PAGE
    RET

D_RECHECK:
    ; Recheck the original directory sector and all allocation tables.
    LDA D_DIRSEC
    MOV C,A
    CALL D_SCRATCH
    CALL D_META_READ
    XCHG
    CALL D_DIRECTORY
    CALL D_MATCH_PAGE
    JNZ D_UNSAFE
    MVI C,16
    CALL D_COMPARE_FATS
    CALL D_DIRECTORY
    LDA D_OFFSET
    MOV L,A
    RET

; Ignore differences only outside live file chains. The primary must
; still match the original on recheck. D_BUFFER is idle here.
D_SPLIT:
    MOV A,C
    CPI 16
    JZ D_UNSAFE
    PUSH B
DS_DIFF:
    LDAX D
    CPI 254
    JZ D_UNSAFE
    MOV A,M
    CPI 254
    JZ D_UNSAFE
    CALL MATCH_NEXT
    JNZ DS_DIFF
    CALL D_FIRST_LIVE
DS_ENTRY:
    JZ DS_DONE
    PUSH H
    MOV A,L
    ADI 10
    MOV L,A
    MOV E,M
    MVI B,80
    CALL D_ORIGINAL
DS_CHAIN:
    CALL D_SERVICE
    MOV A,E
    CALL D_CHECK_CLUSTER
    MOV L,E
    ; D_SCRATCH is one page above D_ORIGINAL.
    MOV E,M
    INR H
    MOV A,M
    DCR H
    CMP E
    JNZ D_UNSAFE
    CPI 254
    JNC D_UNSAFE
    CPI 80
    JNC DS_END
    DCR B
    JZ D_UNSAFE
    JMP DS_CHAIN
DS_END:
    POP H
    CALL D_NEXT_LIVE
    JMP DS_ENTRY
DS_DONE:
    POP B
    RET

; Shared with Manage's ownership and duplicate-name checks. C is the
; sector, HL the entry in D_BUFFER. Z marks the end of the directory.
D_NEXT_LIVE:
    MOV A,L
    ADI 16
    MOV L,A
    JNC D_LIVE
    INR C
    MOV A,C
    CPI 15
    RZ
    JMP D_LIVE_SECTOR
D_FIRST_LIVE:
    MVI C,1
D_LIVE_SECTOR:
    CALL D_BUFFER
    CALL D_META_READ
D_LIVE:
    MOV A,M
    CPI 255
    RZ
    ORA A
    JZ D_NEXT_LIVE
    RET
