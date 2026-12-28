; F6 S. Keep receiving normally while a name is edited. The LCD mirror
; itself holds the input line on row 6. Names must include the drive.
S_MENU:
    LXI H,S_CHOICES
S_PICK:
    MVI A,3
    JMP MENU_RENDER
S_CHOICE:
    MOV A,C
    CPI 83
    JZ S_SCREEN
    CPI 72
    JNZ ASCII_ARROW
    LDA H_CAP
    ORA A
    LXI H,S_DISABLED
    JZ S_PICK
    MVI A,5
    JMP S_PROMPT
S_SCREEN:
    MVI A,4
S_PROMPT:
    MOV C,A
    XRA A
    STA S_LEN
    STA S_ASCII
    MOV A,C
S_SHOW:
    CPI 5
    LXI H,S_HISTORY_PROMPT
    JZ MENU_RENDER
    LXI H,S_SCREEN_PROMPT
    JMP MENU_RENDER
S_FUNCTION:
    MOV A,C
    ORA A
    JNZ ASCII_ARROW
    LXI H,S_ASCII
    MOV A,M
    XRI 1
    MOV M,A
    LDA P_LOCAL
    JMP S_SHOW
S_OPTIONS:
    LDA S_ASCII
    ORA A
    LXI H,S_M100_TEXT
    JZ MENU_ROW
    LXI H,S_ASCII_TEXT
    JMP MENU_ROW
S_KEY:
    CPI 13
    JZ S_ENTER
    CPI 8
    JZ S_ERASE
    CPI 127
    JZ S_ERASE
    CPI 32
    JC ASCII_ARROW
    CPI 127
    JNC ASCII_ARROW
    CPI 97
    JC S_PUT
    CPI 123
    JNC S_PUT
    ANI 0xdf
S_PUT:
    MOV C,A
    LDA S_LEN
    CPI 39
    JNC ASCII_ARROW
    INR A
    STA S_LEN
    JMP S_EDIT
S_ERASE:
    LDA S_LEN
    ORA A
    RZ
    MOV B,A
    DCR A
    STA S_LEN
    MOV A,B
    MVI C,32
S_EDIT:
    MOV H,A
    MVI L,6
    CALL P_CELL
    ORA A
    RET
S_ENTER:
    LDA S_LEN
    CPI 3
    JC S_INVALID
    CPI 12
    JNC S_INVALID
    LDA H_VIEW
    ORA A
    JNZ S_FROZEN
    ; Reserve a receive queue below the current stack, which may
    ; already be below the history ring. H_END saves the return SP.
    LDSI 0
    XCHG
    SHLD H_END
    LXI D,63488
    DAD D
    JNC S_LOW
    CALL H_SPACE
    JC S_LOW
    SHLD H_FIFO
S_QUEUE:
    SPHL
    XRA A
    JMP S_CAPTURE
S_FROZEN:
    ; The viewer already owns a 1 KiB FIFO. Preserve its swap area
    ; and live row map across disk scratch and uppercase K capture.
    LHLD H_TMP
    PUSH H
    LHLD H_RING
    PUSH H
    MVI A,1
S_CAPTURE:
    STA S_PAGE
    CALL H_QUEUE
    XRA A
    STA P_ACTIVE
    LDA H_CAP
    STA S_CAP
    RST LAST_ROW
    STA H_LIMIT
    JMP X_SAVE_STATE
S_LOW:
    LXI H,S_NO_SPACE
    JMP S_REEDIT
S_INVALID:
    LXI H,S_FORMAT
S_REEDIT:
    ; MENU_DRAW protects S_LEN characters of the existing row 6 draft.
    LDA P_LOCAL
    JMP MENU_RENDER

; XDIR=R invokes normal DVI duplicate checks. D_OPEN also checks buffer space.
S_OPEN:
    CALL S_IS_PRINT
    JNC PR_START
    LXI H,0xfec8
    MOV A,M
    SUI 48
    CPI 2
    JNC S_BAD_NAME
    ADI 2
    STA XDEVICE
    INX H
    MOV A,M
    CPI 58
    JNZ S_BAD_NAME
    INX H
    LXI D,XNAME
    LDA S_LEN
    SUI 2
    MOV B,A
    MVI C,6
S_NAME:
    MOV A,M
    CPI 46
    JZ S_EXT
    CALL W_ALNUM
    JNC S_BAD_NAME
S_LETTER:
    MOV A,C
    ORA A
    JZ S_BAD_NAME
    DCR C
    MOV A,M
    STAX D
    INX H
    INX D
    DCR B
    JNZ S_NAME
    JMP S_PAD
S_EXT:
    MOV A,C
    CPI 6
    JZ S_BAD_NAME
    MOV A,B
    CPI 3
    JNZ S_BAD_NAME
    INX H
    MOV A,M
    CPI 68
    JNZ S_BAD_NAME
    INX H
    MOV A,M
    CPI 79
    JNZ S_BAD_NAME
S_PAD:
    MOV A,C
    ORA A
    JZ S_TYPE
    MVI A,32
    STAX D
    INX D
    DCR C
    JMP S_PAD
S_TYPE:
    LXI H,0x4f44
    SHLD X_EXT
    MVI A,82
    STA XDIR
    CALL S_CLEAR_STATUS
    LXI H,S_SAVING
    RST X_PRINT
    JMP D_OPEN
S_BAD_NAME:
    LXI H,S_BAD
    JMP X_DONE

S_WRITE:
    ; D_SCRATCH is free between opening the file and the final metadata
    ; verification. Reuse it for one CRT row, even with history disabled.
    CALL D_SCRATCH
    SHLD H_TMP
S_ROWS:
    LDA P_LOCAL
    CPI 9
    JZ S_HISTORY
    CPI 5
    JNZ S_CRT
S_HISTORY:
    LDA H_COUNT
    ORA A
    JZ S_CRT
    STA H_BACK
    MOV B,A
    LDA S_CAP
    SUI 25
    CMP B
    MVI A,25
    JNZ S_FIRST
    LDA H_HEAD
S_FIRST:
    STA H_SLOT
S_OLDER:
    LDA H_SLOT
    CALL H_ADDRESS
    CALL S_LINE
    LXI H,H_SLOT
    INR M
    LDA S_CAP
    CMP M
    JNZ S_MORE
    MVI M,25
S_MORE:
    LXI H,H_BACK
    DCR M
    JNZ S_OLDER
S_CRT:
    ; A frozen CRT can differ from every row of the live mirror.
    ; On K-only firmware read it into a separate temporary map.
    LDA S_PAGE
    ORA A
    JZ S_FIRST_ROW
    LDA H_SOFT
    ORA A
    JNZ S_COPY_ALLOC
S_FIRST_ROW:
    MVI A,1
    STA H_ROW
S_ROW:
    LDA S_CAP
    ORA A
    JZ S_PHYSICAL
    LDA H_SOFT
    ORA A
    JZ S_PHYSICAL
    LDA H_ROW
    CALL H_LINE
    JMP S_HAVE_ROW
S_PHYSICAL:
    LDA H_ROW
    CALL H_FETCH
    JC S_TRY_COPY
    LHLD 0xf639
    CALL REAL_CURSOR
    LHLD H_TMP
S_HAVE_ROW:
    CALL S_LINE
    LXI H,H_ROW
    INR M
    LDA H_LIMIT
    CMP M
    JNC S_ROW
    CALL S_IS_PRINT
    JNC PR_FINISH
    JMP D_FINISH
; A silent first width can use the same one-shot K dump as F5. Never
; replace a live ring. With no recording borrow 25 temporary slots
; below the transfer frame, protecting disk buffers and stack space.
S_TRY_COPY:
    CPI 1
    JNZ S_READ_ERROR
    LDA S_PAGE
    ORA A
    JNZ S_READ_ERROR
    LDA H_ROW
    DCR A
    JNZ S_READ_ERROR
    LDA S_CAP
    ORA A
    JNZ S_MIRROR
S_COPY_ALLOC:
    LHLD XSP
    LXI D,63236
    DAD D
    JNC S_READ_ERROR
    CALL H_SPACE
    JC S_READ_ERROR
    CALL S_IS_PRINT
    JNC S_COPY_SPACE
    LDA D_PAGE
    ADI 6
    JC S_READ_ERROR
    CMP H
    JC S_COPY_SPACE
    JNZ S_READ_ERROR
S_COPY_SPACE:
    SPHL
    SHLD H_RING
    MVI A,25
    STA S_CAP
    CALL H_BUILD_MAP
    CALL H_COPY_ALL
    JC S_READ_ERROR
    LDA S_PAGE
    ORA A
    JNZ S_FIRST_ROW
S_MIRROR:
    MVI A,1
    STA H_SOFT
    LHLD 0xf639
    CALL REAL_CURSOR
    JMP S_ROW
S_READ_ERROR:
    LHLD 0xf639
    CALL REAL_CURSOR
    LXI H,H_FAILED
    JMP X_DONE

; Emit the visible characters with CRLF per row. Keep indentation and
; empty rows, trim trailing spaces, never embed a DOS EOF or controls.
S_LINE:
    PUSH H
    LDA 0xf63c
    MOV E,A
    MVI D,0
    DAD D
    MOV B,A
S_TRIM:
    DCX H
    MOV A,M
    CPI 32
    JNZ S_TEXT
    DCR B
    JNZ S_TRIM
S_TEXT:
    POP H
    CALL H_SERVICE
    MOV A,B
    ORA A
    JZ S_EOL
S_CHAR:
    MOV A,M
    CPI 32
    JNC S_VISIBLE
    MVI A,32
S_VISIBLE:
    CALL S_EMIT
    INX H
    MOV A,B
    ANI 15
    CZ H_SERVICE
    DCR B
    JNZ S_CHAR
S_EOL:
    MVI A,13
    CALL S_EMIT
    MVI A,10
S_EMIT:
    MOV C,A
    CALL S_IS_PRINT
    MOV A,C
    JNC PR_BYTE
    LDA S_ASCII
    ORA A
    MOV A,C
    CNZ PR_ASCII
    MOV C,A
S_BYTE:
    PUSH H
    LHLD XEND
    MOV M,A
    INR L
    SHLD XEND
    JNZ S_BYTE_END
    PUSH B
    CALL D_FLUSH
    POP B
S_BYTE_END:
    POP H
    RET
S_SUCCESS:
    LDA P_LOCAL
    CPI 5
    LXI H,S_SAVED
    JNZ S_COMPLETE
    LXI H,S_SAVED_HISTORY
S_COMPLETE:
    ; Keep 4/5 only for retries. As with printer results, unwind the
    ; temporary FIFO before handing the keyboard back to the host.
    MVI A,12
    STA P_LOCAL
    JMP X_DONE
S_CLEAR_STATUS:
    LXI H,0x0107
    LXI D,0xfef0
    CALL P_ERASE
    CALL P_ROW7
    JMP H_SERVICE
S_RESULT:
    LDA S_PAGE
    ORA A
    JZ S_REPORT
    CALL MENU_PAGE_6
    JC S_REPORT
    SHLD S_STATUS
    RET
S_REPORT:
    PUSH H
    CALL S_CLEAR_STATUS
    CALL MENU_PAGE_6
    JNC S_FINISHED
    ; Disk errors begin with CR LF. Show them on row 7, keeping the
    ; draft on row 6 and the local editor actions on row 8.
    CALL P_ROW6
    POP H
    RST X_PRINT
    CALL P_ROW8
    LXI H,S_KEYS
    JMP X_PRINT
S_FINISHED:
    POP H
    JMP X_PRINT
S_RETURN:
    LDA S_PAGE
    ORA A
    JNZ S_VIEW_RETURN
    CALL H_FLUSH
    LHLD H_END
    SPHL
    CALL MENU_PAGE_6
    JC ASCII_ARROW
    XRA A
    STA P_LOCAL
    CALL P_LIVE
    JMP UI_SHOW
S_VIEW_RETURN:
    ; H_VIEW stays live. Return queued traffic to the
    ; live parser only after restoring the viewer's own pointers.
    POP H
    SHLD H_RING
    POP H
    SHLD H_TMP
    CALL H_FLUSH
    CALL MENU_PAGE_6
    JC ASCII_ARROW          ; disk error, keep editing the filename
    CALL H_RESUME
    LXI H,0x0102
    SHLD P_POS
    LHLD S_STATUS
    MOV A,M
    CPI 13
    JNZ S_VIEW_STATUS
    INX H
    INX H
S_VIEW_STATUS:
    RST X_PRINT
    ORA A
    RET

S_CHOICES:
    .msg "Save to DVI disk"
    .hex 0d 01
    .WORD PR_ACTIONS
S_DISABLED:
    .msg "History off. Esc then F5."
    .hex 0d
    .msg "F1 Screen"
    .hex 0d
S_ACTION_ROWS:
    .hex 0d 0d
    .hex 01
    .WORD MENU_FOOTER
S_NO_SPACE:
    .msg "Not enough RAM."
    .hex 0d 04
S_SCREEN_PROMPT:
    .msg "Save screen to 0: or 1:"
    .hex 0d 04
S_HISTORY_PROMPT:
    .msg "Save history to 0: or 1:"
    .hex 0d 04
S_FORMAT:
    .msg "Use 0: or 1: and 1-6 letters or digits"
    .hex 0d 04
S_M100_TEXT:
    .lcd "F1 Format: M100     e.g. 0:SCREEN.DO"
    .hex 0d 0d 0d 01
    .WORD S_KEYS
S_ASCII_TEXT:
    .lcd "F1 Format: ASCII    e.g. 0:SCREEN.DO"
    .hex 0d 0d 0d
S_KEYS:
    .lcd "Enter Save    F8 Back    Esc Cancel"
    .hex 00
S_BAD:
    .hex 0d 0a
    .msg "Invalid name."
    .hex 00
S_SAVING:
    .msg "Saving..."
    .hex 00
S_SAVED:
    .hex 0d 0a
    .msg "Screen saved"
    .hex 00
S_SAVED_HISTORY:
    .hex 0d 0a
    .msg "History saved"
    .hex 00

S_IS_PRINT:
    LDA P_LOCAL
    CPI 8
    RET
