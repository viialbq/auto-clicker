# Auto Clicker in Rust

A single-file, zero-dependency rewrite of this project's Python autoclicker.
It talks to the Win32 API directly (`user32` / `kernel32` / `winmm`), so the
whole thing compiles to one ~283 KB `.exe` with no interpreter and no pip
packages.

```
rust/autoclicker.rs   # the entire program
rust/build.ps1        # one-command build
```

## Why

The Python version is a `while True` loop with `time.sleep(0.001)` around
`pynput.mouse.Controller.click()`. That means interpreter overhead, the GIL,
jittery click rate, a busy CPU core and a single hardcoded toggle key.

| | Python + pynput | Rust port |
|---|---|---|
| Footprint | Python + pip package | **one ~283 KB exe** |
| Input path | pynput wrapper | native `SendInput` |
| Timing | `sleep(0.001)` | high-resolution waitable timer + spin |
| Accuracy (measured) | drifts | 200 CPS → 199, 1000 CPS → 993 |
| Rate control | none | 1–1000 CPS, adjustable live |
| Stop keys | `*` only | `F6`, `Esc`, `Pause` |
| Second instance | starts | blocked by a named mutex |
| Stuck left button | possible | force-released on exit |

## Usage

```powershell
rust/autoclicker.exe           # 25 CPS
rust/autoclicker.exe 200       # 200 CPS
rust/autoclicker.exe 200 mute  # no beeps
rust/autoclicker.exe 200 dry   # timing benchmark, no clicks sent
```

| Key | Action |
|---|---|
| `F6` / `Num *` | start / stop |
| `F7` / `Num +` | faster (×1.25) |
| `F8` / `Num -` | slower (÷1.25) |
| `F9` | quit |
| `Enter` | start / stop, when the console window is focused |

Hotkeys are global: they work when the window is unfocused and during
fullscreen games. `Enter` is a fallback for laptops where the `F` row is
taken by media keys (`Fn`-lock). The left button is held for 0.2–25 ms
(half the period), so clicks are not lost by apps that poll mouse state per
frame.

## Build

Only [Rust](https://rustup.rs) is required (stable; MSVC or GNU toolchain).
No Cargo, no crates, no internet:

```powershell
cd rust
./build.ps1
```

or directly:

```powershell
rustc --edition 2021 -O -C panic=abort -C lto=fat -C codegen-units=1 `
      -C strip=symbols -C debuginfo=0 -C target-feature=+crt-static `
      autoclicker.rs -o autoclicker.exe
```

## Benchmarks (Windows 11, x86_64)

| Target | Actual | CPU (one core) |
|---|---|---|
| 50 CPS | 50 | ~0 % |
| 200 CPS | 199 | ~0 % |
| 1000 CPS | 993 | ~100 % |

Below ~300 CPS the load is negligible. Above it the OS timer is coarser than
the click period, so the loop spins to keep the rate exact — that is the price
of precision at 1000 CPS.

## Notes

- Windows only. The Python original also runs on macOS/Linux.
- If the target app runs elevated, run the clicker elevated too, otherwise
  Windows blocks `SendInput` (UIPI).
- Unsigned executables may trigger SmartScreen/antivirus warnings — build it
  yourself with the command above or grab the artifact from CI.
- The cursor is not moved: clicks go wherever the pointer currently is.
