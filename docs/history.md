[GTDVI 0.2.0](../README.md) / [All guides](../README.md#guides)

# History, save and print

## Record and review

Recording starts off. Press **F5** and choose **F1** for a single screen, **F2** for 4 KiB or **F3** for 8 KiB. Recording begins with the current display. Press **F5** again to freeze the view.

![History viewer with the current row range and page controls](../images/history.png)

| In history | Action |
| --- | --- |
| Up / Down | Move one line |
| Left / Right | Move one page |
| F1 / F2 | Oldest / newest page |
| F3 → Y | Clear older rows and resume recording |
| F4 → Y | Turn recording off and release RAM |
| F5 or Esc | Return to the updated live screen |
| F6 / F7 | Print / save the displayed page without losing your place |

While you browse, incoming text updates the live screen in RAM. Lines that scroll off during this interval are lost. Recording resumes when you return live.

Return to live view to change PET GRPH/MIX with **Ctrl+GRPH**. Changing width or crossing between PET and non-PET modes clears recorded history.

## Save or print

From the live terminal use **F6 → F2** to save or **F6 → F3** to print. In either menu choose **F1** for the current screen or **F2** for retained history followed by the screen. You can capture the current screen even with recording off.

![Save prompt with the M100 format selected](../images/savepage.png)

**Save** writes a new DVI document. Type a name such as `0:SCREEN.DO` or `1:LOG` and press **Enter**. At the filename prompt **F1** switches between **M100** (the default, previously called Native) and **ASCII** (portable 7-bit text). M100 preserves the Model 100 character codes for the displayed glyphs. Neither format captures the original serial stream. The selection and filename survive a failed save.

**Print** uses the parallel port. **F3** in the Print menu toggles live echo. Echo prints decoded text as it arrives, including text the host later overwrites. Use a screen print for a redrawn BBS menu. A **P** on the LCD means echo is active. **!** means echo stopped because the printer or terminal could not keep up.

Both operations preserve indentation and blank rows, trim trailing spaces and use CRLF. They omit inverse video, the cursor and key labels. ASCII output renders lines, corners and blocks with `-`, `|`, `+` and `#`. Other unsupported glyphs become `?`.

## Limits

- With the 1983 DVI system disk, text already on screen when recording starts loses its inverse highlighting in history.
- History, editing and file operations share free RAM. If an operation reports insufficient memory, save needed history and release it with **F5 → F4 → Y** while recording.
- Pause the host before a long print or disk operation. A slow printer or heavy incoming traffic can stop a print job partway through.
