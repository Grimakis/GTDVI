[GTDVI 0.2.0](../README.md) / [All guides](../README.md#guides)

# File transfers

**Send** — Start the receiver on the host. In **F7 Files**, highlight a file and press **F5** or **Enter**. Select the protocol. Use **F4** in Files to type a path or batch list instead.

**Receive** — Press **F7 → F6**, select a protocol and supply a new name or destination when prompted. **Esc** cancels.

![Send protocol choices for a RAM document](../images/protocol.png)

## Send to a Unix host

These examples use the lrzsz and C-Kermit commands available on many shell accounts. Use an eight-bit serial path. Packet transfers need a binary-transparent connection.

| Key | Protocol | Run on the host to receive |
| --- | --- | --- |
| F1 | ASCII text | Open the target editor or message entry prompt |
| F2 | XMODEM | `rx test.do` for checksum or `rx -c test.do` for CRC |
| F3 | XMODEM-1K | `rx -c test.do` |
| F4 | YMODEM | `rb` |
| F5 | ZMODEM | `rz` |
| F6 | Kermit | `kermit -i -V -r` |

**Stuck at Blocks 0000?** Give `rx` a new destination filename. For XMODEM-1K include `-c` so the receiver requests CRC. XMODEM can pad the last block. YMODEM, ZMODEM and Kermit preserve names and exact file lengths.

## Text and batches

- **ASCII** sends a .DO file at normal speed or with a short pause between lines. On receive, wait for **Receiving** before starting the sender. **Enter** or an incoming Ctrl-Z ends and saves the text.
- **Batch sends** with YMODEM, ZMODEM and Kermit accept up to four paths, for example `RAM:NOTE.DO,0:DEMO.BA,1:GAME.CO`. A bare name defaults to RAM on send. An omitted extension means .DO.
- **Batch receives** use one destination. Incoming names must have one to six letters or digits and a supported extension. .TXT becomes .DO. If a later file fails, earlier completed files remain saved.

## ZMODEM

- **ZMODEM at 9600 baud** can receive directly into RAM while space permits. For disk receives, select **RTS/CTS** in **F6 → F1 → F5** with an RTS/CTS cable and a host that honors hardware flow control. On a three-wire connection, use `sz -b -w 1024 filename` on the sending host to wait for acknowledgments. Unrestricted disk transfers can lose bytes and require retries.
- **ZMODEM** can prompt automatically when the host starts a send. Choose Receive, then give a local filename for one file or leave it blank and press **Enter** for a batch. If the prompt does not appear, use **F7 → F6 → F5**.

## File formats

Use .DO for text listings, .BA for tokenized BASIC and .CO for native machine code including its six-byte header. Received programs never run automatically.

See [serial settings](serial.md) and [Files and TEXT](files.md).
