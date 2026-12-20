"""Unix terminal regression for a disposable interrupted-dispatch lab."""
import errno
import fcntl
import os
from pathlib import Path
import pty
import select
import stat
import subprocess
import sys
import time
import uuid


def require(condition):
    if not condition:
        raise ValueError("unexpected fixture or command result")


def fixture():
    require(os.environ["ION_V3_SANDBOX"] == "1")
    root = Path(os.environ["ION_HOME"]).parent
    tmp = Path(os.environ.get("TMPDIR") or "/tmp").resolve(strict=True)
    nonce = str(uuid.UUID(root.name[len("ion-flow-"):]))
    require(root == tmp / ("ion-flow-" + nonce))
    work = root / "work"
    for folder in (root, work):
        info = folder.lstat()
        require(stat.S_ISDIR(info.st_mode) and info.st_uid == os.getuid())
        require(stat.S_IMODE(info.st_mode) == 0o700)
    for name, data in ((".ion-fixture", nonce.encode()), ("release.txt", b"ready")):
        path = work / name
        info = path.lstat()
        require(stat.S_ISREG(info.st_mode) and info.st_nlink == 1)
        require(info.st_size == len(data) and path.read_bytes() == data)
    return work / "release.txt"


def exercise(command, case):
    prompts = [(b"Workers stopped", b"stopped"), (b"Select dispatch", b"1"),
               (b"Filename", b"release.txt"), (b"Check mode", b"present"),
               (b"Retain history", b"" if case == "cancel" else b"retain")]
    target = fixture()
    original = target.stat()
    backup = target.with_name(".saved-" + str(uuid.uuid4()))
    moved = False
    lock = None
    master, slave = pty.openpty()
    try:
        try:
            proc = subprocess.Popen(command, stdin=subprocess.PIPE if case == "pipe" else slave,
                                    stdout=slave, stderr=slave, start_new_session=True)
        finally:
            os.close(slave)
        try:
            if proc.stdin:
                try:
                    with proc.stdin:
                        proc.stdin.write(b"stopped\n1\nrelease.txt\npresent\nretain\n")
                except BrokenPipeError:
                    pass  # The host can reject non-terminal input immediately.
            deadline = time.monotonic() + 15
            output = bytearray()
            offset = step = 0
            while True:
                left = deadline - time.monotonic()
                require(left > 0 and select.select([master], [], [], left)[0])
                try:
                    chunk = os.read(master, 4096)
                except OSError as exc:
                    if exc.errno != errno.EIO:
                        raise
                    break  # Linux returns EIO when the slave closes.
                if not chunk:
                    break
                output.extend(chunk)
                require(len(output) <= 65536)
                if case != "pipe" and step < len(prompts):
                    prompt, reply = prompts[step]
                    pos = output.find(prompt, offset)
                    if pos < 0:
                        continue
                    if case == "busy" and step == len(prompts) - 1:
                        lock = os.open(os.environ["ION_RECOVERY_CUSTODY"], os.O_RDONLY | os.O_DIRECTORY)
                        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
                    if case == "replace" and step == len(prompts) - 1:
                        require(fixture() == target and os.path.samestat(original, target.stat()))
                        target.rename(backup)
                        moved = True
                        with target.open("xb") as replacement:
                            replacement.write(b"ready")
                    os.write(master, reply + b"\n")
                    offset = pos + len(prompt)
                    step += 1
            status = proc.wait(timeout=max(0.1, deadline - time.monotonic()))
            require(step == (0 if case == "pipe" else len(prompts)))
            require(status == (1 if case in ("pipe", "busy", "replace") else 0))
            require((b"History retained" in output) == (case == "accept"))
        finally:
            if proc.poll() is None:
                proc.kill()
                proc.wait(timeout=3)
    finally:
        os.close(master)
        if lock is not None:
            os.close(lock)
        if moved:
            backup.replace(target)
    require(fixture() == target and os.path.samestat(original, target.stat()))


if __name__ == "__main__":
    for scenario in ("pipe", "cancel", "busy", "replace", "accept"):
        try:
            exercise([sys.argv[1], "--inspect-effects"], scenario)
        except Exception:
            sys.exit("Inspection regression failed during " + scenario)
    print("Inspection pipe, cancellation, custody contention, replacement and retention passed")
