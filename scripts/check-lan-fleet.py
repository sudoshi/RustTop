#!/usr/bin/env python3
"""Verify 16 local agents concurrently from one isolated viewer profile."""
from concurrent.futures import ThreadPoolExecutor
from contextlib import ExitStack
import json
from pathlib import Path
import socket
import subprocess
import sys
import tempfile
import time


def command(*args, entry="", success=True):
    result = subprocess.run(args, input=entry, capture_output=True, text=True,
                            timeout=20, encoding="utf-8")
    if (result.returncode == 0) != success:
        raise RuntimeError(f"Unexpected exit from {args[3:5]} ({result.returncode})")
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


def check(binary, root, stack):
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
        data = json.loads(command(*viewer, "read", targets[i]))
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


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="RustTop fleet ") as temp, ExitStack() as cleanup:
        check(Path(sys.argv[1]).resolve(), Path(temp), cleanup)
