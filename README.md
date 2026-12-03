# Fenceline

An original browser board game for 2 to 4 players: move a piece, build a wall, and enclose
more of the 7×7 board than anyone else. Players join one table from their own devices with
a 6-character room code. There is no server of our own.

Written in Rust: an [nsh](https://nsh.dev) app for the UI and [iroh](https://iroh.computer)
for peer-to-peer networking, hosted statically on GitHub Pages. The room design follows
[casonadams/cards](https://github.com/casonadams/cards) (MIT).

Design: `docs/superpowers/specs/2026-12-02-fenceline-design.md`.

## How to play

- Each player has 2 pieces. Players place them one at a time, in snake order (1-2-3-3-2-1).
- Your first piece is a **circle**: it steps one square in any of eight directions. A
  diagonal step needs one way around the corner clear of walls and pieces. Your second piece is a **square**:
  it moves one or two squares in a straight line, up, down, left or right.
- On your turn, move one piece. Walls, pieces and the border block movement. Then build a
  wall on one side of the square it ended on. You must build one while you have walls left
  and that square has an open side. Only if none of your pieces can move do you stay put.
  Walls take the colour of whoever built them.
- Walls: 28 each with 2 players, 22 with 3, 18 with 4.
- With 3 or 4 players, each player has one **wall breaker** (⚡) per game: instead of a normal
  move, a piece steps across the wall beside it onto an empty square and that wall is
  destroyed, which can reopen a sealed region. Then you build a wall as usual.
- The game ends when no closed region holds more than one player's pieces, or when nobody
  who shares a region has walls left.
- You score every square of each region that holds only your pieces, and those squares fill
  with your colour the moment the region closes. A shared region scores
  for nobody. Most squares wins. A tie goes to whoever has the largest single region, then
  the win is shared.

## Playing together

1. One player picks **New table**, chooses 2-4 seats and shares the 6-character code.
2. Everyone else types the code under **Join a table**. The host can fill empty seats with
   computer players and starts when every seat is taken.
3. The host's browser runs the game. Others reconnect by themselves after a drop. If the
   host closes the tab, the game pauses. Opening the page again offers **Resume table**,
   and the same code still works. While a player is away, the host can let the computer
   play their seat.

How rooms work: the host announces its iroh address on n0's public pkarr relay, under a key
derived from the room code. Guests derive the same key, find the host and connect over
iroh, relayed through n0's public relays and encrypted end to end.

Limits: a 6-character code is a weak secret, so anyone who learns it can take an open seat.
The game depends on n0's free public relays. Only the host's browser can resume a table.
Nobody can join a game in progress, except to reclaim their own seat.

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

CI (`.github/workflows/deploy.yml`) runs `mise run rust` and `mise run web` on every push and
pull request. Pushes to `main` deploy `dist/Fenceline` to GitHub Pages. In the repo's
settings, set Pages to use GitHub Actions as its source. The site is served under
`/fenceline/`, so the repository must be named `fenceline`; otherwise change `web.base` in
`app/nsh.json`.

nsh is pinned to 0.7.2: 0.8.0's web packaging fails on apps that use wasm-bindgen
(longbridge/nsh#3971, fixed on main after the release). Move to the next release that
includes the fix.
