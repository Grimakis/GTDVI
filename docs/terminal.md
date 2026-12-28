[GTDVI 0.2.0](../README.md) / [All guides](../README.md#guides)

# Terminal settings

Press **F6 → F1** to open Mode. Choose the emulation first, then the encoding and width. **Enter** applies your settings. **F8** goes back and **Esc** closes setup without applying the changes.

Emulation controls how GTDVI interprets commands. Encoding maps character bytes to glyphs. Width determines how many columns fit on the monitor.

![Terminal Mode with VT100, RTS/CTS, UTF-8 and 80 columns](../images/mode.png)

| Key | Mode | Display and keyboard |
| --- | --- | --- |
| F1 | ANSI-BBS | 40 or 80 columns, 25 rows. CP437 line drawing, blocks and shading, cursor controls, scrolling regions, insert and delete. Color and double strokes are approximated. |
| F2 | DUMB | 40 or 80 columns, 25 rows. Plain text for modem commands and line-oriented hosts. |
| F3 | VT100 / VT52 | 40 or 80 columns, 24 rows. DEC graphics, cursor and PF keys. VT100 supports margins, origin mode, tabs and delayed wrap. |
| F4 | PET GRPH / PET MIX | 40×25. C64 graphics or mixed case, reverse video, PETSCII cursor keys and Delete. |

Press **F3** or **F4** again to switch between the two choices on that key.

| Key in Mode | Setting | Choices |
| --- | --- | --- |
| F5 | [Flow control](serial.md) | Off, XON/XOFF or RTS/CTS |
| F6 | Encoding | CP437, ASCII, M100 or UTF-8 |
| F7 | Width | 40 or 80 columns |

Changing emulation selects CP437 for ANSI-BBS and ASCII for DUMB and DEC. PETSCII fixes the encoding and width, hides the F6 and F7 labels and skips XON/XOFF. The picker warns before clearing the display or restarting history.

Switching between non-PET emulations at the same width preserves the screen and history. **Changing width or switching into or out of PETSCII clears the screen and restarts history at the same capacity.** This also applies to Dial.

## Live keyboard shortcuts

**LABEL** toggles the key strip. In DEC and PETSCII modes F1–F4 are available to the host. **F6 → F4 → Y** clears the screen and resets the decoder without hanging up.

During a live session, press **Ctrl+CODE** to cycle CP437 → ASCII → M100 → UTF-8 → CP437. The LCD header shows the active encoding. The change applies to subsequent characters. It leaves the screen and history intact. The shortcut is inactive in PETSCII, local menus and the history viewer.

Use **GRPH** for character entry. Press **Ctrl+GRPH** during a DEC session to switch VT100/VT52 or during a PETSCII session to switch GRPH/MIX. With history enabled, PETSCII can redraw characters received since recording began in the other character set. Return to live view before using either shortcut.

## Character translation

Use an 8-bit serial connection for extended characters. For incoming UTF-8, GTDVI maps selected Latin letters, line drawing, blocks and punctuation to display glyphs. Unsupported characters appear as `?`.

Typed characters and **PASTE** use the same translation. CP437 and PETSCII send the corresponding extended character where available and substitute `?` for unmapped characters. UTF-8 sends a Unicode equivalent or approximation for all 128 extended Model 100 characters. Some characters may look different when the host echoes them back. ASCII and M100 pass extended keyboard bytes through unchanged. Terminal replies, file transfers and save formats are unaffected.

For a Unix session, try VT100 with UTF-8 (profile `2U`). Use `export TERM=vt100` and `stty rows 24 cols 80` for an 80-column session. Check `locale charmap` if accented characters display correctly but typing or editing them fails. Select a UTF-8 locale available on the host before starting the editor.
