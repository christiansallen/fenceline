# Fenceline: design

## Intent

Fenceline is an original browser board game about moving pieces and building walls to
enclose territory. Players on different devices join one table by typing a short room code,
with no account and no install. The point is a game friends can open from a link and play
together wherever they are.

It is our own game: its own name, look and rules. It is not a recreation of any existing
show's or publisher's game, and must not use their name, art or branding.

## Goals

- 2 to 4 players, each on their own device, phone or desktop, in a browser.
- Join with a 6-character room code; no accounts, no server we run.
- A computer opponent that can fill empty seats and stand in for a dropped player.
- Drops recover by themselves; the host can leave and resume.
- Static hosting on GitHub Pages, deployed by GitHub Actions.

## Non-goals (first version)

- Accounts, matchmaking with strangers, rankings, chat.
- Saved game history beyond the host's ability to resume the current table.
- Host migration: if the host leaves, the table pauses until they return.
- Native desktop or mobile apps.

## Anti-goals

- Anything that copies an existing game's name, presentation or branding.
- A backend we have to operate or pay for.
- A board that needs scrolling or zooming on a phone.

## Rules (first draft; numbers are tunable after playtesting)

- **Board:** 7×7 grid of squares. Walls sit on the edges between squares; the outer border
  is always closed.
- **Pieces:** each player has 2 pieces. Before play, players place pieces one at a time on
  empty squares in snake order (1-2-3-3-2-1 for three players).
- **Piece shapes:** a player's first piece is a circle, which steps one square in any of
  eight directions; a diagonal step needs at least one of the two routes around the corner
  clear: no wall on either side of the corner square and no piece on it. The second piece is a
  square, which moves one or two squares in a straight orthogonal line and cannot jump a
  piece or a wall.
- **Turn:** one action: move one of your pieces, then place a wall. Walls, pieces and the border block movement. Only a
  player none of whose pieces can move stays put instead (and still walls if they can), so
  nobody ever has to pass. A player who can neither move, wall nor break through has no
  real turn, and play skips them.
- **Walls are required:** if you have walls left and the square your piece ends on has an
  open edge, you must place a wall on one of its open edges. A piece walled in on all four
  sides can only stay put, and moving it without a wall is allowed only when every one of
  your pieces is walled in or you have no walls left; otherwise you could pass forever.
  A square you moved into always has the open side you came through, so a wall is always
  possible after a real move.
- **Wall supply:** 28 walls each with 2 players, 22 with 3, 18 with 4.
- **Wall breaker:** in games of 3 or 4, each player may once per game move a piece one
  square straight across a wall (not the border) onto an empty square, destroying that
  wall; the turn's wall follows as usual. It is optional, is not refunded as a wall, and
  does not delay the end of the game: the game still ends as soon as the board is split.
- **End:** the game ends as soon as either (a) every closed region holds pieces of at most
  one player, or (b) no player who shares a region has walls left. Only a player with a
  piece in a region can wall it, so after (b) no score can change; together with required
  walls this guarantees every game ends.
- **Score:** a player scores every square in each region that holds only their pieces. A
  region holding more than one player's pieces scores for nobody, which is the reason to
  wall yourself apart before the walls run out. Most squares wins; a tie goes to the larger
  single region, then shares the win.
- **Turn order:** seat order, starting from the player after the last placer.

## Approaches considered

1. **nsh UI + iroh peer-to-peer, served as static web files (chosen).** Proven together by
   [casonadams/cards](https://github.com/casonadams/cards) (MIT): rooms with no backend,
   runs in any browser. Cost: nsh is young (0.6) and has rough edges; the web build needs a
   wasm-capable LLVM and a patched `getrandom`.
2. **egui/eframe or Bevy + iroh in the browser.** More established UI stacks, but iroh in the
   browser alongside them is unproven; more integration risk for no gain in this game.
3. **macroquad + iroh, desktop only.** Simplest code, but macroquad's web build does not
   use wasm-bindgen, so iroh cannot run in the browser; every player would install an app.
   Rejected because opening a link is the point.

## Architecture (decided)

A Cargo workspace modelled on cards' split:

| Crate | Holds |
|---|---|
| `crates/fenceline-core` | Board, legal moves and walls, region detection, scoring, the AI. Pure, deterministic, no I/O. |
| `crates/fenceline-net` | Room codes, versioned wire protocol, host session (referee), guest state, iroh transport. Session logic is transport-free and tested in memory. |
| `app` | nsh app: home (host / join / resume), lobby, board; the session controller is the only code that touches the network. |

### Networking (adapted from cards, written fresh)

- **Room codes:** 6 characters from a 32-letter alphabet without look-alikes. The host
  publishes a short-lived record, signed by a key derived from the code, on n0's public pkarr
  relay, naming the host's iroh endpoint. Guests derive the same key, resolve the host and
  connect over iroh (relayed in the browser, encrypted end to end).
- **Join proof:** the guest's first message carries a keyed hash of the code bound to both
  endpoint IDs. Known limit: a 6-character code is a weak secret; acceptable for a game.
- **Host-authoritative:** guests send only moves; the host validates them with
  `fenceline-core` and answers each change with a numbered snapshot. There is no hidden
  information, so every player gets the same game state.
- **Identity:** each device keeps a long-lived iroh key in browser storage; a reconnecting
  device gets its seat back.
- **Drops:** guests reconnect with exponential backoff (1 s to 30 s, jittered); older
  snapshots are ignored. The host's table is saved in browser storage and resumes from the
  home screen; until then guests see the game paused. The host can let the AI play a
  disconnected seat.
- **Lobby:** the host picks the table size (2-4), adds AI seats or waits for guests, and
  starts when every seat is filled.

## Hosting and checks

- GitHub Actions on every push and pull request: `cargo fmt --check`, `cargo clippy -D warnings`,
  `cargo test`, and the web package. Pushes to `main` deploy to GitHub Pages
  (served under `/fenceline/`).
- Tool versions are pinned (mise for nsh and wasm-bindgen-cli, `rust-toolchain.toml` for
  Rust), looked up from the live registries when the project is set up.

## Builder's calls (made while writing this; check them)

- Rule numbers (board size, wall supplies) live as named constants in `fenceline-core`.
- The wire message for a turn is one `Act(Turn { piece, to, wall })`; the core checks the destination is reachable for that piece's shape and the wall is legal.
- The room code stays the same when the host resumes, so guests rejoin without a new code.
- Guests cannot join a game already in progress unless they are reclaiming their own seat.

## Left to the builder

- Visual style, colours, piece and wall rendering, animations.
- Exact screen layouts, as long as the board fits one screen on phones in either
  orientation and on desktops without scrolling.
- AI strength and method (start with a greedy territory heuristic, deepen if cheap).
- Wire-protocol field details and frame limits.
