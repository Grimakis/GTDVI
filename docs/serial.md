[GTDVI 0.2.0](../README.md) / [All guides](../README.md#guides)

# Serial performance and flow control

Use **F6 → F1 → F5** to cycle the flow setting. **Enter** applies it for the session. Set the last character of [STAT in DIAL.DO](dialing.md#serial-settings) to make it the startup preference. Match the speed, framing and flow control at both ends.

| Setting | 9600 baud | Behavior |
| --- | --- | --- |
| D | `88N1D` | No flow control |
| E | `88N1E` | Software XON/XOFF. PETSCII temporarily uses D and skips E in the picker. |
| H | `88N1H` | Experimental RTS/CTS. Requires a full handshake cable and a cooperative peer. |

At 9600 baud, use RTS/CTS when the cable carries both signals and the peer honors them. On a three-wire connection, use XON/XOFF for text if the peer supports it. If neither is available, try 4800 or 2400 baud. Long runs of short lines can overload the display even when ordinary text looks fine.

## PETSCII

PETSCII uses the XON and XOFF characters for cursor movement. Turn off software flow control on the modem or adapter too. For continuous output at 9600 baud, use RTS/CTS if available. Otherwise try `78N1D` (4800 baud) or `68N1D` (2400 baud).

## Troubleshooting

- **Missing lines or broken graphics** — Confirm the active LCD setting. Make sure the modem or serial adapter actually pauses when requested. Try a lower baud rate.
- **Typing stalls with H selected** — Check CTS and the cable. **Shift+Break** can interrupt a blocked send.
- **Transfers stall** — Check for a binary-transparent path. See [file transfers](transfers.md) for ZMODEM windowing and other protocol settings.
