# Auto Clicker

Automate left mouse clicks. Two implementations live here:

- **[Rust port](#-rust-port-recommended)** — one file, zero dependencies, ~283 KB `.exe`, precise 1–1000 CPS.
- **[Python version](#-python-version)** — the original `pynput` script, cross-platform.

---

## 🦀 Rust port (recommended)

`rust/autoclicker.rs` is a complete rewrite that talks to the Win32 API
directly (`user32` / `kernel32` / `winmm`). No interpreter, no GIL, no pip
packages — a single self-contained executable.

### Quick start

```powershell
rust\autoclicker.exe            # 25 CPS
rust\autoclicker.exe 200        # 200 CPS
rust\autoclicker.exe 200 mute   # no beeps
rust\autoclicker.exe 200 dry    # timing benchmark, no clicks sent
```

| Key | Action |
|---|---|
| `F6` / `Num *` | start / stop |
| `F7` / `Num +` | faster (×1.25) |
| `F8` / `Num -` | slower (÷1.25) |
| `F9` | quit |
| `Enter` | start / stop (console focused) |

Hotkeys are global — they work while the window is unfocused and during
fullscreen games. The left button is held 0.2–25 ms (half the period) so
clicks are not lost by apps that poll mouse state per frame.

### Python vs Rust

| | Python + pynput | Rust port |
|---|---|---|
| Footprint | Python + pip package | **one ~283 KB exe** |
| Input path | pynput wrapper | native `SendInput` |
| Timing | `sleep(0.001)` | high-resolution waitable timer + spin |
| Rate control | none | 1–1000 CPS, adjustable live |
| Stop keys | `*` only | `F6`, `Esc`, `Pause` |
| Second instance | starts | blocked by a named mutex |
| Stuck left button | possible | force-released on exit |

Measured on Windows 11 / x86_64:

| Target | Actual | CPU (one core) |
|---|---|---|
| 50 CPS | 50 | ~0 % |
| 200 CPS | 199 | ~0 % |
| 1000 CPS | 993 | ~100 % |

### Build

Only [Rust](https://rustup.rs) is needed (stable, MSVC or GNU). No Cargo, no
crates, no internet:

```powershell
cd rust
./build.ps1
```

Details and notes: [`rust/README.md`](rust/README.md).

---

## 🐍 Python version

### Introduction

This Auto Clicker is a Python script designed to automate mouse clicks. It uses
the `pynput` library to control the mouse and listen for keyboard events,
allowing the user to start and stop the clicking process with a toggle key. The
script continuously clicks the left mouse button at a very high frequency until
toggled off.

### Features

- **Automate Mouse Clicks**: Perform left mouse button clicks.
- **Toggle Control**: Start and stop the auto-clicking process with a specific key press.
- **High Frequency Clicking**: Clicks at a very high frequency (approximately every 1 millisecond).
- **Multithreading**: Utilizes multithreading to handle mouse clicking and keyboard listening concurrently.
- **Cross-Platform**: Works on Windows, macOS, and Linux.

### Requirements

Python 3 plus the `pynput` library:

```sh
pip install pynput
```

### Usage

```sh
python auto-clicker.py
```

Press `*` to toggle clicking on and off.

---

## Project layout

```
auto-clicker.py            original Python implementation
rust/
  autoclicker.rs           entire Rust implementation (~700 lines, no deps)
  build.ps1                one-command build
  README.md                Rust port documentation
.github/workflows/build.yml  CI: builds the exe and uploads it as an artifact
```

## Notes

- The Rust port is Windows-only; the Python script is cross-platform.
- If the target application runs elevated, run the clicker elevated too,
  otherwise Windows blocks synthetic input (UIPI).
- Unsigned executables may trigger SmartScreen/antivirus warnings — build the
  binary yourself or use the CI artifact.

## License

MIT — see [LICENSE](LICENSE).
