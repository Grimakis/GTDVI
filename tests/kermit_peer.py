"""Run a local C-Kermit peer on a private pseudo-terminal for Rust tests."""
import os
import pty
import select
import subprocess
import sys
import tty

master, slave = pty.openpty()
tty.setraw(slave)
args = [os.environ["TERM_KERMIT"], "-Y", "-q", "-l", str(slave),
        "-b", "2400", "-i", "-V", "-D", "0", *sys.argv[1:]]
with subprocess.Popen(args, pass_fds=[slave], stdin=subprocess.DEVNULL,
                      stdout=subprocess.DEVNULL) as peer:
    os.close(slave)
    try:
        while True:
            ready, _, _ = select.select([master, 0], [], [], 0.1)
            if master in ready:
                try:
                    data = os.read(master, 4096)
                except OSError:
                    break
                if not data:
                    break
                os.write(1, data)
            elif peer.poll() is not None:
                break
            if 0 in ready:
                data = os.read(0, 4096)
                if not data:
                    break
                os.write(master, data)
    finally:
        os.close(master)
        try:
            peer.wait(timeout=2)
        except subprocess.TimeoutExpired:
            peer.kill()
            peer.wait()
    sys.exit(peer.returncode)
