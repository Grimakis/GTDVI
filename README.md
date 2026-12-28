# George’s Terminal for DVI

**GTDVI 0.2.0 · Pre-release for the US TRS-80 Model 100 with 32 KB RAM**

Use a Tandy Disk/Video Interface (DVI) as a 40- or 80-column serial terminal. The monitor shows the remote session. The Model 100 LCD holds the controls, so you can look up a number or browse files while the host keeps sending text.

![The local menu on the Model 100 LCD](images/menu.png)

## First connection

1. **Prepare the ROM.** Use `GTDVI.BX` for REX 4.9 or `GTDVI.ROM` for a fixed socket. Both contain the same 32 KiB image. From a source checkout, run `python3 build.py` to create both files in `dist/`.
2. **[Install the MENU launcher](docs/startup.md).** Back up RAM and close open files first. Loading or unloading Disk BASIC clears BASIC variables.
3. **Start Disk BASIC.** With the DVI ready and the system disk in drive 0, choose **GTDVI → D → Y**. After the restart, choose **GTDVI → T**. Skip the first step if Disk BASIC is already loaded.
4. **Match the host.** The default is DUMB, ASCII, 2400 baud, 8N1, flow control off. Use **F6 → F1** for Mode or set startup defaults in [DIAL.DO](docs/dialing.md). Use **F6 → F6** to dial.

> **Upgrading from 0.1.0?** [Update your book](docs/dialing.md#upgrade-an-existing-book) before dialing. Each non-PET entry now needs an encoding letter. [Update the launcher](docs/startup.md#exit-and-restart) for recovery with the DVI disconnected.

## At the keyboard

| Press | Action |
| --- | --- |
| **F5** | Start recording or review history |
| **F6** | Open the local menu |
| **F7** | Browse, edit or transfer files |
| **F8 → Y** | Close the serial port, discard history and return to MENU |
| **LABEL** | Show or hide the function key strip on the monitor |
| **Ctrl+CODE** | Cycle encodings in a live non-PET session |
| **Ctrl+GRPH** | Switch VT100/VT52 or PET GRPH/MIX in a live session |

Log off the host before exiting. **Unload Disk BASIC with GTDVI → U → Y before opening REXMGR.** Wait for MENU to return.

## Guides

| Guide | What you’ll find |
| --- | --- |
| [Installation and recovery](docs/startup.md) | REX, fixed sockets, power cycles and unloading Disk BASIC without the DVI |
| [Terminal settings](docs/terminal.md) | Emulation, encoding, width, keyboard shortcuts and LABEL |
| [Dial and Book](docs/dialing.md) | Saved hosts, profile codes, serial settings and the [sample book](examples/DIAL.DO) |
| [Serial settings](docs/serial.md) | Choosing flow control, 9600 baud and troubleshooting dropped lines |
| [History, save and print](docs/history.md) | Scrollback, M100 and ASCII documents, printer echo |
| [Files and TEXT](docs/files.md) | RAM, disk drives, copying and editing documents |
| [File transfers](docs/transfers.md) | Uploads, downloads, batches and Unix commands |

Copyright © 2026 George Rimakis. Free to download and run. See the [license](LICENSE.txt) for terms.
