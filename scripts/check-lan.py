#!/usr/bin/env python3
"""Exercise the installed (or built) binary with disposable loopback-only profiles."""
import json
import os
from pathlib import Path
import socket
import subprocess
import sys
import tempfile
import time


def run_checks(binary, root, service=False, tray=False):
    if (service or tray) and os.getenv("GITHUB_ACTIONS") != "true":
        raise RuntimeError("Service and tray checks require a clean Actions runner")
    if service and (sys.platform != "win32" or os.getenv("RUSTTOP_TEST_RUNNER") != "github-hosted"):
        raise RuntimeError("Service checks require the hosted Windows installer test")

    def rust(profile, *args, entry=None, success=True):
        if service and profile == "agent":
            cmd = [binary, "agent", "--system", *args[1:]]
        else:
            cmd = [binary, "--config", root / f"{profile}.toml", *args]
        p = subprocess.Popen(cmd, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                             stderr=subprocess.PIPE, text=True, encoding="utf-8")
        try:
            stdout, stderr = p.communicate(input=entry or "", timeout=20)
        except subprocess.TimeoutExpired:
            # Do not wait for EOF again if a detached process inherited a
            # pipe. The outer finally still stops the disposable agent.
            if p.poll() is None:
                p.kill()
                p.wait(timeout=5)
                raise RuntimeError(f"{args[:2]} did not exit on time") from None
            raise RuntimeError(f"{args[:2]} exited but a child retained a pipe") from None
        # Never print a pairing code or the telemetry payload, even on failure.
        if (p.returncode == 0) != success:
            raise RuntimeError(f"{args[:2]} returned {p.returncode}: {stderr[:250]}")
        return stdout.strip()

    assert "Stopped" in rust("agent", "agent", "status")
    assert not list(root.iterdir())
    assert not rust("viewer", "machines", "list")
    assert not list(root.iterdir())
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        port = str(sock.getsockname()[1])
    addr = "127.0.0.1:" + port

    def agent(*args, **kwargs):
        return rust("agent", "agent", *args, **kwargs)

    def viewer(*args, **kwargs):
        return rust("viewer", "machines", *args, **kwargs)

    def enroll(profile="viewer"):
        code = agent("code")
        assert len(code) == 6 and code.isdigit()
        paired = rust(profile, "machines", "pair", addr, entry=code + "\n")
        assert paired.endswith("Lab machine")
        rust(profile, "machines", "pair", addr, entry=code + "\n", success=False)
        return paired.split()[0]

    try:
        print("LAN_START", "service" if service else "account", "tray" if tray else "headless", flush=True)
        agent("start", "--loopback", "--gpu", "off", "--name", "Lab machine",
              "--interval", "1", "--port", port, "--tray", "on" if tray else "off")
        assert "Local only" in agent("status")
        agent("start", success=False)
        canceled = agent("code")
        agent("cancel")
        viewer("pair", addr, entry=canceled + "\n", success=False)
        first_id = enroll()
        assert first_id in viewer("list")
        data = json.loads(viewer("read", first_id))
        assert data["version"] == 1 and data["interval"] == 1
        assert set(data["host"]) == {"id", "name", "os"}
        r = data["reading"]
        assert set(r) == {"cpu", "ram", "pressure", "gpu", "cpu_temp", "gpu_temp", "network", "storage"}
        assert 0 <= r["cpu"] <= 100 and 0 <= r["ram"] <= 100
        assert r["gpu"] is None and r["gpu_temp"] is None
        assert r["storage"] is None or set(r["storage"]) == {"total", "free"}
        if sys.platform == "darwin":
            assert r["storage"] and 0 <= r["storage"]["free"] <= r["storage"]["total"] > 0
            print("LAN_STORAGE macOS startup disk capacity available")
        assert r["network"] is None or len(r["network"]) == 2
        if sys.platform != "win32":
            for profile in root.glob("*.lan"):
                assert profile.stat().st_mode & 0o077 == 0
                assert (profile / "settings.bin").stat().st_mode & 0o077 == 0
        print("LAN_PAIRED aggregate snapshot, GPU-off, private local state and no process data")
        agent("stop")
        assert "Stopped" in agent("status")
        if service:
            # SCM releases the executable just after the ready lock closes.
            time.sleep(2)
        agent("start", "--loopback")
        assert json.loads(viewer("read", first_id))["host"]["id"] == first_id
        assert "1 viewer(s)" in agent("status")
        enrolled = agent("status").splitlines()[-1].split()[0]
        assert enroll("second") == first_id
        assert "2 viewer(s)" in agent("status")
        agent("revoke", enrolled)
        assert "1 viewer(s)" in agent("status")
        viewer("read", first_id, success=False)
        assert json.loads(rust("second", "machines", "read", first_id))["host"]["id"] == first_id
        enrolled = agent("status").splitlines()[-1].split()[0]
        agent("revoke", enrolled)
        assert "0 viewer(s)" in agent("status")
        viewer("forget", first_id)
        assert not viewer("list")
        assert enroll() == first_id
        assert "1 viewer(s)" in agent("status")
        print("LAN_RESTARTED remembered enrollment, individual revoke, forget and new pairing")
    finally:
        agent("stop")
    assert "Stopped" in agent("status")
    print("LAN_STOPPED", "MSI service" if service else "per-user agent", "on loopback")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="RustTop LAN ") as name:
        run_checks(Path(sys.argv[1]).resolve(), Path(name),
                   "--service" in sys.argv[2:], "--tray" in sys.argv[2:])
