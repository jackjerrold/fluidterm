<h1 align="center">fluidterm</h1>
<p align="center">A real-time fluid &amp; particle simulation that runs in your terminal.</p>

<p align="center"><img src="assets/demo.gif" alt="fluidterm demo" width="640"></p>

## Run it

**Prebuilt binary (Linux / macOS), no Rust needed:**
```bash
curl -fsSL https://raw.githubusercontent.com/jackjerrold/fluidterm/main/install.sh | sh
fluidterm
```

**With Rust / cargo (any OS):**
```bash
cargo install --git https://github.com/jackjerrold/fluidterm
fluidterm
```

**Windows:** download `fluidterm-x86_64-pc-windows-msvc.zip` from the
[latest release](https://github.com/jackjerrold/fluidterm/releases/latest), unzip, and run
`fluidterm.exe` in Windows Terminal.

Press **q** to quit.

## Controls

| input | action |
|---|---|
| click + drag | stir the fluid and paint ink |
| `space` | cycle ink / particles / both |
| `s` | switch between half-block pixels and ASCII characters |
| `p` | change palette: rainbow, fire, ocean, neon |
| `b` | random burst |
| `d` | toggle the self-driving jets |
| `r` | reset |
| `q` | quit |

Options: `--style blocks|ascii`, `--mode ink|particles|both`, `--palette rainbow|fire|ocean|neon`, `--fps N`,
`--particles N`, `--no-demo`, `--help`.

Needs a truecolor terminal (kitty, WezTerm, iTerm2, Alacritty, GNOME Terminal, Windows
Terminal, VS Code terminal, ...). Mouse stirring needs SGR mouse support, which all of those have.
A bigger window gives a bigger simulation; shrink the window if it feels slow.

## How it works

Each frame is one step of Jos Stam's [stable fluids](https://www.dgp.toronto.edu/public_user/stam/reality/Research/pdf/ns.pdf):

1. add forces (jets, mouse)
2. semi-Lagrangian advection of velocity and dye
3. vorticity confinement, which keeps small swirls from smearing out
4. pressure projection with Jacobi iterations, making the flow incompressible

The grid is rendered at 2x vertical resolution with `▀` half-block characters (foreground
= top pixel, background = bottom pixel) in 24-bit color. In ASCII style each cell picks a character from a density ramp (` .:-=+*#%@`) and keeps the dye's
colour; particles become little strokes (`- / | \`) pointing along the flow. Thousands of passive particles are
carried along by the velocity field. Pure Rust, one dependency (`crossterm`), ~600 lines;
the solver takes ~1.5 ms per frame on a 200x100 grid.

## License

MIT
