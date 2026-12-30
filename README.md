**eqdraw** is an interactive terminal graphing calculator written in Rust with no external dependencies. It plots Cartesian and polar curves, animates sliders, and keeps graphs in separate tabs.

![](https://raw.githubusercontent.com/Kitosium/eqdraw/main/screenshot/eqdraw.gif)

## ⚙️ Installation

Requires Rust 1.88+ and an interactive terminal.

```sh
cargo install eqdraw
```

## 🚀 Quick usage

```sh
eqdraw graph.eqd
eqdraw "y=sin(x)" "x^2+y^2=4"
eqdraw --coordinates polar "r=3*cos(4*theta)"
```

Try `eqdraw examples/riemann.eqd` for a left Riemann sum of `1 + x²/8` on `[0, 4]`. Select `n` and press `←` / `→` to change the number of rectangles.

## ⌨️ Controls

| Key | Action |
| --- | --- |
| `Enter` / `Tab` | Add or edit an expression / switch focus |
| `Space` | Play a slider or show/hide the selected curve |
| `Ctrl+T` / `Ctrl+W` | Open a blank tab / close the current tab |
| `Ctrl+B` / `Ctrl+F` | Previous / next document tab |
| `Page Up` / `Page Down` | Zoom in / out |
| `Ctrl+S` / `F2` | Save / Save As (`.eqd`) |
| `F3` / `Ctrl+P` | Settings |
| `?` / `Ctrl+Q` | Help / quit |

Settings in **`.eqd`** apply to the active graph. The **`config`** tab saves the application theme to `settings.json` in the user config directory (`~/.config/eqdraw` by default on Unix; override with `EQDRAW_CONFIG_DIR`).

## 🤝 Development

Run `cargo test --workspace`, `cargo fmt --all -- --check`, and `cargo clippy --workspace --all-targets -- -D warnings`.

## 📄 License

[MIT](LICENSE).
