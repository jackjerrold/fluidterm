<h1 align="center">fluidterm</h1>
<p align="center">A real-time fluid &amp; particle simulation that runs in your terminal.</p>

<p align="center"><img src="assets/demo.gif" alt="fluidterm demo" width="640"></p>

## Run it

Pick whichever you have. Each is one command, nothing to configure.

**With [uv](https://docs.astral.sh/uv/) (fastest):**
```bash
uvx --from git+https://github.com/YOUR_USERNAME/fluidterm fluidterm
```

**With pip:**
```bash
pip install git+https://github.com/YOUR_USERNAME/fluidterm && fluidterm
```

**With pipx:**
```bash
pipx run --spec git+https://github.com/YOUR_USERNAME/fluidterm fluidterm
```

Only needs Python 3.8+ (numpy is installed automatically). Works on Linux and macOS;
on Windows use WSL or a recent Windows Terminal with WSL.

Press **q** to quit.

## Controls

| input | action |
|---|---|
| click + drag | stir the fluid and paint ink |
| `space` | cycle ink / particles / both |
| `p` | change palette: rainbow, fire, ocean, neon |
| `b` | random burst |
| `d` | toggle the self-driving jets |
| `r` | reset |
| `q` | quit |

Options: `--mode ink|particles|both`, `--palette rainbow|fire|ocean|neon`, `--fps N`,
`--particles N`, `--no-demo`.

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
= top pixel, background = bottom pixel) in 24-bit color. Thousands of passive particles are
carried along by the velocity field. The whole thing is ~300 lines of Python + numpy.

## License

MIT
