#!/usr/bin/env python3
"""Test sign-in registration, its command, persistent Stop and removal.

On macOS uses a disposable home. On Linux substitutes a private systemctl
recorder. Only a clean hosted Windows runner may test its HKCU Run entry.
"""
from pathlib import Path
import os
import plistlib
import shlex
import socket
import subprocess
import sys
import tempfile
import time


def run(binary, home):
    env = dict(os.environ, HOME=str(home), XDG_CONFIG_HOME=str(home / ".config"),
               APPDATA=str(home / "AppData"))
    agent = [str(binary), "agent"]
    if sys.platform == "win32":
        if env.get("RUSTTOP_TEST_RUNNER") != "github-hosted" or env.get("GITHUB_ACTIONS") != "true":
            raise RuntimeError("Windows startup checks require a clean hosted runner")
        import winreg
        key = r"Software\Microsoft\Windows\CurrentVersion\Run"

        def registered():
            try:
                with winreg.OpenKey(winreg.HKEY_CURRENT_USER, key) as entry:
                    return winreg.QueryValueEx(entry, "RustTop LAN")[0]
            except FileNotFoundError:
                return None
        if registered() is not None:
            raise RuntimeError("Refusing to change an existing agent startup setting")
    elif sys.platform == "darwin":
        path = home / "Library/LaunchAgents/io.github.sudoshi.RustTop.Agent.plist"
    elif sys.platform == "linux":
        path = home / ".config/systemd/user/rusttop-agent.service"
        manager = home / "systemctl"
        manager.write_text('#!/bin/sh\nprintf "%s\\n" "$*" >> "$HOME/calls"\n'
                           'if [ "$2" = "enable" ] && [ -e "$HOME/fail" ]; then exit 1; fi\n')
        manager.chmod(0o700)
        env["PATH"] = str(home) + os.pathsep + env["PATH"]
    else:
        raise RuntimeError("Unsupported platform")

    def call(*args, success=True):
        p = subprocess.run([*agent, *args], env=env, capture_output=True,
                           encoding="utf-8", timeout=20)
        if (p.returncode == 0) != success:
            raise RuntimeError(f"{args} failed: {p.stderr[:200]}")
        return p.stdout

    def ready():
        for _ in range(40):
            if "Running" in call("status"):
                return
            time.sleep(.25)
        raise RuntimeError("Agent did not become ready")

    def terminate_owned(process):
        if process is not None and process.poll() is None:
            process.terminate()
            process.wait(timeout=8)

    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        port = str(sock.getsockname()[1])
    launched = None
    foreground = None
    try:
        call("autostart", "on", success=False)
        foreground = subprocess.Popen([*agent, "run", "--loopback", "--port", port, "--gpu", "off"],
                                      env=env, stdin=subprocess.DEVNULL)
        ready()
        if sys.platform == "linux":
            (home / "fail").touch()
            call("autostart", "on", success=False)
            assert not path.exists()
            (home / "fail").unlink()
        call("autostart", "on")
        assert "sign-in on" in call("status")
        if sys.platform == "darwin":
            plist = plistlib.loads(path.read_bytes())
            assert plist["RunAtLoad"] and plist["Label"] == "io.github.sudoshi.RustTop.Agent"
            assert plist["ProgramArguments"] == [*agent, "login"]
        elif sys.platform == "linux":
            launch = next(s for s in path.read_text().splitlines() if s.startswith("ExecStart="))
            assert shlex.split(launch.split("=", 1)[1]) == [*agent, "login"]
            assert "--user enable rusttop-agent.service" in (home / "calls").read_text()
        else:
            assert registered().lower() == f'"{binary}" agent login'.lower()
        # Simulate a session ending while enabled. Launch the registered
        # command manually, without asking the real account to log out.
        terminate_owned(foreground)
        assert "Stopped" in call("status")
        launched = subprocess.Popen([*agent, "login"], env=env, stdin=subprocess.DEVNULL)
        if sys.platform == "win32":
            assert launched.wait(timeout=12) == 0
        ready()
        assert "Local only" in call("status")
        call("stop")
        assert launched.wait(timeout=12) == 0
        call("login")
        assert "Stopped" in call("status")
        call("autostart", "off")
        assert "sign-in off" in call("status")
        if sys.platform == "win32":
            assert registered() is None
        else:
            assert not path.exists()
        if sys.platform == "linux":
            assert "--user disable rusttop-agent.service" in (home / "calls").read_text()
        print("LAN_STARTUP registered, started manually, stayed stopped after opt-out and unregistered")
    finally:
        terminate_owned(foreground)
        terminate_owned(launched)
        call("stop")
        call("autostart", "off")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="RustTop startup ") as root:
        run(Path(sys.argv[1]).resolve(), Path(root).resolve())
