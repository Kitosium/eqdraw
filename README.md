**eqdraw** is an interactive graphing calculator for the terminal, written in Rust.

![](https://raw.githubusercontent.com/Kitosium/eqdraw/main/screenshot/eqdraw.gif)

## ⚙️ Installation

With Rust 1.88+ and Cargo, install the published release:

```bash
cargo install eqdraw
```

For the latest source, including unreleased changes:

```bash
cargo install --git https://github.com/Kitosium/eqdraw eqdraw
```

## 🚀 Quick Usage

```bash
eqdraw                       # start a new graph
eqdraw graph.eqd             # open or create a document
eqdraw "y=sin(x)" "y=cos(x)" # start with two curves
```

Type an expression and press **Enter**. Try each line as a separate card:

```text
a=0, [0; 2*pi]
y=sin(x+a)
x^2+y^2=4
A(1; 2)
B(a; -1)
AB=(A, B)
// Click play to move B
```

## ⌨️ Controls

| Key | Action |
| :--- | :--- |
| `Tab` / `Shift+Tab` | Switch between editor, list and graph |
| `Enter` | Add or edit an expression |
| `Space` | Play a slider or toggle a curve |
| `[` / `]` | Slow down / speed up |
| `m` | Cycle bounce, loop and once |
| `Page Up` / `Page Down` | Zoom in / out |
| `Ctrl+S` / `F2` | Save / save as |
| `?` / `Ctrl+Q` | Help / quit |

Saving without an extension adds `.eqd`. Other extensions work too: `eqdraw mygraph.plot` reads the same document format.

## 🤝 Contributions

Bug reports and pull requests are welcome. When [reporting a bug](https://github.com/Kitosium/eqdraw/issues/new), include your terminal, OS, and the expression that reproduces it.

Before opening a pull request, run:

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

## 📄 License

[MIT](https://github.com/Kitosium/eqdraw/blob/main/LICENSE)
