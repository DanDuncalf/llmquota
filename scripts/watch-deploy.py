#!/usr/bin/env python3
"""Watch a GitHub branch and redeploy LLMQuota locally on every new commit.

Run in a focused console window:
    py -3 scripts/watch-deploy.py

Checks origin every 60s (default) or immediately when Enter is pressed.
On a new commit: pull -> kill all servers/clients -> release rebuild -> relaunch
the daemon and all native clients. Flags: --branch, --interval, --once, --force.
"""
import argparse
import datetime
import json
import os
import subprocess
import sys
import time
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BIN = ROOT / "bin"
DATA = ROOT / "data"
EXE = ".exe" if os.name == "nt" else ""
SERVER_PROCS = ["llmquotad"]
CLIENT_PROCS = ["llmquota-egui", "llmquota-imgui", "llmquota-blood"]
ALL_PROCS = SERVER_PROCS + CLIENT_PROCS


def say(msg):
    stamp = datetime.datetime.now().strftime("%Y-%m-%d %H:%M:%S")
    print(f"[{stamp}] {msg}", flush=True)


def run(cmd, cwd=ROOT, check=False):
    return subprocess.run(cmd, cwd=cwd, text=True, capture_output=True, check=check)


def run_live(cmd, cwd=ROOT):
    proc = subprocess.Popen(
        cmd,
        cwd=cwd,
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        text=True,
        bufsize=1,
    )
    for line in proc.stdout:
        print(line, end="", flush=True)
    return proc.wait()


def git(*args, check=False):
    r = run(["git", *args], check=check)
    return r.stdout.strip(), r.stderr.strip(), r.returncode


def current_branch():
    out, err, code = git("rev-parse", "--abbrev-ref", "HEAD")
    if code != 0 or out in ("", "HEAD"):
        raise RuntimeError(f"cannot determine branch (detached HEAD?): {err or out}")
    return out


def remote_sha(branch):
    out, err, code = git("ls-remote", "origin", f"refs/heads/{branch}")
    if code != 0:
        raise RuntimeError(f"git ls-remote failed: {err or out}")
    if not out:
        raise RuntimeError(f"branch '{branch}' not found on origin")
    return out.split()[0]


def local_head():
    out, _, _ = git("rev-parse", "HEAD")
    return out


def pull(branch):
    say(f"Pulling origin/{branch}...")
    _, _, code = git("fetch", "origin", branch)
    if code != 0:
        say(f"FAIL: git fetch origin {branch} failed")
        return False
    code = run_live(["git", "pull", "--ff-only", "origin", branch])
    if code != 0:
        say("FAIL: git pull --ff-only failed (uncommitted local changes or divergence?). Leaving running apps alone.")
        return False
    say(f"Pulled to {local_head()[:10]}")
    return True


def kill_all():
    say("Stopping all running servers and clients...")
    for name in ALL_PROCS:
        subprocess.run(
            ["taskkill", "/IM", f"{name}{EXE}", "/T", "/F"] if os.name == "nt" else ["pkill", "-f", name],
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )
    time.sleep(1.5)

    alive = [name for name in ALL_PROCS if running_pids(name)]
    if alive:
        say(f"Processes still alive after first kill, retrying: {', '.join(alive)}")
        for name in alive:
            subprocess.run(
                ["taskkill", "/IM", f"{name}{EXE}", "/T", "/F"] if os.name == "nt" else ["pkill", "-9", "-f", name],
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
            )
        time.sleep(1.5)
    say("All server and client processes stopped.")


def build():
    say("Building release binaries (npm run native:build)...")
    code = run_live(["npm", "run", "native:build"] if os.name != "nt" else ["cmd", "/c", "npm", "run", "native:build"])
    if code != 0:
        say(f"FAIL: build exited with code {code}")
        return False
    say("Build succeeded; all binaries staged into bin/.")
    return True


def daemon_port():
    try:
        return json.loads((DATA / "endpoint.json").read_text()).get("port", 8787)
    except Exception:
        return 8787


def wait_healthy(port, timeout=30):
    deadline = time.monotonic() + timeout
    url = f"http://127.0.0.1:{port}/api/health"
    while time.monotonic() < deadline:
        try:
            with urllib.request.urlopen(url, timeout=3) as resp:
                if resp.status == 200:
                    return True
        except Exception:
            time.sleep(1)
    return False


def launch_detached(exe, args=()):
    flags = 0
    if os.name == "nt":
        flags = subprocess.DETACHED_PROCESS | subprocess.CREATE_NEW_PROCESS_GROUP
    return subprocess.Popen(
        [str(exe), *args],
        cwd=BIN,
        stdin=subprocess.DEVNULL,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
        creationflags=flags,
        close_fds=True,
    )


def launch_all():
    active_clients = [name for name in CLIENT_PROCS if (BIN / f"{name}{EXE}").exists()]
    expected = SERVER_PROCS + active_clients
    say("Launching daemon and native clients...")
    launch_detached(BIN / f"llmquotad{EXE}", ["--launch"])
    time.sleep(3)
    for name in active_clients:
        launch_detached(BIN / f"{name}{EXE}")
    port = daemon_port()
    ok = wait_healthy(port)
    say(f"Daemon health check on port {port}: {'OK' if ok else 'FAILED / not responding yet'}")
    for name in expected:
        pids = running_pids(name)
        say(f"  {name}{EXE}: {'running PID ' + ', '.join(pids) if pids else 'NOT RUNNING'}")
    return ok and all(running_pids(n) for n in expected)


def running_pids(name):
    if os.name != "nt":
        r = run(["pgrep", "-f", name])
        return [p for p in r.stdout.split() if p]
    r = run(["tasklist", "/FI", f"IMAGENAME eq {name}{EXE}", "/NH"])
    return [line.split()[1] for line in r.stdout.splitlines() if f"{name}{EXE}".lower() in line.lower()]


def deploy(branch):
    if not pull(branch):
        return False
    kill_all()
    built = build()
    if not built:
        say("Relaunching previously staged binaries after failed build...")
    healthy = launch_all()
    if not built:
        say("STATUS: update pulled but rebuild FAILED; old binaries relaunched. Will retry on next new commit, or restart watcher with --force to retry now.")
        return True
    say(f"STATUS: deploy complete and healthy={healthy}. Watching origin/{branch} again.")
    return True


def enter_pressed():
    if os.name == "nt":
        import msvcrt
        hit = False
        while msvcrt.kbhit():
            ch = msvcrt.getwch()
            if ch in ("\r", "\n"):
                hit = True
        return hit
    import select
    ready, _, _ = select.select([sys.stdin], [], [], 0)
    if ready:
        line = sys.stdin.readline()
        return line in ("\n", "\r\n", "\r")
    return False


def main():
    parser = argparse.ArgumentParser(description="LLMQuota branch watcher and auto-deployer")
    parser.add_argument("--branch", default=None, help="branch to watch (default: current git branch)")
    parser.add_argument("--interval", type=float, default=60.0, help="seconds between GitHub checks (default: 60)")
    parser.add_argument("--once", action="store_true", help="check once, deploy if changed, then exit")
    parser.add_argument("--force", action="store_true", help="rebuild and relaunch once at startup even without a new commit")
    args = parser.parse_args()

    branch = args.branch or current_branch()
    say(f"LLMQuota CI/CD watcher on branch '{branch}' (root {ROOT})")
    say(f"Checking origin/{branch} every {args.interval:g}s, or press Enter in this window to check now. Ctrl+C to quit.")

    last_seen = remote_sha(branch)
    if args.force or last_seen != local_head():
        say(f"Update pending ({local_head()[:10]} -> {last_seen[:10]})" if last_seen != local_head() else "Forced deploy requested")
        deploy(branch)
        last_seen = local_head()
    else:
        say(f"Already up to date at {last_seen[:10]}.")

    if args.once:
        return 0

    next_poll = time.monotonic() + args.interval
    try:
        while True:
            now = time.monotonic()
            if now >= next_poll or enter_pressed():
                manual = now < next_poll
                try:
                    sha = remote_sha(branch)
                    if sha != last_seen:
                        say(f"{'Manual' if manual else 'Scheduled'} check: new commit on origin/{branch} ({last_seen[:10]} -> {sha[:10]}).")
                        if deploy(branch):
                            last_seen = local_head()
                    else:
                        say(f"{'Manual' if manual else 'Scheduled'} check: no new commits ({sha[:10]}). Still watching...")
                except Exception as e:
                    say(f"Check failed (will keep watching): {e}")
                next_poll = time.monotonic() + args.interval
            time.sleep(0.2)
    except KeyboardInterrupt:
        say("Watcher stopped by user (deployed apps keep running).")
    return 0


if __name__ == "__main__":
    sys.exit(main())
