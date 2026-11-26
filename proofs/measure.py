#!/usr/bin/env python3
"""Measures one window arrangement on the proof's five measures, using real input from input.py and the
program's own frame log. The program runs full screen on the 1920 × 1080 screen, docks at 320, 280, 220.

  measure.py <program> <scene.glb> <out folder>

Writes <out folder>/<name>-<measure>.jsonl logs and prints one JSON summary.
"""

import json
import os
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
INPUT = os.path.join(HERE, "input.py")
TICK = os.sysconf("SC_CLK_TCK")
FRAME_MS = 1000.0 / 60.0


def cpu_seconds(pid):
    with open(f"/proc/{pid}/stat") as f:
        fields = f.read().rsplit(")", 1)[1].split()
    return (int(fields[11]) + int(fields[12])) / TICK


def read_log(path):
    started, frames, pens = 0.0, [], []
    with open(path) as f:
        for line in f:
            row = json.loads(line)
            if "started_wall" in row:
                started = row["started_wall"]
            elif "pen" in row:
                pens.append((started + row["at"], row["pen"]))
            else:
                frames.append((started + row["at"], row["cpu_ms"], row["viewport_drawn"]))
    return frames, pens


STATUS = "/tmp/spumcake-proof-status.json"


def idle_ms():
    out = subprocess.run(
        ["gdbus", "call", "--session", "--dest", "org.gnome.Mutter.IdleMonitor", "--object-path",
         "/org/gnome/Mutter/IdleMonitor/Core", "--method", "org.gnome.Mutter.IdleMonitor.GetIdletime"],
        capture_output=True, text=True, check=True).stdout
    # "(uint64 12345,)": the number is the last word before the comma.
    return int(out.split(",")[0].split()[-1])


LAST_SENT = [None]  # When this script last sent input of its own, which also resets the idle clock.


def run(program, scene, log, seconds, action):
    # The window takes over the screen, so never while someone is using the computer: the idle clock must
    # be older than two minutes, or, after input of our own, no younger than that input.
    idle = idle_ms()
    if LAST_SENT[0] is None:
        if idle < 120_000:
            raise SystemExit(f"Stopped: the computer was used {idle / 1000:.0f} s ago.")
    elif idle + 2000 < (time.time() - LAST_SENT[0]) * 1000:
        raise SystemExit(f"Stopped: someone used the computer {idle / 1000:.0f} s ago.")
    if os.path.exists(STATUS):
        os.remove(STATUS)
    proc = subprocess.Popen([program, scene, "--log", log, "--exit-after", str(seconds), "--status", STATUS])
    try:
        time.sleep(6.0)  # Let it open, load, draw and settle.
        result = action(proc)
        proc.wait(timeout=seconds + 10)
    finally:
        # Never leave a full-screen window behind.
        if proc.poll() is None:
            proc.kill()
            proc.wait()
    frames, pens = read_log(log)
    return result, frames, pens


def safe_at(x, y):
    """Moves the pointer to (x, y) and confirms the proof window has focus and sees the pointer there, so a
    press can only land in it. Raises when it does not, before anything is pressed."""
    send("move", x, y)
    time.sleep(0.5)
    status = json.load(open(STATUS)) if os.path.exists(STATUS) else {}
    pointer = status.get("pointer")
    if not status.get("focused") or not pointer or abs(pointer[0] - x) > 2 or abs(pointer[1] - y) > 2:
        raise SystemExit(f"Refusing to press: the proof window reports {status} for ({x}, {y}).")


def send(*args):
    out = subprocess.run([sys.executable, "-I", INPUT, *map(str, args)], capture_output=True, text=True, check=True)
    LAST_SENT[0] = time.time()
    return json.loads(out.stdout)


def main():
    program, scene, out = sys.argv[1], sys.argv[2], sys.argv[3]
    name = os.path.basename(program)
    os.makedirs(out, exist_ok=True)
    summary = {"program": name}

    # 1. Idle: ten seconds with no input.
    def idle(proc):
        t0, c0 = time.time(), cpu_seconds(proc.pid)
        time.sleep(10.0)
        return time.time(), cpu_seconds(proc.pid), t0, c0

    (t1, c1, t0, c0), frames, _ = run(program, scene, f"{out}/{name}-idle.jsonl", 18, idle)
    summary["idle"] = {
        "cpu_percent_of_a_core": round(100.0 * (c1 - c0) / (t1 - t0), 2),
        "frames": sum(1 for at, _, _ in frames if t0 <= at <= t1),
    }

    # 2 and 3a. Dragging the left dock's edge at 60 events a second for 2 seconds; the view changes size.
    events, frames, _ = run(program, scene, f"{out}/{name}-drag.jsonl", 14, lambda p: (safe_at(320, 400), send("drag", 320, 400, 520, 400, "--hz", 60, "--seconds", 2))[1])
    press, release = events[0]["t"], events[-1]["t"]
    during = [f for f in frames if press <= f[0] <= release]
    # The work left once input stops: frames after the release, up to the first quiet second.
    after = []
    for f in (f for f in frames if f[0] > release):
        if f[0] - (after[-1][0] if after else release) > 1.0:
            break
        after.append(f)
    gaps = [(b[0] - a[0]) * 1000.0 for a, b in zip(during, during[1:])]
    summary["drag"] = {
        "events": len(events),
        "frames": len(during),
        "frames_drawing_the_view": sum(1 for f in during if f[2]),
        "cpu_ms_max": round(max((f[1] for f in during), default=0.0), 2),
        "cpu_ms_over_16_7": sum(1 for f in during if f[1] > FRAME_MS),
        "gap_ms_median": round(sorted(gaps)[len(gaps) // 2], 2) if gaps else None,
        "gap_ms_max": round(max(gaps), 2) if gaps else None,
        "gaps_over_33_ms": sum(1 for g in gaps if g > 2 * FRAME_MS),
        "frames_after_release": len(after),
        "last_frame_after_release_ms": round((after[-1][0] - release) * 1000.0, 1) if after else 0.0,
    }

    # 3b. Hovering over the menubar: egui redraws, the 3D view must not.
    events, frames, _ = run(program, scene, f"{out}/{name}-hover.jsonl", 14, lambda p: send("hover", 20, 12, 700, 12, "--hz", 60, "--seconds", 2))
    start, end = events[0]["t"], events[-1]["t"]
    during = [f for f in frames if start <= f[0] <= end + 0.2]
    summary["hover"] = {"frames": len(during), "frames_drawing_the_view": sum(1 for f in during if f[2])}

    # 5. A pen stroke over the view, pressure rising from 0.2 to 0.9.
    events, frames, pens = run(program, scene, f"{out}/{name}-pen.jsonl", 14, lambda p: (safe_at(900, 400), send("pen", 900, 400, 1100, 450, "--seconds", 1))[1])
    summary["pen"] = {
        "sent": len(events),
        "read": len(pens),
        "min": round(min((p for _, p in pens), default=0.0), 3),
        "max": round(max((p for _, p in pens), default=0.0), 3),
    }
    print(json.dumps(summary, indent=2))


if __name__ == "__main__":
    main()
