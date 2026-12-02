"""Stable-fluids solver (Jos Stam) + passive particles, all in numpy."""
import colorsys
import math

import numpy as np

# (base hue, hue span) per palette; hue is cycled inside the span
PALETTES = {
    "rainbow": (0.0, 1.0),
    "fire": (0.0, 0.13),
    "ocean": (0.48, 0.2),
    "neon": (0.75, 0.25),
}


def hsv(h, s=1.0, v=1.0):
    return np.array(colorsys.hsv_to_rgb(h % 1.0, s, v), dtype=np.float32)


class Fluid:
    def __init__(self, w, h, n_particles=6000, seed=None):
        self.w, self.h = w, h
        self.rng = np.random.default_rng(seed)
        # state: channels 0,1 = velocity (u,v) in cells/frame, 2,3,4 = dye rgb
        self.q = np.zeros((5, h, w), np.float32)
        self.p = np.zeros((h, w), np.float32)
        self.Y, self.X = np.mgrid[0:h, 0:w].astype(np.float32)
        self.t = 0.0
        self.n = n_particles
        self.px = self.rng.uniform(0, w - 1, n_particles).astype(np.float32)
        self.py = self.rng.uniform(0, h - 1, n_particles).astype(np.float32)
        self.life = self.rng.uniform(0, 1, n_particles).astype(np.float32)
        self.palette = "rainbow"

    # ------------------------------------------------------------ forces
    def splat(self, x, y, dx, dy, color, radius=None, strength=1.0):
        r = radius or max(2.0, self.h * 0.045)
        g = np.exp(-((self.X - x) ** 2 + (self.Y - y) ** 2) / (r * r)).astype(np.float32)
        self.q[0] += g * dx * strength
        self.q[1] += g * dy * strength
        for i in range(3):
            self.q[2 + i] += g * color[i] * strength

    def color_at(self, i, t):
        base, span = PALETTES[self.palette]
        return hsv(base + span * (0.5 + 0.5 * math.sin(t * 0.35 + i * 2.1)))

    def demo_emitters(self, dt=1.0):
        """Three Lissajous-orbiting jets that keep the sim lively on their own."""
        t = self.t
        for i in range(3):
            a, b = 0.9 + 0.37 * i, 1.3 + 0.21 * i
            ph = i * 2.09
            fx = 0.5 + 0.38 * math.sin(t * 0.021 * a + ph)
            fy = 0.5 + 0.36 * math.sin(t * 0.017 * b + ph * 1.7)
            vx = 0.38 * math.cos(t * 0.021 * a + ph) * 0.021 * a
            vy = 0.36 * math.cos(t * 0.017 * b + ph * 1.7) * 0.017 * b * 1.0
            x, y = fx * self.w, fy * self.h
            sp = 70.0
            self.splat(x, y, vx * self.w * sp * 0.05, vy * self.h * sp * 0.05,
                       self.color_at(i, t) * 0.55, strength=0.9)

    def burst(self, x, y):
        col = self.color_at(int(self.rng.integers(0, 8)), self.t)
        for k in range(10):
            a = k / 10 * math.tau
            self.splat(x, y, math.cos(a) * 4, math.sin(a) * 4, col * 0.6,
                       radius=self.h * 0.05, strength=1.0)

    # ------------------------------------------------------------ solver
    def _advect(self, q):
        u, v = q[0], q[1]
        x = np.clip(self.X - u, 0, self.w - 1.001)
        y = np.clip(self.Y - v, 0, self.h - 1.001)
        x0, y0 = x.astype(np.int32), y.astype(np.int32)
        fx, fy = x - x0, y - y0
        a = q[:, y0, x0] * (1 - fx) + q[:, y0, x0 + 1] * fx
        b = q[:, y0 + 1, x0] * (1 - fx) + q[:, y0 + 1, x0 + 1] * fx
        return a * (1 - fy) + b * fy

    def _vorticity(self, u, v, strength):
        curl = np.zeros_like(u)
        curl[1:-1, 1:-1] = 0.5 * ((v[1:-1, 2:] - v[1:-1, :-2]) - (u[2:, 1:-1] - u[:-2, 1:-1]))
        mag = np.abs(curl)
        gx = np.zeros_like(u)
        gy = np.zeros_like(u)
        gx[1:-1, 1:-1] = 0.5 * (mag[1:-1, 2:] - mag[1:-1, :-2])
        gy[1:-1, 1:-1] = 0.5 * (mag[2:, 1:-1] - mag[:-2, 1:-1])
        norm = np.sqrt(gx * gx + gy * gy) + 1e-5
        u += strength * (gy / norm) * curl
        v -= strength * (gx / norm) * curl

    def _project(self, u, v, iters):
        p = self.p
        div = np.zeros_like(u)
        div[1:-1, 1:-1] = 0.5 * ((u[1:-1, 2:] - u[1:-1, :-2]) + (v[2:, 1:-1] - v[:-2, 1:-1]))
        for _ in range(iters):
            p[1:-1, 1:-1] = 0.25 * (p[1:-1, :-2] + p[1:-1, 2:] + p[:-2, 1:-1] + p[2:, 1:-1] - div[1:-1, 1:-1])
            p[0, :], p[-1, :], p[:, 0], p[:, -1] = p[1, :], p[-2, :], p[:, 1], p[:, -2]
        u[1:-1, 1:-1] -= 0.5 * (p[1:-1, 2:] - p[1:-1, :-2])
        v[1:-1, 1:-1] -= 0.5 * (p[2:, 1:-1] - p[:-2, 1:-1])
        u[:, 0] = u[:, -1] = 0
        v[0, :] = v[-1, :] = 0

    def step(self, demo=True, vorticity=0.25, iters=18):
        self.t += 1
        if demo:
            self.demo_emitters()
        q = self._advect(self.q)
        q[0:2] *= 0.9985
        q[2:] *= 0.982
        self._vorticity(q[0], q[1], vorticity)
        self._project(q[0], q[1], iters)
        np.clip(q[0:2], -12, 12, out=q[0:2])
        self.q = q
        self._step_particles()

    # --------------------------------------------------------- particles
    def _step_particles(self):
        ix = np.clip(self.px.astype(np.int32), 0, self.w - 1)
        iy = np.clip(self.py.astype(np.int32), 0, self.h - 1)
        self.px += self.q[0, iy, ix] * 1.4
        self.py += self.q[1, iy, ix] * 1.4
        self.life -= 0.006
        dead = (self.life <= 0) | (self.px < 2) | (self.px >= self.w - 2) | (self.py < 2) | (self.py >= self.h - 2)
        k = int(dead.sum())
        if k:
            # respawn where the dye is (so particles trace the flow), else anywhere
            weights = self.q[2:].sum(0).ravel() + 1e-4
            if weights.sum() > 1.0:
                idx = self.rng.choice(weights.size, k, p=weights / weights.sum())
                self.py[dead] = (idx // self.w) + self.rng.random(k)
                self.px[dead] = (idx % self.w) + self.rng.random(k)
            else:
                self.px[dead] = self.rng.uniform(0, self.w - 1, k)
                self.py[dead] = self.rng.uniform(0, self.h - 1, k)
            self.life[dead] = self.rng.uniform(0.4, 1.0, k)

    # ------------------------------------------------------------- image
    def image(self, mode):
        """Return float RGB (h, w, 3) in 0..1. mode: 'ink' | 'particles' | 'both'."""
        h, w = self.h, self.w
        img = np.zeros((h, w, 3), np.float32)
        if mode in ("ink", "both"):
            dye = self.q[2:].transpose(1, 2, 0)
            m = dye.max(-1, keepdims=True) + 1e-6
            img += dye / m * (1.0 - np.exp(-2.2 * m))  # keep hue saturated, tone-map brightness
            if mode == "both":
                img *= 0.55
        if mode in ("particles", "both"):
            ix = np.clip(self.px.astype(np.int32), 0, w - 1)
            iy = np.clip(self.py.astype(np.int32), 0, h - 1)
            cnt = np.bincount(iy * w + ix, minlength=h * w).reshape(h, w).astype(np.float32)
            spd = np.sqrt(self.q[0] ** 2 + self.q[1] ** 2)
            s = np.clip(spd / 3.0, 0, 1)
            # slow = deep blue, fast = hot white-yellow
            col = np.stack([s ** 0.7, 0.25 + 0.75 * s ** 1.5, 1.0 - 0.45 * s], -1)
            img += col * np.clip(cnt * 0.9, 0, 1)[..., None]
        return np.clip(img, 0, 1)
