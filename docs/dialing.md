[GTDVI 0.2.0](../README.md) / [All guides](../README.md#guides)

# Dial and Book

## Dial a command

Press **F6 → F6**. The second row previews the staged encoding and width. Select the mode you want for the call, type the complete modem command and press **Enter**. GTDVI sends up to 80 characters in ASCII even when the destination uses PETSCII. The selected decoder is ready before the final carriage return. GTDVI does not wait for CONNECT. Use [Mode](terminal.md) to change width or encoding before a manual call.

## Select a saved host

Press **F6 → F6 → F5** to open Book. Use the arrows to move between entries and pages. The bottom of Book shows the highlighted destination, emulation and encoding or PET character set. **Enter** stages the command for review. Press **Enter** again to dial. **F8** in Book restores your draft. To change a saved entry, [edit DIAL.DO in Files](files.md#edit-a-document) and reopen Book.

![SDF selected in Book with VT100 and UTF-8](../images/book.png)

![Dial prepared for SDF with VT100 and UTF-8](../images/staged.png)

## Upgrade an existing book

Replace `TERM=ASCII` with `TERM=1A` and remove any separate `ENC` line. Append an encoding letter to each non-PET host. For example, change `SDF,sdf.org:23,2` to `SDF,sdf.org:23,2U` for VT100 with UTF-8. Keep PET entries ending in `4` or `5`. Book skips non-PET entries missing their encoding letter.

## Create DIAL.DO

Create `DIAL.DO` in RAM with TEXT or transfer the [sample book](../examples/DIAL.DO). The sample uses `PREFIX="C"`. Change the prefix to match your modem. For example, a modem that expects ATDT followed by a space could use this book.

```text
PREFIX="ATDT "
TERM=1A
STAT=68N1D
Enterprise,enterprisebbs.ddns.net:1701,5
SDF,sdf.org:23,2U
```

- `PREFIX` is literal, including any space. Use up to eight characters or `PREFIX=""` for complete commands.
- Optional `TERM` and `STAT` lines go immediately after the prefix. Each **T** launch reads them again. Defaults are `1A` (DUMB with ASCII) and `68N1D` (2400 baud, 8N1, flow control off).
- An entry is `name,destination,profile`. Names can have up to 16 characters. The prefix and destination together can have up to 80. Commas in the destination are allowed.

## Profile codes

| Emulation | ANSI-BBS | DUMB | VT100 | VT52 | PET GRPH | PET MIX |
| --- | --- | --- | --- | --- | --- | --- |
| Mode digit | 0 | 1 | 2 | 3 | 4 | 5 |

Use the same profile code for `TERM` and each host. Modes 0–3 require an uppercase encoding suffix. Use `C` for CP437, `A` for ASCII, `M` for M100 or `U` for UTF-8. For example, `TERM=2U` starts VT100 with UTF-8. PET profiles `4` and `5` take no suffix.

## Serial settings

`STAT` is a global five-character setting. In `88N1H`, the first 8 selects 9600 baud, the second 8 selects eight data bits, N selects no parity, 1 selects one stop bit and H selects RTS/CTS. The LCD shows the active settings.

| Position | Values |
| --- | --- |
| 1 · Baud | 1–9 select 75, 110, 300, 600, 1200, 2400, 4800, 9600 or 19200 respectively |
| 2 · Data bits | 6, 7 or 8 |
| 3 · Parity | N, E or O |
| 4 · Stop bits | 1 or 2 |
| 5 · Flow control | D off, E XON/XOFF, H RTS/CTS |

See [flow control](serial.md) for help choosing a setting at 9600 baud.
