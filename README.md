# YnMotorCtrl-NSH

An app written in Rust: `src/lib.rs` is the crate root (`#[native_module]`), and `nsh.json` names the
root component (`"root": "App"`). The source is split into three layers under `src/`:

```text
src/
├── lib.rs, main.rs      # crate root and the native desktop entry
├── app/                 # root component state/actions, window shell
├── core/                # config, protocol, transport, sampling, shared types
└── ui/                  # pages, themed widgets, theme helpers
```

`app/` orchestrates; `core/` holds the domain logic and never depends on the UI; `ui/` renders.
See `docs/qt2nsh.md` for the C++/Qt reference project this port came from.

## Sampling architecture

The sampling pipeline follows `开发记录/采样逻辑.md` from the C++/Qt reference project, ported to a
no-file, event-driven Rust design:

- `src/core/protocol.rs` validates `0xAA … 0x55` frames (CRC8 poly `0x07`, `"123456789" → 0xF4`),
  reassembles pipe0 log lines, and forwards pipe3/4/5 payloads **verbatim** as `PipeData`.
  It implements the firmware heartbeat contract: `0x10` request → automatic `0x11` reply,
  ≈500ms idle probe, ≈700ms offline, 50ms half-frame timeout, all driven by a 10ms tick.
- Motor control uses the firmware's **pipe1** (`tx + need_ack` on the host). The firmware answers
  with an **empty frame on the same pipe** (no status byte), and the firmware treats any inbound
  frame on a `tx` pipe as the response. The command timeout is the firmware's
  `PIPE_ACK_TIMEOUT_TICK` of 200ms. Commands above pipe `0x0F` are dropped by the firmware, so the
  control pipe must stay a low-4-bit user pipe.
  The reference project never sends a control frame (`ControlPage.qml` only logs to the console) and
  its protocol notes leave pipe1 "预留", so the start/stop **payload** layout here
  (`0x01 | rpm lo | rpm hi` / `0x00`) is this app's own convention: the pipe number, direction,
  ack and timeout match the firmware, the payload does not come from the reference.
- The frame parser is a byte-for-byte port of `rx_input_parse`: `rx_index` state, header CRC checked
  on the fifth byte, tail checked before the payload, and a reset byte is consumed rather than
  rescanned. A stray `0xAA` inside noise therefore costs the same bytes it costs the firmware.
- Log lines pass control bytes through unchanged (ESC included) so the log view can render ANSI
  SGR colors, and the link starts **offline** until the first valid frame, matching
  `ynDataObject_isLink`.
- `src/core/sampling/` does incremental decoding. A frame's payload can end mid-group (`MAX_PAYLOAD =
  58` is neither a multiple of 6 nor 8), so each pipe keeps a `< group_size` tail and only emits
  complete groups: pipe3 = 3× little-endian `i16` ADC scaled to amperes, pipe4/5 = 2× `f32`.
- History lives in a fixed-capacity `RingBuffer` (default 200k points/pipe). Every point carries a
  monotonic `seq` and `t_us` on a shared clock. The UI consumes a bounded `Snapshot` (visible window
  + latest values + totals + estimated rate) through a version counter, never the whole history.
- The sampling switch only controls whether points are recorded; when off the decoder still drains
  bytes to stay group-aligned, and heartbeats keep running. Restarting sampling clears the history
  like Qt's `startSampling()`, but keeps the `< group_size` byte tail because the firmware splits
  its continuous group stream at arbitrary 58-byte frame boundaries. No `.bin` files, no 50ms poll
  timers.
- Sampling is independent of the port, as in Qt: it can be armed before connecting, and
  `disconnectPort()`/`close_connection` only closes the port — the switch, the recorded history and
  the protocol state are left alone. Reconnecting the same port at the same live baud is a no-op,
  and opening a port does not flush the OS buffers, both matching `AppRuntime::connectPort`.

```sh
nsh run                      # this machine's backend; --target ios, android, web, macos, linux or windows
nsh check                    # cargo check of the crate, then type checks App.test.tsx
nsh test                     # cargo test, then App.test.tsx: the root tested from TypeScript, headless; --target to run it on a platform
nsh test Screenshots.test.tsx --target macos --display 1  # NSH-drawn light/dark captures in screenshots/
nsh test nsh.json --trace    # headless: what the root mounts, and the time of each commit
nsh package --target web     # or ios, android, macos, linux, windows
```

Cross-compiling for Windows on macOS uses `cargo-xwin`: install it with
`cargo install --locked cargo-xwin`, add the target with
`rustup target add x86_64-pc-windows-msvc`, and install LLVM's `llvm-ar` with
`rustup component add llvm-tools-preview` (the `ring` crate's C build needs it).

`nsh run` and `nsh package` mount the root on every platform, the browser included, without QuickJS: the app is Rust
and native code from start to end (in the browser, with NSH's page script). Rust edits rebuild and restart the app.

```sh
cargo run
```

This starts the root directly on the machine's native desktop backend: GTK 4 on Linux, AppKit on macOS, Win32 on
Windows. Install the backend's development libraries before building.

The `nsh` commands build the app's runners from the NSH crates `Cargo.toml` depends on: crates.io's at the version of
the `nsh` you run (keep the `nsh-*` dependencies at that version when you upgrade `nsh`), or an NSH checkout's by path.

## A title bar of your own

The window keeps the system's title bar. To draw your own in its place (the window's background up to its top edge,
your controls beside the window's), hide the system's and lay out a `title_bar()` row at the top: it moves the window
and keeps its content clear of the window controls where it meets them, so a bar over each pane of a split view only
steps aside on the pane at the window's edge.

```rust
use nsh_base::title_bar;
use nsh_core::{desktop::{TitleBarOptions, TitleBarStyle, WindowAttributes}, prelude::*};

app_window()
    .id("main")
    .attributes(WindowAttributes {
        title_bar: Some(TitleBarOptions { style: TitleBarStyle::Hidden, ..Default::default() }),
        ..Default::default()
    })
    .content(|| {
        view().flex_1().child(
            title_bar().h(px(44.0)).child(view().px_3().child(text("YnMotorCtrl-NSH"))),
        )
    })
```

Its own padding goes on a view inside it; see [TitleBar](https://nsh.dev/elements/title-bar).

## Adding a TSX entry

TSX screens can use the Rust components and modules, with hot reloading for the TSX. The crate's set,
`#[native_module("ynmotorctrl-nsh/native")]` in `src/lib.rs`, already exports `App`. Add an `App.tsx`:

```tsx
import { mount } from "nsh";
import { App } from "ynmotorctrl-nsh/native";

mount(App);
```

then run it with `nsh run App.tsx` (`tsconfig.json` is there for it and the test): a named TSX entry
runs on QuickJS, while `nsh run` alone keeps running the Rust root. The first `nsh build App.tsx` writes the TypeScript
declarations of `ynmotorctrl-nsh/native` into `.nsh/types`. Register more with `registry.register::<…>()` (components),
`registry.module::<…>()` and `registry.class::<…>()`.

NSH-generated files stay in `.nsh/`: runner sources in `.nsh/rust/` and default packages in `.nsh/out/`.
Cargo keeps its normal `target/` directory and respects your existing `CARGO_TARGET_DIR`.

We recommend building with [huacnlee/cargo](https://github.com/huacnlee/cargo), the Cargo NSH is developed with: a
drop-in fork that builds each dependency once for all your projects and Git worktrees and keeps its build directory
under a size limit on its own, with nothing to configure. It builds under `~/.cargo/targets/` and still puts the
binaries in `target/`; it replaces `~/.cargo/bin/cargo`, and its README says how to put rustup's back.

```sh
curl -fsSL https://huacnlee.github.io/cargo/install.sh | sh     # Windows: irm https://huacnlee.github.io/cargo/install.ps1 | iex
```
