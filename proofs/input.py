#!/usr/bin/env python3
"""Real input for the renderer proof, through /dev/uinput, so it reaches each window arrangement the way a
person's does: through the kernel, the compositor and winit.

  input.py drag X0 Y0 X1 Y1 [--hz 60] [--seconds 2]   press at (X0, Y0), move to (X1, Y1), release
  input.py pen X0 Y0 X1 Y1 [--seconds 1]              a pen stroke whose pressure rises from 0.2 to 0.9
  input.py hover X0 Y0 X1 Y1 [--hz 60] [--seconds 2]  move from (X0, Y0) to (X1, Y1) without pressing
  input.py move X Y                                    put the pointer at (X, Y)
  input.py click X Y                                   click at (X, Y)
  input.py keys CHORD [CHORD …]                        press chords such as ctrl+k, f12, escape, b

Coordinates are screen pixels on a SCREEN_W × SCREEN_H output (1920 × 1080 here; --screen WxH to change).
Each command prints the time of every event it sends, as JSON, so the app's frame log can be lined up with it.
"""

import fcntl
import json
import os
import struct
import sys
import time

UI_SET_EVBIT, UI_SET_KEYBIT, UI_SET_ABSBIT, UI_SET_PROPBIT = 0x40045564, 0x40045565, 0x40045567, 0x4004556E
UI_DEV_SETUP, UI_ABS_SETUP, UI_DEV_CREATE, UI_DEV_DESTROY = 0x405C5503, 0x401C5504, 0x5501, 0x5502
EV_SYN, EV_KEY, EV_ABS = 0, 1, 3
BTN_LEFT, BTN_TOOL_PEN, BTN_TOUCH, BTN_STYLUS = 0x110, 0x140, 0x14A, 0x14B
ABS_X, ABS_Y, ABS_PRESSURE = 0x00, 0x01, 0x18
INPUT_PROP_DIRECT = 0x01
RANGE = 32767
PRESSURE = 4095


# Linux key codes for the chords trials press.
KEYS = {
    "esc": 1, "escape": 1, "tab": 15, "enter": 28, "space": 57, "backspace": 14, "delete": 111,
    "ctrl": 29, "shift": 42, "alt": 56, "comma": 51, "minus": 12, "equal": 13,
    "up": 103, "down": 108, "left": 105, "right": 106,
    **{f"f{n}": c for n, c in zip(range(1, 13), [59, 60, 61, 62, 63, 64, 65, 66, 67, 68, 87, 88])},
    **{str(n): c for n, c in zip(range(10), [11, 2, 3, 4, 5, 6, 7, 8, 9, 10])},
    **dict(zip("qwertyuiop", range(16, 26))), **dict(zip("asdfghjkl", range(30, 39))), **dict(zip("zxcvbnm", range(44, 51))),
}


class Device:
    def __init__(self, name, keys, pressure=False, direct=False):
        self.fd = os.open("/dev/uinput", os.O_WRONLY | os.O_NONBLOCK)
        fcntl.ioctl(self.fd, UI_SET_EVBIT, EV_KEY)
        for key in keys:
            fcntl.ioctl(self.fd, UI_SET_KEYBIT, key)
        fcntl.ioctl(self.fd, UI_SET_EVBIT, EV_ABS)
        axes = [(ABS_X, RANGE, 100), (ABS_Y, RANGE, 100)]
        if pressure:
            axes.append((ABS_PRESSURE, PRESSURE, 0))
        for code, maximum, resolution in axes:
            fcntl.ioctl(self.fd, UI_SET_ABSBIT, code)
            fcntl.ioctl(self.fd, UI_ABS_SETUP, struct.pack("<H2xiiiiii", code, 0, 0, maximum, 0, 0, resolution))
        if direct:
            fcntl.ioctl(self.fd, UI_SET_PROPBIT, INPUT_PROP_DIRECT)
        setup = struct.pack("<HHHH80sI", 0x03, 0x1209, 0x5350, 1, name.encode(), 0)
        fcntl.ioctl(self.fd, UI_DEV_SETUP, setup)
        fcntl.ioctl(self.fd, UI_DEV_CREATE)
        time.sleep(1.0)  # Let the compositor find the new device.

    def emit(self, kind, code, value):
        os.write(self.fd, struct.pack("<qqHHi", 0, 0, kind, code, value))

    def sync(self):
        self.emit(EV_SYN, 0, 0)

    def close(self):
        time.sleep(0.3)
        fcntl.ioctl(self.fd, UI_DEV_DESTROY)
        os.close(self.fd)


def scaled(x, y, screen):
    return round(x * RANGE / (screen[0] - 1)), round(y * RANGE / (screen[1] - 1))


def main():
    args = sys.argv[1:]
    screen, hz, seconds = (1920, 1080), 60.0, 2.0
    if "--screen" in args:
        i = args.index("--screen")
        screen = tuple(int(v) for v in args[i + 1].split("x"))
        del args[i : i + 2]
    if "--hz" in args:
        i = args.index("--hz")
        hz = float(args[i + 1])
        del args[i : i + 2]
    if "--seconds" in args:
        i = args.index("--seconds")
        seconds = float(args[i + 1])
        del args[i : i + 2]
    command = args[0]
    sent = []
    if command == "keys":
        device = Device("Spumcake proof keyboard", sorted(set(KEYS.values())))
        for chord in args[1:]:
            codes = [KEYS[k] for k in chord.lower().split("+")]
            for code in codes:
                device.emit(EV_KEY, code, 1)
                device.sync()
            time.sleep(0.03)
            for code in reversed(codes):
                device.emit(EV_KEY, code, 0)
                device.sync()
            sent.append({"t": time.time(), "event": "keys", "chord": chord})
            time.sleep(0.25)
        device.close()
        print(json.dumps(sent))
        return
    numbers = [float(v) for v in args[1:]]

    if command in ("drag", "hover", "move", "click"):
        device = Device("Spumcake proof pointer", [BTN_LEFT])
        x0, y0 = numbers[0], numbers[1]
        ax, ay = scaled(x0, y0, screen)
        device.emit(EV_ABS, ABS_X, ax)
        device.emit(EV_ABS, ABS_Y, ay)
        device.sync()
        time.sleep(0.3)
        if command == "click":
            device.emit(EV_KEY, BTN_LEFT, 1)
            device.sync()
            time.sleep(0.05)
            device.emit(EV_KEY, BTN_LEFT, 0)
            device.sync()
            sent.append({"t": time.time(), "event": "click", "x": x0, "y": y0})
        if command in ("drag", "hover"):
            x1, y1 = numbers[2], numbers[3]
            if command == "drag":
                device.emit(EV_KEY, BTN_LEFT, 1)
                device.sync()
                sent.append({"t": time.time(), "event": "press", "x": x0, "y": y0})
            steps = int(hz * seconds)
            start = time.monotonic()
            for step in range(1, steps + 1):
                u = step / steps
                x, y = x0 + (x1 - x0) * u, y0 + (y1 - y0) * u
                ax, ay = scaled(x, y, screen)
                device.emit(EV_ABS, ABS_X, ax)
                device.emit(EV_ABS, ABS_Y, ay)
                device.sync()
                sent.append({"t": time.time(), "event": "move", "x": x, "y": y})
                time.sleep(max(0.0, start + step / hz - time.monotonic()))
            if command == "drag":
                device.emit(EV_KEY, BTN_LEFT, 0)
                device.sync()
                sent.append({"t": time.time(), "event": "release", "x": x1, "y": y1})
        device.close()

    elif command == "pen":
        device = Device("Spumcake proof pen", [BTN_TOOL_PEN, BTN_TOUCH, BTN_STYLUS], pressure=True, direct=True)
        x0, y0, x1, y1 = numbers
        ax, ay = scaled(x0, y0, screen)
        device.emit(EV_KEY, BTN_TOOL_PEN, 1)
        device.emit(EV_ABS, ABS_X, ax)
        device.emit(EV_ABS, ABS_Y, ay)
        device.emit(EV_ABS, ABS_PRESSURE, 0)
        device.sync()
        time.sleep(0.2)
        device.emit(EV_KEY, BTN_TOUCH, 1)
        device.sync()
        steps = int(hz * seconds)
        start = time.monotonic()
        for step in range(steps + 1):
            u = step / steps
            pressure = 0.2 + 0.7 * u
            ax, ay = scaled(x0 + (x1 - x0) * u, y0 + (y1 - y0) * u, screen)
            device.emit(EV_ABS, ABS_X, ax)
            device.emit(EV_ABS, ABS_Y, ay)
            device.emit(EV_ABS, ABS_PRESSURE, round(pressure * PRESSURE))
            device.sync()
            sent.append({"t": time.time(), "event": "pen", "pressure": pressure})
            time.sleep(max(0.0, start + (step + 1) / hz - time.monotonic()))
        device.emit(EV_KEY, BTN_TOUCH, 0)
        device.emit(EV_ABS, ABS_PRESSURE, 0)
        device.sync()
        device.emit(EV_KEY, BTN_TOOL_PEN, 0)
        device.sync()
        device.close()

    print(json.dumps(sent))


if __name__ == "__main__":
    main()
