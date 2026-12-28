[GTDVI 0.2.0](../README.md) / [All guides](../README.md#guides)

# Installation and recovery

Use a US Model 100 with 32 KB RAM, a DVI with a system disk, and either REX 4.9 or a fixed option ROM socket. Back up RAM, close files and start with Disk BASIC unloaded. Loading or unloading Disk BASIC clears BASIC variables.

## Install the launcher

**REX 4.9** — Put `GTDVI.BX` in the TPDD directory. In the REXMGR ROM group, select a free slot, press **F2** and enter `GTDVI`. Highlight GTDVI and press **Enter** to run the ROM. Choose **L** to add the GTDVI launcher to MENU. At MENU press **Ctrl-X → Y** to disable REX hooks.

**Fixed socket** — With GTDVI selected, enter `CALL 63012` in BASIC and choose **L** to install the launcher.

## Start a session

With the DVI ready and the system disk in drive 0, choose **GTDVI → D → Y**. After the restart, choose **GTDVI → T**. Once Disk BASIC is loaded, only the second step is needed.

![GTDVI switcher showing DUMB and STAT 68N1D](../images/start.png)

## Exit and restart

GTDVI keeps the Model 100 awake while you use the switcher, terminal and built-in TEXT editor. This prevents an idle shutdown from interrupting a REX session. Exit to MENU to resume normal automatic power-off and conserve battery power.

Log off the host and save any history you need. **F8 → Y** closes the serial port, discards history and returns to MENU. An external modem may remain connected. Disk BASIC stays resident.

> **Unload Disk BASIC before running REXMGR.** Select **GTDVI → U → Y** and wait for MENU. Opening REXMGR first can overwrite Disk BASIC hooks.

After a power cycle, choose **GTDVI** first, even if the ROM name has disappeared. From the Model 100 LCD, **U → Y** unloads Disk BASIC even when the DVI is disconnected. Starting Disk BASIC or the terminal still requires the DVI.

If you installed an older MENU launcher, update it to enable disconnected recovery when the REX bank is lost. With Disk BASIC unloaded and the new GTDVI ROM selected, remove the old launcher with `KILL "GTDVI"` in BASIC, enter `CALL 63012` and choose **L**.

| What you see | What to do |
| --- | --- |
| Start terminal | Press **T**. |
| No GTDVI ROM and Unload Disk BASIC | The RAM launcher can still unload Disk BASIC. Press **U → Y** and wait for MENU. |
| No GTDVI ROM and Pick ROM | From plain BASIC with Disk BASIC unloaded, select the ROM again. |
| Blocked | Check the DVI, HIMEM and resident extensions. Avoid forcing a boot or using CALL 63012 to search for a ROM. GTDVI cannot repair overwritten hooks. |

To reselect the ROM after unloading, press **Enter** on GTDVI in REXMGR. Press **Q** to return to MENU, then **Ctrl-X → Y**. Start Disk BASIC and the terminal as above.

Next, [choose terminal settings](terminal.md) or [configure a saved host](dialing.md).
