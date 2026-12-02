"""Terminal front-end: raw input, mouse, truecolor half-block renderer."""
import argparse
import os
import re
import select
import shutil
import sys
import termios
import time
import tty

import numpy as np

from .sim import PALETTES, Fluid

MODES = ["ink", "particles", "both"]
HELP = " space:mode  p:palette  b:burst  r:reset  d:demo on/off  click+drag:stir  q:quit "
MOUSE_RE = re.compile(rb"\x1b\[<(\d+);(\d+);(\d+)([Mm])")


def encode(img):
    """float (2*rows, cols, 3) -> ANSI string using '▀' (top=fg, bottom=bg)."""
    q = (img * 255).astype(np.uint8) & 0xF8  # quantise so equal neighbours skip escapes
    top, bot = q[0::2].tolist(), q[1::2].tolist()
    out = []
    for r, (trow, brow) in enumerate(zip(top, bot)):
        out.append(f"\x1b[{r + 1};1H")
        pf = pb = None
        for t, b in zip(trow, brow):
            if t != pf:
                out.append(f"\x1b[38;2;{t[0]};{t[1]};{t[2]}m")
                pf = t
            if b != pb:
                out.append(f"\x1b[48;2;{b[0]};{b[1]};{b[2]}m")
                pb = b
            out.append("▀")
    return "".join(out)


def main(argv=None):
    ap = argparse.ArgumentParser(prog="fluidterm", description="Real-time fluid simulation in your terminal.")
    ap.add_argument("--mode", choices=MODES, default="both")
    ap.add_argument("--palette", choices=list(PALETTES), default="rainbow")
    ap.add_argument("--fps", type=int, default=30)
    ap.add_argument("--no-demo", action="store_true", help="no automatic jets; stir it yourself")
    ap.add_argument("--particles", type=int, default=0, help="particle count (default: scales with window size)")
    args = ap.parse_args(argv)

    if not sys.stdout.isatty():
        sys.exit("fluidterm needs an interactive terminal.")

    fd = sys.stdin.fileno()
    old = termios.tcgetattr(fd)
    out = sys.stdout
    mode_i, demo, hud_until = MODES.index(args.mode), not args.no_demo, time.time() + 6
    fluid = None
    last_mouse = None
    size = None
    fps_s, t_prev = float(args.fps), time.time()

    try:
        tty.setcbreak(fd)
        # alt screen, hide cursor, mouse drag tracking (SGR)
        out.write("\x1b[?1049h\x1b[?25l\x1b[?1002h\x1b[?1006h\x1b[2J")
        out.flush()
        while True:
            frame_start = time.time()
            cols, rows = shutil.get_terminal_size()
            rows -= 1  # status line
            if (cols, rows) != size:
                size = (cols, rows)
                fluid = Fluid(cols, rows * 2, args.particles or cols * rows * 2 // 5)
                fluid.palette = args.palette
                out.write("\x1b[2J")

            # ---- input
            while select.select([fd], [], [], 0)[0]:
                data = os.read(fd, 4096)
                if not data:
                    break
                for m in MOUSE_RE.finditer(data):
                    btn, x, y, kind = int(m[1]), int(m[2]) - 1, (int(m[3]) - 1) * 2, m[4]
                    if kind == b"M" and btn in (0, 32):
                        if last_mouse is not None:
                            dx, dy = x - last_mouse[0], y - last_mouse[1]
                            col = fluid.color_at(int(fluid.t * 0.05) % 8, fluid.t)
                            fluid.splat(x, y, dx * 0.9, dy * 0.9, col * 0.9, strength=1.0)
                        elif btn == 0:
                            fluid.burst(x, y)
                        last_mouse = (x, y)
                    else:
                        last_mouse = None
                rest = MOUSE_RE.sub(b"", data).decode(errors="ignore")
                for ch in rest:
                    if ch in "qQ\x03":
                        return
                    if ch == " ":
                        mode_i = (mode_i + 1) % len(MODES)
                    elif ch in "pP":
                        names = list(PALETTES)
                        fluid.palette = names[(names.index(fluid.palette) + 1) % len(names)]
                    elif ch in "bB":
                        fluid.burst(np.random.uniform(0.2, 0.8) * fluid.w, np.random.uniform(0.2, 0.8) * fluid.h)
                    elif ch in "rR":
                        fluid = Fluid(cols, rows * 2, args.particles or cols * rows * 2 // 5)
                        fluid.palette = args.palette
                    elif ch in "dD":
                        demo = not demo
                    hud_until = time.time() + 4

            # ---- sim + draw
            fluid.step(demo=demo)
            frame = encode(fluid.image(MODES[mode_i]))
            now = time.time()
            fps_s = 0.9 * fps_s + 0.1 / max(now - t_prev, 1e-4)
            t_prev = now
            status = f" fluidterm  {MODES[mode_i]} · {fluid.palette} · {fps_s:4.0f} fps " if now > hud_until else HELP
            out.write(frame + f"\x1b[{rows + 1};1H\x1b[0m\x1b[2K\x1b[2m{status[:cols]}\x1b[0m")
            out.flush()

            sleep = 1.0 / args.fps - (time.time() - frame_start)
            if sleep > 0:
                time.sleep(sleep)
    except KeyboardInterrupt:
        pass
    finally:
        out.write("\x1b[?1002l\x1b[?1006l\x1b[?25h\x1b[?1049l\x1b[0m")
        out.flush()
        termios.tcsetattr(fd, termios.TCSADRAIN, old)


if __name__ == "__main__":
    main()
