#!/usr/bin/env python3
"""Exercise our own agent and viewer on an isolated, two-endpoint test LAN.

Requires a clean hosted Linux runner. Neither endpoint has an uplink or a
default route, and no RustTop command runs with elevated privileges.
"""
from contextlib import ExitStack
import json
import os
from pathlib import Path
import secrets
import subprocess
import sys
import tempfile
import time


def run(*args, entry=None, expect_success=True):
    result = subprocess.run(args, input=entry or "", capture_output=True, text=True, timeout=25)
    if (result.returncode == 0) != expect_success:
        raise RuntimeError(f"Unexpected exit {result.returncode} from {args[0]}: {result.stderr[:200]}")
    return result.stdout.strip()


def check(binary, root, stack):
    suffix = secrets.token_hex(4)
    left, right = "rta" + suffix, "rtb" + suffix
    admin = ("sudo", "-n", "ip")
    user = run("id", "-un")
    assert user != "root"
    for name in (left, right):
        run(*admin, "netns", "add", name)
        stack.callback(run, *admin, "netns", "delete", name)
    run(*admin, "-n", left, "link", "add", "rt0", "type", "veth", "peer",
        "name", "rt1", "netns", right)
    for name, device, number in [(left, "rt0", 1), (right, "rt1", 2)]:
        run(*admin, "-n", name, "link", "set", "lo", "up")
        run(*admin, "-n", name, "addr", "add", f"10.70.11.{number}/24", "dev", device)
        run(*admin, "-n", name, "link", "set", device, "up")
        assert not run(*admin, "-n", name, "route", "show", "default")

    def rust(name, command):
        return (*admin, "netns", "exec", name, "runuser", "-u", user, "--", binary,
                "--config", root / f"{name}.toml", command)

    host = rust(left, "agent")
    viewer = rust(right, "machines")
    run(*host, "start", "--name", "Lab host", "--network", "--gpu", "off", "--interval", "1")
    stack.callback(run, *host, "stop")
    time.sleep(2)
    expected = "10.70.11.1:9978"
    for _ in range(3):
        found = run(*viewer, "discover")
        if expected in found and "Lab host" in found:
            break
    else:
        raise AssertionError("No RustTop announcement received on the isolated link")
    print("LAN_DISCOVERY RustTop advertised its alias and private address", flush=True)
    target = run(*viewer, "pair", expected, entry=run(*host, "code") + "\n").split()[0]
    frame = json.loads(run(*viewer, "read", target))
    assert frame["host"]["name"] == "Lab host"
    assert frame["reading"]["network"] is not None
    assert frame["reading"]["gpu"] is None
    run(*host, "stop")
    run(*host, "start", "--discovery", "off")
    assert not run(*viewer, "discover")
    assert json.loads(run(*viewer, "read", target))["host"]["id"] == target
    print("LAN_LINK private IPv4 pairing, network readings and silent reconnect passed", flush=True)


if __name__ == "__main__":
    if (sys.platform != "linux" or os.environ.get("GITHUB_ACTIONS") != "true"
            or os.environ.get("RUSTTOP_TEST_RUNNER") != "github-hosted"):
        sys.exit("Requires a clean GitHub-hosted Linux runner")
    with tempfile.TemporaryDirectory(prefix="rusttop-link-") as name, ExitStack() as stack:
        check(Path(sys.argv[1]).resolve(), Path(name), stack)
