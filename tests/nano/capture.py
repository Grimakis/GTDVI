"""Record GNU nano 8.3 in an 80x24 Unix PTY for the GTDVI replay."""
import argparse
import fcntl
import os
from pathlib import Path
import pty
import select
import struct
import subprocess
import tempfile
import termios


def capture(binary, directory, term):
    master, slave = pty.openpty()
    fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 24, 80, 0, 0))
    env = dict(os.environ, TERM=term, LC_ALL="C", HOME=directory)
    proc = subprocess.Popen(
        [binary, "-I", "notes.txt"], stdin=slave, stdout=slave, stderr=slave,
        cwd=directory, env=env,
    )

    def update(key=b""):
        if key:
            os.write(master, key)
        data = bytearray()
        while select.select([master], [], [], 0.08 if data else 3)[0]:
            data.extend(os.read(master, 65536))
        if not data or proc.poll() is not None:
            raise RuntimeError(f"nano failed to redraw on {term}: {data!r}")
        return bytes(data)

    try:
        # Ctrl-N/P move down/up. Ctrl-V pages forward. Fold cursor-only
        # movements into setup and reposition so they never enter the means.
        opening = update() + b"".join(update(b"\x0e") for _ in range(19))
        steps = [opening]
        steps.extend(update(b"\x0e") for _ in range(5))
        steps.append(b"".join(update(b"\x10") for _ in range(19)))
        steps.extend(update(b"\x10") for _ in range(4))
        steps.append(update(b"\x16"))
        return steps
    finally:
        if proc.poll() is None:
            os.write(master, b"\x18")
            try:
                proc.wait(timeout=1)
            except subprocess.TimeoutExpired:
                proc.kill()
                proc.wait()
        os.close(slave)
        os.close(master)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("nano", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    args.output.mkdir(exist_ok=True, parents=True)
    with tempfile.TemporaryDirectory() as directory:
        body = "The quick brown fox jumps over the lazy dog. 0123456789 ABCDEFGHIJKL"
        lines = []
        for i in range(1, 201):
            offset = i % len(body)
            lines.append(f"{i:03} {body[offset:]}{body[:offset]}\n")
        Path(directory, "notes.txt").write_text("".join(lines))
        for term in ("vt100", "ansi"):
            steps = capture(args.nano.resolve(), directory, term)
            (args.output / f"{term}.hex").write_text("".join(b.hex() + "\n" for b in steps))


if __name__ == "__main__":
    main()
