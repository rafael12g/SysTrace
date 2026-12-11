"""Render actual PTY frames. Only the overview and power pages may be captured."""
import fcntl
import os
from pathlib import Path
import pty
import re
import select
import struct
import subprocess
import termios
import time
from PIL import Image, ImageDraw, ImageFont

width, height = 108, 27
font = ImageFont.truetype(os.environ.get("MONO_FONT", "/usr/share/fonts/jetbrains-mono-fonts/JetBrainsMono-Regular.otf"), 18)
master, slave = pty.openpty()
fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", height, width, 0, 0))
child = subprocess.Popen(["target/release/systrace", "--interval", "1", "--theme", "midnight"],
                         env={**os.environ, "TERM": "xterm-256color"}, stdin=slave, stdout=slave)
screen = [[] for _ in range(height)]
frames = []


def capture():
    data = b""
    while select.select([master], [], [], 0.06)[0]:
        data += os.read(master, 65536)
    for row, payload in re.findall(r"\033\[(\d+);1H(.*?)\033\[K", data.decode()):
        cells = []
        color = "white"
        for token in re.split(r"(\033\[[0-9;]+m)", payload):
            if token.startswith("\033[38;2;"):
                color = tuple(int(c) for c in token[7:-1].split(";"))
            elif not token.startswith("\033"):
                cells.extend((c, color) for c in token)
        screen[int(row)-1] = cells
    assert "SYS/TRACE" in "".join(c for c, _ in screen[0])
    image = Image.new("RGB", (width * 11 + 42, height * 26 + 42), "#0b121e")
    draw = ImageDraw.Draw(image)
    for y, row in enumerate(screen):
        for x, (c, color) in enumerate(row):
            draw.text((21 + x * 11, 21 + y * 26), c, font=font, fill=color)
    frames.append(image)
    return image


try:
    for i in range(13):
        if i == 8:
            os.write(master, b"3")
        if i == 12:
            os.write(master, b"1")
        time.sleep(1.02)
        frame = capture()
        if i in (7, 11):
            frame.save(Path("assets") / ("overview.png" if i == 7 else "energy.png"))
    frames[0].save("assets/session.gif", save_all=True, append_images=frames[1:], duration=1050, loop=0)
finally:
    os.write(master, b"q")
    child.wait(timeout=3)
    os.close(master)
    os.close(slave)
