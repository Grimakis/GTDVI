[GTDVI 0.2.0](../README.md) / [All guides](../README.md#guides)

# Files and TEXT

**F7** lists native `.DO`, `.BA` and `.CO` files in directory order. Choose **F1** for RAM, **F2** for drive 0 or **F3** for drive 1. The arrows follow the grid. Left and right turn pages at the edges. Press **F7** again to reread the directory after changing disks.

Incoming text stays visible while you browse Files or Book. Automatic ZMODEM prompts are disabled until you close the picker.

![RAM files on the Model 100 LCD](../images/files.png)

## Manage a file

Highlight a file and press **M** to manage it.

| Key | Operation |
| --- | --- |
| **F1** Copy | Select a destination. Press Enter to keep the name on a different device or give the copy a new name. |
| **F2** Rename | Enter one to six letters or digits. The extension stays the same. |
| **F3** Delete | Check the device and name. Only **Y** deletes the file. |
| **F4** Edit | Open a RAM or disk `.DO` in the Model 100 TEXT editor. |

For example, **M → F1 → F2 → Enter** copies a selected RAM file to drive 0. You can copy files between disks even when they are larger than free RAM. Existing destinations are protected. Keep the disk mounted until the operation finishes.

## Edit a document

Highlight a `.DO` and press **M → F4**. On either disk, press **N** from Files to start a blank document. Use Find, Select, Cut, Copy and Paste as usual. TEXT's own Load and Save commands are disabled.

### RAM documents

TEXT edits the original file in place. **F8** finishes the edit and returns to Files. A warm reset while typing returns to MENU and can keep your changes. There is no undo copy.

**Avoid resetting during an edit.** Opening a document, pressing F8 and using Cut, Copy or Paste can move other files in RAM. A reset during a move can damage those files, including the GTDVI launcher, even if MENU looks normal.

If you see **Unsafe TEXT boundary**, GTDVI left the document untouched. Press **F8** to go back to Files. Use **M → F1 Copy → F1 RAM** and give the copy a new name. Edit the copy. You can also copy to disk if RAM is tight. Opening the original from MENU can damage the next file.

### Disk documents

F8 opens **Save As** on the same drive. The original base name is filled in. Use Backspace to change it, or enter one to six letters or digits for a new document. GTDVI supplies `.DO`.

- Press **Enter** with a new name to keep both versions. GTDVI refuses to overwrite another file.
- Keep the original name and press **Enter**, then **Y** to replace it. **F8** at the confirmation returns to Save As.
- To abandon the edit, press **F8** or **Esc** in Save As, then **Y**.
- If a write fails, press **F8** to try a new name. Wait for **Saved to** before removing the disk.

The disk editor has a temporary clipboard. A warm reset before saving loses the disk edits and leaves the original alone. Replacing a document needs enough free disk space for the entire new version.

**Do not reset or power off during a disk save.** Interrupting a save can damage the disk. Keep a backup of important files.

If you see **DVI disk changed or invalid**, check that the correct disk is mounted before retrying. Use a different disk if the error persists.

Edit when the host is quiet. The port stays open, but incoming text can be lost while TEXT is active.

See also [file transfers](transfers.md) and [freeing history memory](history.md#limits).
