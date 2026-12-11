"""Exercise the release executable in a PTY without touching user processes."""
import fcntl
import os
import pty
import select
import signal
import struct
import subprocess
import termios
import time
from pathlib import Path
import tempfile


def size(fd, w, h):
    fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack("HHHH", h, w, 0, 0))


def session(home, color):
    m, s = pty.openpty()
    size(s, 100, 25)
    old = termios.tcgetattr(s)
    env = {"HOME": home, "TERM": "xterm-256color"}
    if not color:
        env["NO_COLOR"] = "1"
    child = subprocess.Popen(["target/release/systrace", "--interval", "60"], env=env, stdin=s, stdout=s)

    def check(key, text):
        if key:
            os.write(m, key)
        data = b""
        end = time.monotonic() + 2
        while text not in data and time.monotonic() < end:
            if select.select([m], [], [], 0.1)[0]:
                data += os.read(m, 65536)
        assert text in data, text
        assert (b"\x1b[38;2" in data) == color
    try:
        check(None, b"OVERVIEW")
        check(b"2", b"PROCESSES")
        check(b"/", b"Search")
        check(b"systrace", b"/systrace")
        check(b"\r", b"help")
        check(b"g", b"COVERAGE")
        check(b"t", b"PID")
        check(b"k", b"SIGTERM")
        check(b"n", b"Cancelled")
        check(b"3", b"ENERGY LAB")
        check(b"4", b"NETWORK")
        check(b"?", b"switch page")
        check(b"?", b"INTERFACE")
        check(b" ", b"PAUSED")
        size(s, 34, 5)
        child.send_signal(signal.SIGWINCH)
        check(None, b"Resize")
        if color:
            os.write(m, b"q")
        else:
            child.terminate()
        assert child.wait(timeout=2) == 0
        assert old == termios.tcgetattr(s)
    finally:
        if child.poll() is None:
            child.kill()
            child.wait()
        os.close(m)
        os.close(s)


with tempfile.TemporaryDirectory() as home:
    for color in (True, False):
        session(home, color)
    config = Path(home) / ".config/systrace/config.json"
    config.parent.mkdir(parents=True)
    config.write_text("{}")
    config.chmod(0)
    if os.getuid() != 0:
        result = subprocess.run(["target/release/systrace", "config"], env={"HOME": home}, capture_output=True)
        assert result.returncode == 1 and b"Permission denied" in result.stderr
print("PTY navigation, cancellation, resize, color and terminal restoration passed")
