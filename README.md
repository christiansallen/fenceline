# Fenceline

An original browser board game for 2 to 4 players: move a piece, build a wall, and enclose
more of the 7×7 board than anyone else. Players join one table from their own devices with
a 6-character room code. There is no server of our own.

Written in Rust: an [nsh](https://nsh.dev) app for the UI and [iroh](https://iroh.computer)
for peer-to-peer networking, hosted statically on GitHub Pages. The room design follows
[casonadams/cards](https://github.com/casonadams/cards) (MIT).

Design: `docs/superpowers/specs/2026-12-02-fenceline-design.md`.

## Layout

| Path | What it is |
|---|---|
| `crates/fenceline-core` | Board, turns, regions, scoring and the AI. Pure, no I/O. |
| `crates/fenceline-net` | Room codes, wire protocol, host session, guest state, iroh transport. |
| `app` | The nsh app: home, lobby and board screens, and the session controller. |
| `vendor/getrandom-0.4.3` | One-line patch the web build needs (see `vendor/README.md`). |

## Development

Tools are pinned in `mise.toml`; Rust in `rust-toolchain.toml`. The web build also needs a
wasm-capable `clang` and `llvm-ar` (macOS: `brew install llvm`).

```bash
mise install       # nsh and wasm-bindgen-cli
mise run rust      # fmt --check, clippy -D warnings, tests
mise run web       # package the web app into dist/Fenceline
mise run serve     # package and serve at http://127.0.0.1:4173/fenceline/
```

nsh is pinned to 0.7.2: 0.8.0's web packaging fails on apps that use wasm-bindgen
(longbridge/nsh#3971, fixed on main after the release). Move to the next release that
includes the fix.
