#!/usr/bin/env python3
"""Verify 16 local agents concurrently from one isolated viewer profile."""
from concurrent.futures import ThreadPoolExecutor
from contextlib import ExitStack
import json
import os
from pathlib import Path
import socket
import subprocess
import sys
import tempfile
import time


def command(*args, entry="", success=True):
    started = time.monotonic()
    try:
        result = subprocess.run(args, input=entry, capture_output=True, text=True,
                                timeout=20, encoding="utf-8")
    except subprocess.TimeoutExpired:
        raise RuntimeError(f"{args[3:5]} took more than 20 seconds") from None
    if (result.returncode == 0) != success:
        # Report only known categories. Never log codes, IDs or readings.
        known = ("Waiting for first reading", "Machine unavailable", "Incompatible reading",
                 "Could not verify the connection", "Unknown machine", "Invalid reading",
                 "Could not decode private LAN settings", "Cannot read LAN settings safely")
        reason = next((s for s in known if s in result.stderr), "unexpected result")
        elapsed = time.monotonic() - started
        raise RuntimeError(f"{args[3:5]} exited {result.returncode} after {elapsed:.2f}s ({reason})")
    return result.stdout.strip()


def close(agent, child):
    if child.poll() is None:
        try:
            command(*agent, "stop")
            child.wait(timeout=10)
        finally:
            if child.poll() is None:
                child.terminate()
                child.wait(timeout=8)


def check_window(binary, root, disconnect, reconnect):
    """Verify the installed viewer on a private Xvfb display with the original palette."""
    if (sys.platform != "linux" or not os.getenv("DISPLAY")
            or os.getenv("USE_HOSTED_INSTALL") != "github-hosted"
            or os.getenv("GITHUB_ACTIONS") != "true"):
        raise RuntimeError("The window check needs an isolated Linux installer runner")

    def xdo(*args):
        return subprocess.check_output(["xdotool", *args], text=True, timeout=20).strip()

    def expect(count, missing=None):
        # At 1320 x 790 the table holds seven rows. Sample only the green
        # status dots and RAM tracks. Never save the window or log its text.
        expected = [i < count and i != missing for i in range(7)]
        deadline = time.monotonic() + 20
        while time.monotonic() < deadline:
            if app.poll() is not None:
                raise RuntimeError("Fleet window exited unexpectedly")
            pixels = subprocess.check_output(
                ["import", "-window", window, "-crop", "340x500+30+175", "-depth", "8", "rgb:-"],
                timeout=5)
            assert len(pixels) == 340 * 500 * 3

            def live(i):
                y = 6 + i * 73
                pos = 3 * (y * 340 + 7)
                r, g, b = pixels[pos:pos + 3]
                return g > 160 and g > r + 25 and g > b + 15

            def ram_track(i):
                # The filled and unfilled sections are both brighter than
                # the panel background. Missing readings omit the track.
                pos = 3 * ((28 + i * 73) * 340 + 260)
                return sum(pixels[pos:pos + 3]) > 125

            dots = [live(i) for i in range(7)]
            tracks = [ram_track(i) for i in range(7)]
            if dots == tracks == expected:
                return
            time.sleep(.4)
        raise RuntimeError(f"Expected rows {expected}, observed dots {dots} and RAM tracks {tracks}")

    app = subprocess.Popen([binary, "--config", root / "viewer.toml", "--lan",
                            "--no-gpu", "--reduce-motion"])
    try:
        window = xdo("search", "--sync", "--onlyvisible", "--pid", str(app.pid),
                     "--name", "^RustTop$").splitlines()[-1]
        xdo("windowsize", "--sync", window, "1320", "790")
        xdo("windowfocus", window)
        expect(7)
        xdo("key", "--delay", "450", "Page_Down", "Page_Down")
        expect(3)
        xdo("key", "Page_Up")
        expect(7)
        xdo("key", "Page_Up")
        disconnect()
        expect(7, missing=4)  # Local computer, then Desk 0 through Desk 5.
        reconnect()
        expect(7)
        print("LAN_FLEET_WINDOW all three pages, loss and recovery of a single row verified", flush=True)
    finally:
        if app.poll() is None:
            app.terminate()
            app.wait(timeout=10)


def check(binary, root, stack, window=False):
    viewer = [binary, "--config", root / "viewer.toml", "machines"]
    agents, targets, ports = [], [], []
    children = {}

    def start(i):
        host = agents[i]
        proc = subprocess.Popen([*host, "run", "--loopback", "--name", f"Desk {i}",
                                 "--port", ports[i], "--gpu", "off", "--interval", "2"],
                                stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                                stderr=subprocess.DEVNULL)
        stack.callback(close, host, proc)
        children[i] = proc
        for _ in range(50):
            if proc.poll() is not None:
                raise RuntimeError("An isolated agent exited before becoming ready")
            if "Running" in command(*host, "status"):
                return
            time.sleep(.1)
        raise RuntimeError("No agent status")

    def sample(i):
        try:
            data = json.loads(command(*viewer, "read", targets[i]))
        except RuntimeError as error:
            state = "running" if children[i].poll() is None else "exited"
            raise RuntimeError(f"Desk {i} agent {state}. {error}") from None
        assert data["host"]["name"] == f"Desk {i}" and data["host"]["id"] == targets[i]
        assert data["reading"]["ram"] is not None and data["reading"]["cpu"] is not None
        assert data["interval"] == 2 and data["reading"]["gpu"] is None
        return data["serial"]

    for i in range(17):
        agents.append([binary, "--config", root / f"agent-{i}.toml", "agent"])
        with socket.socket() as sock:
            sock.bind(("127.0.0.1", 0))
            ports.append(str(sock.getsockname()[1]))
        start(i)
        receipt = command(*viewer, "pair", "127.0.0.1:" + ports[i],
                          entry=command(*agents[i], "code") + "\n", success=i < 16)
        if i < 16:
            targets.append(receipt.split()[0])
        else:
            assert "0 viewer(s)" in command(*agents[i], "status")
    assert len(set(targets)) == len(command(*viewer, "list").splitlines()) == 16
    print("LAN_FLEET paired 16 profiles and refused a 17th without granting access", flush=True)

    with ThreadPoolExecutor(max_workers=16) as workers:
        first = list(workers.map(sample, range(16)))
        print("LAN_FLEET received 16 concurrent readings", flush=True)
        close(agents[3], children[3])
        command(*viewer, "read", targets[3], success=False)
        assert len(list(workers.map(sample, [i for i in range(16) if i != 3]))) == 15
        print("LAN_FLEET remaining 15 readable while one was offline", flush=True)
        start(3)
        time.sleep(2.2)
        last = list(workers.map(sample, range(16)))
        assert all(a != b for a, b in zip(first, last))
        print("LAN_FLEET all 16 refreshed after an agent restart without re-pairing", flush=True)

    if window:
        check_window(binary, root, lambda: close(agents[3], children[3]), lambda: start(3))


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="RustTop fleet ") as temp, ExitStack() as cleanup:
        check(Path(sys.argv[1]).resolve(), Path(temp), cleanup, "--window" in sys.argv[2:])
