mod sim;

use crossterm::{
    cursor,
    event::{self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEventKind, KeyModifiers, MouseButton, MouseEventKind},
    execute,
    terminal::{self, EnterAlternateScreen, LeaveAlternateScreen},
};
use sim::{Fluid, Mode, Palette};
use std::io::{self, IsTerminal, Write};
use std::time::{Duration, Instant};

const HELP: &str = " space:mode  s:style  p:palette  b:burst  r:reset  d:demo on/off  click+drag:stir  q:quit ";
const USAGE: &str = "fluidterm - real-time fluid simulation in your terminal

USAGE: fluidterm [OPTIONS]

OPTIONS:
  --mode <ink|particles|both>          starting view (default: both)
  --style <blocks|ascii>               half-block pixels or ASCII characters (default: blocks)
  --palette <rainbow|fire|ocean|neon>  colours (default: rainbow)
  --fps <N>                            frame cap (default: 30)
  --particles <N>                      particle count (default: scales with window)
  --no-demo                            no automatic jets; stir it yourself
  -h, --help                           show this help
  -V, --version                        show version

KEYS: space mode | s style | p palette | b burst | d toggle jets | r reset | q quit
MOUSE: click + drag to stir";

struct Args {
    ascii: bool,
    mode: Mode,
    palette: Palette,
    fps: u32,
    particles: usize,
    demo: bool,
}

fn parse_args() -> Args {
    let mut a = Args { ascii: false, mode: Mode::Both, palette: Palette::Rainbow, fps: 30, particles: 0, demo: true };
    let mut it = std::env::args().skip(1);
    let die = |msg: String| -> ! {
        eprintln!("fluidterm: {msg}\n\n{USAGE}");
        std::process::exit(2)
    };
    while let Some(arg) = it.next() {
        let mut val = |name: &str| it.next().unwrap_or_else(|| die(format!("{name} needs a value")));
        match arg.as_str() {
            "-h" | "--help" => {
                println!("{USAGE}");
                std::process::exit(0)
            }
            "-V" | "--version" => {
                println!("fluidterm {}", env!("CARGO_PKG_VERSION"));
                std::process::exit(0)
            }
            "--no-demo" => a.demo = false,
            "--mode" => {
                let v = val("--mode");
                a.mode = *Mode::ALL.iter().find(|m| m.name() == v).unwrap_or_else(|| die(format!("unknown mode '{v}'")));
            }
            "--style" => {
                a.ascii = match val("--style").as_str() {
                    "blocks" => false,
                    "ascii" => true,
                    v => die(format!("unknown style '{v}'")),
                }
            }
            "--palette" => {
                let v = val("--palette");
                a.palette = *Palette::ALL.iter().find(|p| p.name() == v).unwrap_or_else(|| die(format!("unknown palette '{v}'")));
            }
            "--fps" => a.fps = val("--fps").parse().ok().filter(|&n| n > 0).unwrap_or_else(|| die("--fps needs a positive number".into())),
            "--particles" => a.particles = val("--particles").parse().unwrap_or_else(|_| die("--particles needs a number".into())),
            other => die(format!("unknown option '{other}'")),
        }
    }
    a
}

fn new_fluid(cols: usize, rows: usize, args: &Args) -> Fluid {
    let (w, h) = (cols, rows * 2);
    let n = if args.particles > 0 { args.particles } else { w * h / 5 };
    let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(1);
    let mut f = Fluid::new(w, h, n, seed);
    f.palette = args.palette;
    f
}

/// Append decimal 0..=255 without allocating.
fn push_u8(s: &mut Vec<u8>, n: u8) {
    if n >= 100 {
        s.push(b'0' + n / 100);
    }
    if n >= 10 {
        s.push(b'0' + (n / 10) % 10);
    }
    s.push(b'0' + n % 10);
}

fn push_color(s: &mut Vec<u8>, bg: bool, c: [u8; 3]) {
    s.extend_from_slice(if bg { b"\x1b[48;2;" } else { b"\x1b[38;2;" });
    push_u8(s, c[0]);
    s.push(b';');
    push_u8(s, c[1]);
    s.push(b';');
    push_u8(s, c[2]);
    s.push(b'm');
}

/// One glyph per cell, black background.
fn encode_ascii(buf: &mut Vec<u8>, cells: &[(char, [u8; 3])], w: usize, rows: usize) {
    buf.extend_from_slice(b"\x1b[49m");
    for r in 0..rows {
        buf.extend_from_slice(format!("\x1b[{};1H", r + 1).as_bytes());
        let mut pf: Option<[u8; 3]> = None;
        for &(ch, col) in &cells[r * w..(r + 1) * w] {
            if ch != ' ' && pf != Some(col) {
                push_color(buf, false, col);
                pf = Some(col);
            }
            let mut tmp = [0u8; 4];
            buf.extend_from_slice(ch.encode_utf8(&mut tmp).as_bytes());
        }
    }
}

/// Pixel rows come in pairs: '▀' with fg = top pixel, bg = bottom pixel.
fn encode(buf: &mut Vec<u8>, img: &[[u8; 3]], w: usize, rows: usize) {
    for r in 0..rows {
        buf.extend_from_slice(format!("\x1b[{};1H", r + 1).as_bytes());
        let (mut pf, mut pb) = ([255u8; 3], [255u8; 3]);
        let mut first = true;
        for x in 0..w {
            let (t, b) = (img[(2 * r) * w + x], img[(2 * r + 1) * w + x]);
            if first || t != pf {
                push_color(buf, false, t);
                pf = t;
            }
            if first || b != pb {
                push_color(buf, true, b);
                pb = b;
            }
            first = false;
            buf.extend_from_slice("▀".as_bytes());
        }
    }
}

fn main() -> io::Result<()> {
    let args = parse_args();
    if !io::stdout().is_terminal() {
        eprintln!("fluidterm needs an interactive terminal.");
        std::process::exit(1);
    }

    let mut out = io::stdout();
    terminal::enable_raw_mode()?;
    execute!(out, EnterAlternateScreen, cursor::Hide, EnableMouseCapture)?;
    let result = run(&args, &mut out);
    let _ = execute!(out, DisableMouseCapture, cursor::Show, LeaveAlternateScreen);
    let _ = out.write_all(b"\x1b[0m");
    let _ = terminal::disable_raw_mode();
    result
}

fn run(args: &Args, out: &mut io::Stdout) -> io::Result<()> {
    let mut mode_i = Mode::ALL.iter().position(|&m| m == args.mode).unwrap();
    let mut demo = args.demo;
    let mut ascii = args.ascii;
    let mut cells = Vec::new();
    let mut hud_until = Instant::now() + Duration::from_secs(6);
    let mut size = (0u16, 0u16);
    let mut fluid = new_fluid(1, 1, args);
    let mut last_mouse: Option<(f32, f32)> = None;
    let mut fps = args.fps as f32;
    let mut t_prev = Instant::now();
    let frame_time = Duration::from_secs_f32(1.0 / args.fps as f32);
    let mut img = Vec::new();
    let mut buf: Vec<u8> = Vec::new();

    loop {
        let frame_start = Instant::now();
        let (cols, term_rows) = terminal::size()?;
        let rows = term_rows.saturating_sub(1).max(2);
        if (cols, rows) != size || fluid.w < 4 {
            size = (cols, rows);
            fluid = new_fluid((cols as usize).max(4), rows as usize, args);
            out.write_all(b"\x1b[2J")?;
        }

        // ---- input
        while event::poll(Duration::ZERO)? {
            match event::read()? {
                Event::Key(k) if k.kind != KeyEventKind::Release => {
                    match k.code {
                        KeyCode::Char('c') if k.modifiers.contains(KeyModifiers::CONTROL) => return Ok(()),
                        KeyCode::Char('q') | KeyCode::Char('Q') | KeyCode::Esc => return Ok(()),
                        KeyCode::Char(' ') => mode_i = (mode_i + 1) % Mode::ALL.len(),
                        KeyCode::Char('s') | KeyCode::Char('S') => {
                            ascii = !ascii;
                            out.write_all(b"\x1b[0m\x1b[2J")?;
                        }
                        KeyCode::Char('p') | KeyCode::Char('P') => fluid.palette = fluid.palette.next(),
                        KeyCode::Char('b') | KeyCode::Char('B') => {
                            let (w, h) = (fluid.w as f32, fluid.h as f32);
                            let t = fluid.t;
                            fluid.burst(w * (0.2 + 0.6 * ((t * 12.9898).sin() * 43758.5453).fract().abs()), h * (0.2 + 0.6 * ((t * 78.233).sin() * 24634.6345).fract().abs()));
                        }
                        KeyCode::Char('r') | KeyCode::Char('R') => {
                            let pal = fluid.palette;
                            fluid = new_fluid(fluid.w, fluid.h / 2, args);
                            fluid.palette = pal;
                        }
                        KeyCode::Char('d') | KeyCode::Char('D') => demo = !demo,
                        _ => {}
                    }
                    hud_until = Instant::now() + Duration::from_secs(4);
                }
                Event::Mouse(m) => {
                    let (x, y) = (m.column as f32, m.row as f32 * 2.0);
                    match m.kind {
                        MouseEventKind::Down(MouseButton::Left) => {
                            fluid.burst(x, y);
                            last_mouse = Some((x, y));
                        }
                        MouseEventKind::Drag(MouseButton::Left) => {
                            if let Some((lx, ly)) = last_mouse {
                                let c = fluid.color_at((fluid.t * 0.05) as i32 % 8, fluid.t);
                                let col = [c[0] * 0.9, c[1] * 0.9, c[2] * 0.9];
                                fluid.splat(x, y, (x - lx) * 0.9, (y - ly) * 0.9, col, None, 1.0);
                            }
                            last_mouse = Some((x, y));
                        }
                        MouseEventKind::Up(_) => last_mouse = None,
                        _ => {}
                    }
                }
                _ => {}
            }
        }

        // ---- sim + draw
        fluid.step(demo);
        buf.clear();
        if ascii {
            fluid.ascii(Mode::ALL[mode_i], &mut cells);
            encode_ascii(&mut buf, &cells, fluid.w, rows as usize);
        } else {
            fluid.image(Mode::ALL[mode_i], &mut img);
            encode(&mut buf, &img, fluid.w, rows as usize);
        }

        let now = Instant::now();
        fps = 0.9 * fps + 0.1 / (now - t_prev).as_secs_f32().max(1e-4);
        t_prev = now;
        let status = if now > hud_until {
            format!(" fluidterm  {} · {} · {} · {:4.0} fps ", if ascii { "ascii" } else { "blocks" }, Mode::ALL[mode_i].name(), fluid.palette.name(), fps)
        } else {
            HELP.to_string()
        };
        let status: String = status.chars().take(cols as usize).collect();
        buf.extend_from_slice(format!("\x1b[{};1H\x1b[0m\x1b[2K\x1b[2m{status}\x1b[0m", rows + 1).as_bytes());
        out.write_all(&buf)?;
        out.flush()?;

        if let Some(rest) = frame_time.checked_sub(frame_start.elapsed()) {
            std::thread::sleep(rest);
        }
    }
}
