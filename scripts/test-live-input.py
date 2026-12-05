"""PTY regression for interactive display, editing, and raw history (Linux)."""

import errno
import fcntl
import os
from pathlib import Path
import pty
import re
import select
import signal
import struct
import sys
import tempfile
import termios
import time
from contextlib import contextmanager


SGR = re.compile(rb"\x1b\[[0-9;]*m")
PROMPT = b">> \r\x1b[3C"


@contextmanager
def terminal(executable, home, ascii_only=False):
    env = {
        "TERM": "xterm",
        "HOME": home,
        "XDG_CACHE_HOME": home,
        "XDG_CONFIG_HOME": home,
        "KALKER_PORTABLE": "0",
    }
    if ascii_only:
        env["KALKER_ASCII_INPUT"] = "1"
    pid, fd = pty.fork()
    if pid == 0:
        fcntl.ioctl(0, termios.TIOCSWINSZ, struct.pack("HHHH", 24, 19, 0, 0))
        os.execve(executable, [executable, "--lang", "en"], env)
    try:
        yield fd
    finally:
        os.close(fd)
        try:
            os.kill(pid, signal.SIGTERM)
        except ProcessLookupError:
            pass
        _, status = os.waitpid(pid, 0)
        if os.WIFEXITED(status) and os.WEXITSTATUS(status) != 0:
            raise AssertionError(f"Kalker exited with status {status}")


def expect(fd, phrase):
    target = phrase.encode() if isinstance(phrase, str) else phrase
    data = b""
    until = time.monotonic() + 8
    while target not in SGR.sub(b"", data):
        if not select.select([fd], [], [], max(0, until - time.monotonic()))[0]:
            raise AssertionError(f"Expected {target!r}; terminal sent {data!r}")
        try:
            data += os.read(fd, 65536)
        except OSError as error:
            if error.errno == errno.EIO:
                raise AssertionError(f"Kalker closed before {target!r}; output {data!r}") from error
            raise
    return SGR.sub(b"", data)


def test(executable, home):
    with terminal(executable, home) as fd:
        expect(fd, PROMPT)
        os.write(fd, b"10^-2")
        expect(fd, ">> 10⁻²\r\x1b[7C")
        os.write(fd, b"\x1b[D\x1b[D")
        expect(fd, ">> 10^-2\r\x1b[6C")
        os.write(fd, b"\r")
        expect(fd, PROMPT)
        os.write(fd, b"log_2(8)")
        expect(fd, ">> log₂(8)\r\x1b[10C")
        os.write(fd, b"\r")
        expect(fd, PROMPT)
        os.write(fd, b"1101_2")
        expect(fd, ">> 1101₂\r\x1b[8C")
        os.write(fd, b"\r")
        expect(fd, PROMPT)

        # This expression wraps at 19 columns. Move left and edit the exponent.
        prefix = "1+" * 8 + "10"
        os.write(fd, (prefix + "^23").encode())
        expect(fd, prefix + "²³\r\x1b[4C")
        os.write(fd, b"\x1b[D\x7f4")
        expect(fd, prefix + "⁴³\r\x1b[3C")
        os.write(fd, b"\r")
        expect(fd, PROMPT)
        os.write(fd, b":history\r")
        history = expect(fd, PROMPT).decode()
        for source in ["10^-2", "log_2(8)", "1101_2", prefix + "^43"]:
            assert source + "  →  " in history, history

        # Existing function completion still edits the real buffer.
        os.write(fd, b"zeta\t")
        expect(fd, ">> ζ()")
        os.write(fd, b"2\r")
        expect(fd, "π²/6")
        os.write(fd, b"exit\r")
        until = time.monotonic() + 8
        while select.select([fd], [], [], max(0, until - time.monotonic()))[0]:
            try:
                if not os.read(fd, 65536):
                    break
            except OSError as error:
                if error.errno != errno.EIO:
                    raise
                break
        else:
            raise AssertionError("Kalker did not exit")

    saved = (Path(home) / "kalker" / "history-results.tsv").read_text(encoding="utf-8")
    for source in ["10^-2", "log_2(8)", "1101_2", prefix + "^43"]:
        assert any(row.startswith(source + "\t") for row in saved.splitlines()), saved

    with terminal(executable, home, ascii_only=True) as fd:
        expect(fd, PROMPT)
        os.write(fd, b"10^2")
        output = expect(fd, ">> 10^2\r\x1b[7C")
        assert "10²".encode() not in output


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as home:
        test(str(Path(sys.argv[1]).resolve()), home)
    print("Live input: cursor, wrap, history, completion, and ASCII opt-out passed")
