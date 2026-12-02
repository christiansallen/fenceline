# Fenceline Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A browser game where 2-4 players on their own devices join a room by code and play Fenceline (move, wall, enclose territory) against each other and the AI.

**Architecture:** A Cargo workspace: `fenceline-core` (pure rules, scoring, AI), `fenceline-net` (room codes, protocol, host-authoritative session, iroh transport), and `app` (nsh UI plus the session controller). The host's browser is the referee; guests send moves and receive numbered snapshots. Static web build deployed to GitHub Pages.

**Tech Stack:** Rust stable (1.100), nsh (Rust-only app, web target), iroh 1.5 (`tls-ring`), postcard, blake3, n0-future, async-channel, serde; mise for tool pins; GitHub Actions + Pages.

**Spec:** `docs/superpowers/specs/2026-12-02-fenceline-design.md`

**Reference (MIT, read for patterns, write our own code):** https://github.com/casonadams/cards, especially `crates/cards-net` and `app/src/session`.

## Global Constraints

- Edition 2024; `unsafe_code = "forbid"` everywhere except `app` (`deny`, allowed only in `app/src/entropy.rs`).
- Clippy `-D warnings` with `cognitive_complexity` and `too_many_lines` on; `cargo fmt --check` clean.
- Board 7×7; 2 pieces per player; walls 16/12/10 for 2/3/4 players; all as named constants.
- `fenceline-core` has no I/O and no network or UI types.
- `fenceline-net` session logic is transport-free and tested in memory.
- Room code: 6 characters from `ABCDEFGHJKLMNPQRSTUVWXYZ23456789`.
- Names 1-20 characters after trimming.
- Do not use the name, art or branding of any existing game.
- Versions come from the live registries at setup time (checked 2026-12-02: nsh 0.8.0, iroh 1.5.0, wasm-bindgen 0.2.130, postcard 1.2, blake3 1.8, getrandom 0.4.3).

## Review Focus

1. **A move through a wall or a piece.** A 2-step move must have a clear path; `to` two squares away behind a wall is rejected even if a different path around exists only in 3+ steps. Test in Task 3.
2. **A guest acting out of turn or for another seat.** The host rejects it and nothing changes. Test in Task 6.
3. **A stale or duplicated snapshot after reconnect.** Guests ignore snapshots with `seq` not above their last. Test in Task 6.
4. **Wall supply hits zero mid-game for one player only.** That player keeps moving without walls; the game ends only when every player is at zero. Test in Task 4.
5. **Host reload during play.** The saved session resumes with guests marked disconnected and the same room code. Test in Task 6.

---

### Task 1: Workspace, toolchain and a web build that runs

Proves the hardest integration risk first: nsh + iroh compiling to wasm.

**Files:**
- Create: `Cargo.toml` (workspace, lints as in cards), `rust-toolchain.toml` (stable, rustfmt, clippy, `wasm32-unknown-unknown`), `mise.toml` (nsh + wasm-bindgen-cli pins; tasks `fmt`, `clippy`, `test`, `rust`, `web`, `serve`, `all`), `.gitignore`, `.cargo/config.toml` + `vendor/getrandom-0.4.3` (only if the getrandom/`wasm_js` clash still reproduces; iroh#4705 is still open), `README.md`
- Create: `crates/fenceline-core/{Cargo.toml,src/lib.rs}`, `crates/fenceline-net/{Cargo.toml,src/lib.rs}`
- Create: `app/{Cargo.toml,nsh.json,src/lib.rs,src/entropy.rs}`; `nsh.json` name `Fenceline`, id `io.github.<owner>.fenceline`, `web.base` `/fenceline/`

- [ ] **Step 1:** `brew install mise llvm`; `mise install`. Expected: `nsh --version` prints the pinned version.
- [ ] **Step 2:** Write the minimal app: an `App` component showing "Fenceline", plus an `iroh::Endpoint::builder(presets::N0)` bind in a spawned task that shows the endpoint id or the error, so the web build links iroh.
- [ ] **Step 3:** `mise run rust`. Expected: fmt, clippy and test pass.
- [ ] **Step 4:** `mise run web`. Expected: `dist/Fenceline/index.html` exists. If nsh 0.8.0 fails where cards' nsh 0.6.x works, pin 0.6.1 (cards' proven combination) and record why in `README.md`.
- [ ] **Step 5:** `mise run serve`, open `http://127.0.0.1:4173/fenceline/`. Expected: title and an endpoint id render.
- [ ] **Step 6:** Commit `chore: workspace, toolchain and web build`.

### Task 2: Board geometry and walls

**Files:**
- Create: `crates/fenceline-core/src/board.rs`; Test: inline `#[cfg(test)]`

**Interfaces (Produces):**
- `pub const SIZE: u8 = 7;`
- `pub struct Pos { pub row: u8, pub col: u8 }` (Copy, Ord, serde); `Pos::new(row, col) -> Option<Pos>`; `Pos::step(self, Dir) -> Option<Pos>`; `Pos::all() -> impl Iterator<Item = Pos>`
- `pub enum Dir { North, East, South, West }`; `Dir::ALL: [Dir; 4]`
- `pub struct Walls` (serde): `is_open(pos, dir) -> bool` (false at the border), `place(pos, dir) -> bool` (false if not open), `open_sides(pos) -> Vec<Dir>`, `count() -> usize`. A wall is stored once per edge, so `(p, East)` and `(p+1col, West)` are the same wall.

- [ ] **Step 1: Failing tests:** `border_edges_are_closed` (`!is_open(Pos(0,0), North)`, `!is_open(Pos(6,6), East)`); `wall_is_shared_by_both_squares` (place `(3,3) East` ⇒ `!is_open((3,4), West)`); `placing_twice_fails`; `corner_has_two_open_sides` (`open_sides((0,0)).len() == 2`).
- [ ] **Step 2:** `cargo test -p fenceline-core` → FAIL (unresolved).
- [ ] **Step 3:** Implement with two bitsets: horizontal edges `[[bool; 7]; 6]` and vertical edges `[[bool; 6]; 7]`.
- [ ] **Step 4:** Tests pass.
- [ ] **Step 5:** Commit `feat(core): board geometry and walls`.

### Task 3: Game state, placement and turns

**Files:**
- Create: `crates/fenceline-core/src/game.rs`, `crates/fenceline-core/src/rules.rs` (constants); Test: `crates/fenceline-core/tests/game.rs`

**Interfaces:**
- Consumes: Task 2.
- Produces:
  - `pub const PIECES_PER_PLAYER: usize = 2; pub fn wall_supply(players: usize) -> Option<u8>` (2→16, 3→12, 4→10, else None)
  - `pub struct Player(pub u8)` (Copy, serde)
  - `pub enum Action { Place(Pos), Turn { piece: u8, to: Pos, wall: Option<Dir> } }` (serde)
  - `pub enum Phase { Placing, Playing, Over }`
  - `pub enum Rejection { NotYourTurn, WrongPhase, Occupied, NoSuchPiece, Unreachable, WallRequired, WallNotAllowed, WallTaken }` (serde)
  - `pub enum SetupError { UnsupportedPlayers }`
  - `pub enum Event { Placed { player, pos }, Moved { player, piece, from, to }, Walled { player, pos, dir }, Ended(Outcome) }` (serde)
  - `pub struct Game` (Clone, serde, PartialEq): `new(players: usize) -> Result<Game, SetupError>`, `players()`, `phase()`, `actor() -> Option<Player>`, `walls() -> &Walls`, `walls_left(Player) -> u8`, `pieces(Player) -> &[Pos]`, `piece_at(Pos) -> Option<(Player, u8)>`, `destinations(Player, piece: u8) -> Vec<Pos>`, `legal_actions(Player) -> Vec<Action>`, `apply(Player, Action) -> Result<Vec<Event>, Rejection>`, `outcome() -> Option<&Outcome>`

Rules to encode (from the spec):
- Placement order is snake: players `0..n` then `n-1..=0`. After placement, play starts with `(last placer + 1) % n`, i.e. player 1.
- `destinations` = squares reachable in 0, 1 or 2 orthogonal steps through open edges and empty squares (the piece's own square included).
- Wall: if `walls_left > 0` and the destination has an open side, `wall` must be `Some` open side, else `WallRequired`/`WallTaken`. If no walls left or no open side, `wall` must be `None`, else `WallNotAllowed`.
- After each turn, check the end (Task 4) and advance to the next seat.

- [ ] **Step 1: Failing tests:** `snake_placement_order_for_three` (actors 0,1,2,2,1,0); `play_starts_with_player_one`; `cannot_place_on_occupied`; `two_step_blocked_by_wall` (wall between the start and the middle square; `to` two squares away straight is `Unreachable`); `cannot_pass_through_piece`; `zero_step_move_is_legal`; `wall_required_when_available`; `wall_not_allowed_when_supply_empty`; `rejects_out_of_turn`.
- [ ] **Step 2:** Run → FAIL.
- [ ] **Step 3:** Implement; `destinations` by BFS limited to depth 2.
- [ ] **Step 4:** Tests pass.
- [ ] **Step 5:** Commit `feat(core): placement and turns`.

### Task 4: Regions, game end and scoring

**Files:**
- Create: `crates/fenceline-core/src/regions.rs`; Modify: `game.rs` (end check); Test: `crates/fenceline-core/tests/scoring.rs`

**Interfaces (Produces):**
- `pub struct Region { pub squares: Vec<Pos>, pub owners: Vec<Player> }`; `pub fn regions(walls: &Walls, game: &Game) -> Vec<Region>` (flood fill through open edges)
- `pub struct Outcome { pub scores: Vec<u32>, pub largest: Vec<u32>, pub winners: Vec<Player>, pub reason: EndReason }`; `pub enum EndReason { Separated, OutOfWalls }`
- `Game::scores() -> Vec<u32>` (live, for the UI)

Rules: the game ends when every region has ≤1 owner (`Separated`) or every player has 0 walls (`OutOfWalls`). A player scores the squares of regions owned only by them; shared and empty regions score nobody. Winners: highest score, ties broken by largest single owned region, remaining ties share.

- [ ] **Step 1: Failing tests:** `open_board_is_one_region`; `full_wall_line_splits_board` (build a column wall, two regions); `separated_game_ends_and_scores` (craft walls so each player owns one region; check scores and `EndReason::Separated`); `shared_region_scores_nobody`; `one_player_out_of_walls_keeps_moving` (game continues, their turns take `wall: None`); `all_out_of_walls_ends_game`; `tie_broken_by_largest_region`.
- [ ] **Step 2:** Run → FAIL.
- [ ] **Step 3:** Implement. For test setup add `#[doc(hidden)] pub fn Game::from_parts(...)` or a test builder in `tests/common` (builder's choice; keep it out of the public API docs).
- [ ] **Step 4:** Tests pass.
- [ ] **Step 5:** Commit `feat(core): regions, game end and scoring`.

### Task 5: AI and the seeded RNG

**Files:**
- Create: `crates/fenceline-core/src/rng.rs`, `crates/fenceline-core/src/ai.rs`; Test: `crates/fenceline-core/tests/ai.rs`

**Interfaces (Produces):**
- `pub struct Rng` (serde): `Rng::new(seed: u64)`, `next_u64()`, `below(n: usize) -> usize` (SplitMix64 is enough)
- `pub fn ai::choose(game: &Game, player: Player, rng: &mut Rng) -> Option<Action>`

Heuristic (greedy, one ply): for each legal action, apply it to a clone and score `10 × own closed territory − 10 × best opponent's closed territory + own Voronoi squares − opponents' Voronoi squares` (Voronoi: squares strictly nearer by open-edge BFS to one player's pieces). Placement: pick the empty square maximising Voronoi share. Random tie-break with `rng`.

- [ ] **Step 1: Failing tests:** `ai_always_returns_a_legal_action` (play 50 seeded 2-4 player games AI vs AI to the end; every action is accepted; every game ends); `ai_closes_a_winning_pocket` (crafted position where one wall seals a region for the AI; it picks it).
- [ ] **Step 2:** Run → FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Tests pass; the 50-game test finishes in under 5 s in debug.
- [ ] **Step 5:** Commit `feat(core): seeded AI`.

### Task 6: Room codes, protocol, host session and guest state

**Files:**
- Create: `crates/fenceline-net/src/{code.rs,protocol.rs,guest.rs,host/mod.rs,host/lobby.rs}`; Test: `crates/fenceline-net/tests/{common/mod.rs,protocol.rs,session.rs}`

**Interfaces:**
- Consumes: `Game`, `Action`, `Event`, `Rejection`, `Player`, `Rng`, `ai::choose`.
- Produces (mirroring cards, adapted):
  - `RoomCode` with `generate(&mut Rng)`, `parse(&str)` (ignores spaces/dashes, uppercases), `Display`, `lobby_secret() -> [u8; 32]`, `join_proof(host, guest) -> [u8; 32]`; blake3 contexts `"fenceline 2026-12 lobby key v1"` / `"fenceline 2026-12 join proof v1"`.
  - `PlayerId([u8; 32])`; `ToHost { Join { name, proof }, Act(Action), Leave }`; `ToGuest { Snapshot(Snapshot), Rejected(Rejection), Refused(Refusal), Closed }`; `Refusal { WrongCode, TableFull, GameInProgress, InvalidName, Removed }`
  - `Snapshot { seq: u64, capacity: usize, you: Player, roster: Vec<SeatInfo>, stage: Stage }`; `Stage { Lobby, Playing { game: Box<Game>, events: Vec<Event> } }`; `SeatInfo { seat: Player, name, occupant: Occupant, connected, autoplay }`; `Occupant { Host, Guest, Ai }`
  - `encode`/`decode` with version byte `1` and `MAX_FRAME_LEN = 64 * 1024`
  - `HostSession` (serde): `new(code, host: PlayerId, name, capacity)`, `handle(peer, ToHost) -> Vec<Delivery>`, `disconnected(peer)`, `host_act(Action)`, `add_ai()`, `remove(Player)`, `start(seed)`, `set_autoplay(Player, bool)`, `ai_actor() -> Option<Player>`, `play_ai(&mut Rng)`, `snapshot(Player)`, `host_snapshot()`, `resume()`, `close()`, `code()`
  - `GuestState`: `link()`, `snapshot()`, `rejection()`, `is_paused()`, `connected()`, `connection_lost(jitter) -> Option<Duration>`, `receive(ToGuest)`; `reconnect_delay(attempt, jitter)` (1 s → 30 s, ×0.75-1.0)

- [ ] **Step 1: Failing tests:** `code_parse_roundtrip_and_rejects_ambiguous` (`"abc-234"` parses; `"ABC1O0"` fails); `frames_reject_wrong_version_and_oversize`; `wrong_proof_refused`; `full_table_refused`; `join_mid_game_refused_but_rejoin_restores_seat`; `guest_cannot_act_out_of_turn` (Rejected, state unchanged); `guest_cannot_act_for_host`; `every_seat_gets_same_game_in_snapshot`; `stale_snapshot_ignored` (Review Focus 3); `host_resume_marks_guests_disconnected_keeps_code` (serde roundtrip of the session, then `resume`; Review Focus 5); `autoplay_plays_disconnected_seat`; `reconnect_delay_bounds`.
- [ ] **Step 2:** Run → FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Tests pass.
- [ ] **Step 5:** Commit `feat(net): room codes, protocol and sessions`.

### Task 7: iroh transport and room directory

**Files:**
- Create: `crates/fenceline-net/src/transport/{mod.rs,frame.rs,directory.rs,host.rs,guest.rs}`; Test: `crates/fenceline-net/tests/transport.rs`

**Interfaces (Produces):** `ALPN = b"fenceline/1"`; `quic_config()` (10 s idle timeout); `NetError`; `trait Directory { publish, resolve }`; `PkarrDirectory::new(&Endpoint)`; `claim_code`, `keep_published` (30 s TTL, 20 s refresh); `HostNet::start(endpoint)`, `next_event() -> Option<HostEvent>`, `deliver(Vec<Delivery>)`, `shutdown()`; `HostEvent { Message { from, message }, Disconnected(PlayerId) }`; `join(endpoint, &dir, code, name) -> GuestLink`, `rejoin(endpoint, host, code, name)`; `GuestSender::{send, leave, close}`, `GuestReceiver::recv`; `player_id(EndpointId)`.

Same behaviour as cards' transport: per-peer bounded outbox (32) that drops a slow guest, newest connection per player wins (generation counter), 10 s to send `Join`, final frames finish the stream.

- [ ] **Step 1: Failing tests** (local endpoints, relay disabled, `MemoryLookup`, an in-memory `Directory`): `guest_joins_and_receives_lobby_snapshot`; `guest_move_reaches_host_and_snapshot_returns`; `reconnect_replaces_old_link`; `wrong_code_gets_refused_and_closed`.
- [ ] **Step 2:** Run → FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Tests pass.
- [ ] **Step 5:** Commit `feat(net): iroh transport and room directory`.

### Task 8: App session controller and identity

**Files:**
- Create: `app/src/identity.rs`, `app/src/session/{mod.rs,host.rs,guest.rs}`

**Interfaces (Produces):** `Controller { role, code, snapshot, status, notice }` as nsh signals; `Controller::start()`, `send(Intent)`, `command(Command)`; `Intent { Host { name, seats }, Resume, Join { name, code }, Room(Command), Leave, End }`; `Command { AddAi, Remove(Player), Start, Act(Action), Autoplay(Player, bool) }`; `Status { Idle, Connecting, Online, HostAway { attempt }, Refused(Refusal), Closed, Failed(String) }`. Identity: device key, saved name, saved host session in nsh `Storage` under `fenceline.*` keys.

Host loop: bind endpoint with the device key, `claim_code` (or reuse the saved code on resume), `keep_published`, `HostNet`, then select over intents, host events and an AI timer (AI moves after 600 ms); save the session after every change. Guest loop: `join`, receive snapshots into `GuestState`, reconnect with `reconnect_delay`.

- [ ] **Step 1:** Implement following cards' `app/src/session` structure and the nsh pitfalls in cards' `AGENTS.md` (signals only on the engine thread; long-lived tasks under the root; do not race non-cancel-safe reads).
- [ ] **Step 2:** `mise run rust` passes.
- [ ] **Step 3:** Commit `feat(app): session controller and identity`.

### Task 9: Home, lobby and board UI

**Files:**
- Create: `app/src/ui/{mod.rs,style.rs,home.rs,lobby.rs,board.rs,model.rs}`; Test: unit tests in `model.rs`, nsh UI test `app/tests/home.rs`

Screens:
- **Home:** name field (saved); Host (table size 2/3/4); Join (code field); Resume if a saved table exists; notices for failures.
- **Lobby:** big room code with a copy button; seats with Host/Guest/AI tags and connection dots; host can add AI, remove a seat and start once full.
- **Board:** 7×7 grid sized from the window to fit without scrolling, phone portrait and landscape and desktop. Walls drawn on edges; pieces coloured per seat. Status line (`Your turn: place a piece`, `Your turn: move`, `Choose a wall`, `Waiting for {Name}...`). Tap your piece → reachable squares highlight → tap a destination → open sides of that square become tappable wall handles → tap one to send `Act`. A Cancel resets the selection. Score strip with walls left per player. Game over panel with scores and winners; host can start a new game.

Pure logic in `model.rs` with unit tests: `board_metrics(window_w, window_h) -> (cell, gap)` keeps the board fully on screen for 360×640, 640×360 and 1440×900; `status_line(&Snapshot) -> String`; `selection` state machine (idle → piece → destination → wall → submitted, cancel to idle).

- [ ] **Step 1: Failing tests** in `model.rs` for `board_metrics`, `status_line` and the selection machine.
- [ ] **Step 2:** Run → FAIL.
- [ ] **Step 3:** Implement the model, then the screens.
- [ ] **Step 4:** `mise run rust` passes; `mise run serve`, then play a full 2-player game in two browser windows (one host, one guest) and a game against the AI.
- [ ] **Step 5:** Commit `feat(app): home, lobby and board`.

### Task 10: CI and GitHub Pages deploy

**Files:**
- Create: `.github/workflows/deploy.yml` (jobs `check`: `mise run rust`; `build`: install clang/llvm, `mise run web`, upload `dist/Fenceline`; `deploy` on `main` only), `dist` `.nojekyll` touch in `mise run web`
- Modify: `README.md` (how to play, how rooms work and their limits, development commands)

Action versions are looked up from their live releases at implementation time.

- [ ] **Step 1:** Write the workflow.
- [ ] **Step 2:** Commit `ci: check, build and deploy to GitHub Pages`. Creating the GitHub repo and enabling Pages is the user's call; ask before pushing.
