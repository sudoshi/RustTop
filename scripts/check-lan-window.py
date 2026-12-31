#!/usr/bin/env python3
"""Run on an isolated Xvfb display. Only the two temporary local profiles share."""
from pathlib import Path
import os
import socket
import subprocess
import sys
import tempfile
import time


def test_window(binary, root):
    host = [binary, "--config", root / "host.toml", "agent"]
    viewer = [binary, "--config", root / "viewer.toml"]
    agent = [*viewer, "agent"]
    machines = [*viewer, "machines"]

    def command(*args, entry=None):
        result = subprocess.run(args, input=entry, capture_output=True, text=True, timeout=25)
        if result.returncode:
            # Neither the invitation nor the snapshot is suitable for CI logs.
            raise RuntimeError(f"Unexpected exit from {args[0]} ({result.returncode})")
        return result.stdout.strip()

    def until(message, check):
        for _ in range(50):
            if app.poll() is not None:
                raise RuntimeError("Dashboard exited unexpectedly")
            if check():
                print("LAN_UI", message, flush=True)
                return
            time.sleep(.25)
        raise RuntimeError(f"Timed out waiting for {message}")

    def key(k):
        command("xdotool", "key", k)
        time.sleep(.5)

    def enter(value):
        command("xdotool", "type", "--delay", "120", "--file", "-", entry=value)
        time.sleep(.5)
        key("Return")

    with socket.socket() as first, socket.socket() as second:
        first.bind(("127.0.0.1", 0))
        second.bind(("127.0.0.1", 0))
        port, local = [str(s.getsockname()[1]) for s in (first, second)]
    app = None
    try:
        for profile, number, alias in [(host, port, "Test host"), (agent, local, "Test viewer")]:
            command(*profile, "start", "--loopback", "--port", number, "--name", alias, "--gpu", "off")
        command(*agent, "stop")
        app = subprocess.Popen([*viewer, "--lan", "--no-gpu", "--reduce-motion"])
        win = command("xdotool", "search", "--sync", "--onlyvisible", "--pid", str(app.pid),
                      "--name", "^RustTop$").splitlines()[-1]
        command("xdotool", "windowfocus", win)
        time.sleep(4)
        geometry = dict(line.split("=") for line in command("xdotool", "getwindowgeometry",
                                                          "--shell", win).splitlines())
        w, h = int(geometry["WIDTH"]), int(geometry["HEIGHT"])
        zoom = min(w / 1320, h / 790)

        def click(x, y):
            command("xdotool", "mousemove", "--window", win, str(round(x)), str(round(y)), "click", "1")
            time.sleep(.7)

        key("2")
        click(w * .75, 220 * zoom)
        enter("127.0.0.1:" + port)
        enter(command(*host, "code"))
        until("paired through Add machine", lambda: "Test host" in command(*machines, "list"))
        time.sleep(3)
        key("t")
        key("4")
        click(w / 2 - 110 * zoom, 190 * zoom)
        key("Escape")
        assert "Test host" in command(*machines, "list")
        click(w / 2 - 110 * zoom, 190 * zoom)
        click(w - 100 * zoom, h - 47 * zoom)
        until("cancel then confirm Forget", lambda: not command(*machines, "list"))
        key("3")
        click(w / 2 - 135 * zoom, 104 * zoom)
        until("sharing on", lambda: "Running" in command(*agent, "status"))
        time.sleep(1)
        click(w / 2 - 135 * zoom, 104 * zoom)
        until("sharing off", lambda: "Stopped" in command(*agent, "status"))
        time.sleep(1)
        key("F3")
        key("F2")
        until("returned to local dashboard", lambda: "Memory:" in command("xclip", "-selection", "clipboard", "-o"))
    finally:
        if app is not None and app.poll() is None:
            app.terminate()
            app.wait(timeout=10)
        for profile in (agent, host):
            command(*profile, "stop")


if __name__ == "__main__":
    if os.environ.get("GITHUB_ACTIONS") != "true" or not os.environ.get("DISPLAY"):
        sys.exit("This GUI test needs an isolated CI display")
    with tempfile.TemporaryDirectory(prefix="rusttop-ui-") as temp:
        test_window(Path(sys.argv[1]).resolve(), Path(temp))
