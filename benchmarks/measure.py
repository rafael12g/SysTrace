"""Measure a real PTY from spawn to first frame, then per-process cost."""
import argparse
import fcntl
import json
import os
import pathlib
import platform
import pty
import select
import statistics
import struct
import subprocess
import termios
import time

parser = argparse.ArgumentParser()
parser.add_argument("binary", type=pathlib.Path)
parser.add_argument("--seconds", type=int, default=30)
parser.add_argument("--starts", type=int, default=15)
args = parser.parse_args()
binary = args.binary.absolute()


def read_proc(pid, name):
    return {k: int(v.split()[0]) for k, v in
            (line.split(":", 1) for line in pathlib.Path(f"/proc/{pid}/{name}").read_text().splitlines())
            if v.strip() and v.split()[0].isdigit()}


def run(options, duration):
    master, slave = pty.openpty()
    fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 28, 110, 0, 0))
    start = time.monotonic()
    child = subprocess.Popen([binary, *options], stdin=slave, stdout=slave, stderr=slave,
                             env={**os.environ, "TERM": "xterm-256color"})
    try:
        data = b""
        while b"\x1b[28;1H" not in data:
            if not select.select([master], [], [], 4)[0] or child.poll() is not None:
                raise RuntimeError("no complete first frame")
            data += os.read(master, 65536)
        first = time.monotonic()
        if options == ["dashboard", "--interval", "60"]:
            os.write(master, b" ")
        size = len(data)
        while time.monotonic() - first < duration:
            if select.select([master], [], [], max(0, duration - (time.monotonic() - first)))[0]:
                size += len(os.read(master, 65536))
        status = read_proc(child.pid, "status")
        io = read_proc(child.pid, "io")
        os.write(master, b"q")
        _, statuscode, usage = os.wait4(child.pid, 0)
        child.returncode = os.waitstatus_to_exitcode(statuscode)
        assert child.returncode == 0
        elapsed = time.monotonic() - start
        return dict(first_ms=round((first-start)*1000, 3), seconds=round(elapsed, 3),
                    cpu_pct=round((usage.ru_utime + usage.ru_stime)*100/elapsed, 4),
                    rss_kib=status["VmRSS"], peak_kib=status["VmHWM"],
                    voluntary_switches=usage.ru_nvcsw, read_calls=io["syscr"],
                    storage_writes=io["write_bytes"], threads=status["Threads"], tty_bytes=size)
    finally:
        if child.poll() is None:
            child.kill()
            child.wait()
        os.close(slave)
        os.close(master)


times = [run([], 0)["first_ms"] for _ in range(args.starts)]
result = dict(kernel=platform.release(), arch=platform.machine(),
              binary_bytes=binary.stat().st_size, startup_ms=times, median_ms=statistics.median(times))
for name, options in [("overview", []), ("eco", ["--eco"]), ("paused", ["dashboard", "--interval", "60"]),
                      ("processes", ["processes"])]:
    result[name] = run(options, args.seconds)
print(json.dumps(result, indent=2))
