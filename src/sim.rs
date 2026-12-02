//! Stable-fluids solver (Jos Stam) + passive particles.

use std::f32::consts::TAU;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Ink,
    Particles,
    Both,
}

impl Mode {
    pub const ALL: [Mode; 3] = [Mode::Ink, Mode::Particles, Mode::Both];
    pub fn name(self) -> &'static str {
        match self {
            Mode::Ink => "ink",
            Mode::Particles => "particles",
            Mode::Both => "both",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Palette {
    Rainbow,
    Fire,
    Ocean,
    Neon,
}

impl Palette {
    pub const ALL: [Palette; 4] = [Palette::Rainbow, Palette::Fire, Palette::Ocean, Palette::Neon];
    pub fn name(self) -> &'static str {
        match self {
            Palette::Rainbow => "rainbow",
            Palette::Fire => "fire",
            Palette::Ocean => "ocean",
            Palette::Neon => "neon",
        }
    }
    /// (base hue, hue span)
    fn range(self) -> (f32, f32) {
        match self {
            Palette::Rainbow => (0.0, 1.0),
            Palette::Fire => (0.0, 0.13),
            Palette::Ocean => (0.48, 0.2),
            Palette::Neon => (0.75, 0.25),
        }
    }
    pub fn next(self) -> Palette {
        let i = Palette::ALL.iter().position(|&p| p == self).unwrap();
        Palette::ALL[(i + 1) % Palette::ALL.len()]
    }
}

pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Rng(seed.max(1))
    }
    fn next_u64(&mut self) -> u64 {
        // xorshift64*
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545F4914F6CDD1D)
    }
    /// uniform in [0, 1)
    pub fn f32(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / (1u64 << 24) as f32
    }
    pub fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.f32()
    }
}

fn hsv(h: f32, s: f32, v: f32) -> [f32; 3] {
    let h = h.rem_euclid(1.0) * 6.0;
    let i = h.floor();
    let f = h - i;
    let (p, q, t) = (v * (1.0 - s), v * (1.0 - s * f), v * (1.0 - s * (1.0 - f)));
    match i as i32 % 6 {
        0 => [v, t, p],
        1 => [q, v, p],
        2 => [p, v, t],
        3 => [p, q, v],
        4 => [t, p, v],
        _ => [v, p, q],
    }
}

pub struct Fluid {
    pub w: usize,
    pub h: usize,
    /// channels: u, v (cells/frame), dye r, g, b
    q: [Vec<f32>; 5],
    q2: [Vec<f32>; 5],
    p: Vec<f32>,
    div: Vec<f32>,
    curl: Vec<f32>,
    px: Vec<f32>,
    py: Vec<f32>,
    life: Vec<f32>,
    cdf: Vec<f32>,
    counts: Vec<f32>,
    fbuf: Vec<[f32; 3]>,
    pub t: f32,
    pub palette: Palette,
    rng: Rng,
}

impl Fluid {
    pub fn new(w: usize, h: usize, n_particles: usize, seed: u64) -> Self {
        let n = w * h;
        let mut rng = Rng::new(seed);
        let px = (0..n_particles).map(|_| rng.range(0.0, w as f32 - 1.0)).collect();
        let py = (0..n_particles).map(|_| rng.range(0.0, h as f32 - 1.0)).collect();
        let life = (0..n_particles).map(|_| rng.f32()).collect();
        let z = || vec![0.0f32; n];
        Fluid {
            w,
            h,
            q: [z(), z(), z(), z(), z()],
            q2: [z(), z(), z(), z(), z()],
            p: z(),
            div: z(),
            curl: z(),
            px,
            py,
            life,
            cdf: Vec::new(),
            counts: z(),
            fbuf: Vec::new(),
            t: 0.0,
            palette: Palette::Rainbow,
            rng,
        }
    }

    // ---------------------------------------------------------------- forces
    pub fn splat(&mut self, x: f32, y: f32, dx: f32, dy: f32, color: [f32; 3], radius: Option<f32>, strength: f32) {
        let r = radius.unwrap_or_else(|| (self.h as f32 * 0.045).max(2.0));
        let inv = 1.0 / (r * r);
        // gaussian is ~0 beyond 4r: only touch that window
        let (x0, x1) = (((x - 4.0 * r).floor().max(0.0)) as usize, ((x + 4.0 * r).ceil().min(self.w as f32 - 1.0)) as usize);
        let (y0, y1) = (((y - 4.0 * r).floor().max(0.0)) as usize, ((y + 4.0 * r).ceil().min(self.h as f32 - 1.0)) as usize);
        if x1 < x0 || y1 < y0 {
            return;
        }
        for j in y0..=y1 {
            for i in x0..=x1 {
                let (ex, ey) = (i as f32 - x, j as f32 - y);
                let g = (-(ex * ex + ey * ey) * inv).exp() * strength;
                let k = j * self.w + i;
                self.q[0][k] += g * dx;
                self.q[1][k] += g * dy;
                for c in 0..3 {
                    self.q[2 + c][k] += g * color[c];
                }
            }
        }
    }

    pub fn color_at(&self, i: i32, t: f32) -> [f32; 3] {
        let (base, span) = self.palette.range();
        hsv(base + span * (0.5 + 0.5 * (t * 0.35 + i as f32 * 2.1).sin()), 1.0, 1.0)
    }

    pub fn demo_emitters(&mut self) {
        let t = self.t;
        for i in 0..3 {
            let fi = i as f32;
            let (a, b) = (0.9 + 0.37 * fi, 1.3 + 0.21 * fi);
            let ph = fi * 2.09;
            let fx = 0.5 + 0.38 * (t * 0.021 * a + ph).sin();
            let fy = 0.5 + 0.36 * (t * 0.017 * b + ph * 1.7).sin();
            let vx = 0.38 * (t * 0.021 * a + ph).cos() * 0.021 * a;
            let vy = 0.36 * (t * 0.017 * b + ph * 1.7).cos() * 0.017 * b;
            let sp = 70.0 * 0.05;
            let c = self.color_at(i, t);
            let col = [c[0] * 0.55, c[1] * 0.55, c[2] * 0.55];
            self.splat(fx * self.w as f32, fy * self.h as f32, vx * self.w as f32 * sp, vy * self.h as f32 * sp, col, None, 0.9);
        }
    }

    pub fn burst(&mut self, x: f32, y: f32) {
        let k = (self.rng.f32() * 8.0) as i32;
        let c = self.color_at(k, self.t);
        let col = [c[0] * 0.6, c[1] * 0.6, c[2] * 0.6];
        let r = self.h as f32 * 0.05;
        for n in 0..10 {
            let a = n as f32 / 10.0 * TAU;
            self.splat(x, y, a.cos() * 4.0, a.sin() * 4.0, col, Some(r), 1.0);
        }
    }

    // ---------------------------------------------------------------- solver
    fn advect(&mut self) {
        let (w, h) = (self.w, self.h);
        let (mx, my) = (w as f32 - 1.001, h as f32 - 1.001);
        for j in 0..h {
            for i in 0..w {
                let k = j * w + i;
                let x = (i as f32 - self.q[0][k]).clamp(0.0, mx);
                let y = (j as f32 - self.q[1][k]).clamp(0.0, my);
                let (x0, y0) = (x as usize, y as usize);
                let (fx, fy) = (x - x0 as f32, y - y0 as f32);
                let k00 = y0 * w + x0;
                let (k10, k01, k11) = (k00 + 1, k00 + w, k00 + w + 1);
                let (w00, w10, w01, w11) = ((1.0 - fx) * (1.0 - fy), fx * (1.0 - fy), (1.0 - fx) * fy, fx * fy);
                for c in 0..5 {
                    let s = &self.q[c];
                    self.q2[c][k] = s[k00] * w00 + s[k10] * w10 + s[k01] * w01 + s[k11] * w11;
                }
            }
        }
        std::mem::swap(&mut self.q, &mut self.q2);
    }

    fn vorticity(&mut self, strength: f32) {
        let (w, h) = (self.w, self.h);
        let [u, v, ..] = &mut self.q;
        let curl = &mut self.curl;
        curl.iter_mut().for_each(|c| *c = 0.0);
        for j in 1..h - 1 {
            for i in 1..w - 1 {
                let k = j * w + i;
                curl[k] = 0.5 * ((v[k + 1] - v[k - 1]) - (u[k + w] - u[k - w]));
            }
        }
        for j in 1..h - 1 {
            for i in 1..w - 1 {
                let k = j * w + i;
                let gx = 0.5 * (curl[k + 1].abs() - curl[k - 1].abs());
                let gy = 0.5 * (curl[k + w].abs() - curl[k - w].abs());
                let norm = (gx * gx + gy * gy).sqrt() + 1e-5;
                u[k] += strength * (gy / norm) * curl[k];
                v[k] -= strength * (gx / norm) * curl[k];
            }
        }
    }

    fn project(&mut self, iters: usize) {
        let (w, h) = (self.w, self.h);
        let [u, v, ..] = &mut self.q;
        let (p, div) = (&mut self.p, &mut self.div);
        div.iter_mut().for_each(|d| *d = 0.0);
        for j in 1..h - 1 {
            for i in 1..w - 1 {
                let k = j * w + i;
                div[k] = 0.5 * ((u[k + 1] - u[k - 1]) + (v[k + w] - v[k - w]));
            }
        }
        for _ in 0..iters {
            for j in 1..h - 1 {
                for i in 1..w - 1 {
                    let k = j * w + i;
                    p[k] = 0.25 * (p[k - 1] + p[k + 1] + p[k - w] + p[k + w] - div[k]);
                }
            }
            for i in 0..w {
                p[i] = p[w + i];
                p[(h - 1) * w + i] = p[(h - 2) * w + i];
            }
            for j in 0..h {
                p[j * w] = p[j * w + 1];
                p[j * w + w - 1] = p[j * w + w - 2];
            }
        }
        for j in 1..h - 1 {
            for i in 1..w - 1 {
                let k = j * w + i;
                u[k] -= 0.5 * (p[k + 1] - p[k - 1]);
                v[k] -= 0.5 * (p[k + w] - p[k - w]);
            }
        }
        for j in 0..h {
            u[j * w] = 0.0;
            u[j * w + w - 1] = 0.0;
        }
        for i in 0..w {
            v[i] = 0.0;
            v[(h - 1) * w + i] = 0.0;
        }
    }

    pub fn step(&mut self, demo: bool) {
        self.t += 1.0;
        if demo {
            self.demo_emitters();
        }
        self.advect();
        for c in 0..2 {
            self.q[c].iter_mut().for_each(|x| *x *= 0.9985);
        }
        for c in 2..5 {
            self.q[c].iter_mut().for_each(|x| *x *= 0.982);
        }
        self.vorticity(0.25);
        self.project(18);
        for c in 0..2 {
            self.q[c].iter_mut().for_each(|x| *x = x.clamp(-12.0, 12.0));
        }
        self.step_particles();
    }

    // ------------------------------------------------------------- particles
    fn step_particles(&mut self) {
        let (w, h) = (self.w, self.h);
        let (wf, hf) = (w as f32, h as f32);
        let mut dead = Vec::new();
        for n in 0..self.px.len() {
            let ix = (self.px[n].max(0.0) as usize).min(w - 1);
            let iy = (self.py[n].max(0.0) as usize).min(h - 1);
            let k = iy * w + ix;
            self.px[n] += self.q[0][k] * 1.4;
            self.py[n] += self.q[1][k] * 1.4;
            self.life[n] -= 0.006;
            if self.life[n] <= 0.0 || self.px[n] < 2.0 || self.px[n] >= wf - 2.0 || self.py[n] < 2.0 || self.py[n] >= hf - 2.0 {
                dead.push(n);
            }
        }
        if dead.is_empty() {
            return;
        }
        // respawn where the dye is (so particles trace the flow)
        self.cdf.clear();
        let mut acc = 0.0f32;
        for k in 0..w * h {
            acc += self.q[2][k] + self.q[3][k] + self.q[4][k] + 1e-4;
            self.cdf.push(acc);
        }
        let use_dye = acc > 1.0;
        for n in dead {
            if use_dye {
                let target = self.rng.f32() * acc;
                let idx = self.cdf.partition_point(|&c| c < target).min(w * h - 1);
                self.px[n] = (idx % w) as f32 + self.rng.f32();
                self.py[n] = (idx / w) as f32 + self.rng.f32();
            } else {
                self.px[n] = self.rng.range(0.0, wf - 1.0);
                self.py[n] = self.rng.range(0.0, hf - 1.0);
            }
            self.life[n] = self.rng.range(0.4, 1.0);
        }
    }

    // ----------------------------------------------------------------- image
    /// Compute float RGB for every sim pixel into `self.fbuf` (and particle counts).
    fn fill(&mut self, mode: Mode) {
        let (w, h) = (self.w, self.h);
        self.fbuf.clear();
        self.fbuf.resize(w * h, [0.0; 3]);
        if mode != Mode::Ink {
            self.counts.iter_mut().for_each(|c| *c = 0.0);
            for n in 0..self.px.len() {
                let ix = (self.px[n].max(0.0) as usize).min(w - 1);
                let iy = (self.py[n].max(0.0) as usize).min(h - 1);
                self.counts[iy * w + ix] += 1.0;
            }
        }
        for k in 0..w * h {
            let mut c = [0.0f32; 3];
            if mode != Mode::Particles {
                let d = [self.q[2][k], self.q[3][k], self.q[4][k]];
                let m = d[0].max(d[1]).max(d[2]) + 1e-6;
                let s = (1.0 - (-2.2 * m).exp()) / m;
                let scale = if mode == Mode::Both { 0.55 } else { 1.0 };
                for i in 0..3 {
                    c[i] = d[i] * s * scale;
                }
            }
            if mode != Mode::Ink {
                let cnt = (self.counts[k] * 0.9).min(1.0);
                if cnt > 0.0 {
                    let sp = (self.q[0][k].powi(2) + self.q[1][k].powi(2)).sqrt();
                    let s = (sp / 3.0).clamp(0.0, 1.0);
                    c[0] += s.powf(0.7) * cnt;
                    c[1] += (0.25 + 0.75 * s.powf(1.5)) * cnt;
                    c[2] += (1.0 - 0.45 * s) * cnt;
                }
            }
            self.fbuf[k] = c;
        }
    }

    /// Half-block style: w*h pixels, quantised to 5 bits/channel so
    /// neighbouring equal colours let the renderer skip escape codes.
    pub fn image(&mut self, mode: Mode, out: &mut Vec<[u8; 3]>) {
        self.fill(mode);
        out.clear();
        out.extend(self.fbuf.iter().map(|c| [q8(c[0]), q8(c[1]), q8(c[2])]));
    }

    /// ASCII style: one glyph per terminal cell (two sim pixels tall).
    /// Dye density picks a character from a ramp; particles become small
    /// strokes (- / | \\) pointing along the flow.
    pub fn ascii(&mut self, mode: Mode, out: &mut Vec<(char, [u8; 3])>) {
        const RAMP: &[u8] = b" .:-=+*#%@";
        self.fill(mode);
        let (w, rows) = (self.w, self.h / 2);
        out.clear();
        for r in 0..rows {
            for x in 0..w {
                let (k0, k1) = ((2 * r) * w + x, (2 * r + 1) * w + x);
                let c = [
                    (self.fbuf[k0][0] + self.fbuf[k1][0]) * 0.5,
                    (self.fbuf[k0][1] + self.fbuf[k1][1]) * 0.5,
                    (self.fbuf[k0][2] + self.fbuf[k1][2]) * 0.5,
                ];
                let lum = c[0].max(c[1]).max(c[2]).min(1.0);
                let has_particle = mode != Mode::Ink && (self.counts[k0] + self.counts[k1]) > 0.0;
                let ch = if has_particle {
                    let (u, v) = (self.q[0][k0] + self.q[0][k1], (self.q[1][k0] + self.q[1][k1]) * 0.5);
                    if u * u + v * v < 0.05 {
                        '.'
                    } else {
                        // terminal cells are ~2x taller than wide: squash v
                        let a = (v * 0.5).atan2(u).rem_euclid(std::f32::consts::PI);
                        match ((a / std::f32::consts::PI * 8.0 + 0.5) as i32) % 8 {
                            0 | 7 => '-',
                            1 | 2 => '\\',
                            3 | 4 | 5 => '|',
                            _ => '/',
                        }
                    }
                } else if mode == Mode::Particles || lum < 0.07 {
                    ' '
                } else {
                    RAMP[((lum.powf(0.6) * (RAMP.len() - 1) as f32) as usize).min(RAMP.len() - 1)] as char
                };
                let color = if ch == ' ' || lum < 0.01 {
                    [0, 0, 0]
                } else {
                    // keep the hue, push brightness up so thin characters stay readable
                    let k = (0.8 + 0.2 * lum) / lum.max(1e-3);
                    [q8(c[0] * k), q8(c[1] * k), q8(c[2] * k)]
                };
                out.push((ch, color));
            }
        }
    }
}

#[inline]
fn q8(x: f32) -> u8 {
    ((x.clamp(0.0, 1.0) * 255.0) as u8) & 0xF8
}
