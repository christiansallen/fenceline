# Third-party code

- `crates/fenceline-net/src/transport/` is adapted from
  [casonadams/cards](https://github.com/casonadams/cards) `crates/cards-net/src/transport/`,
  licensed MIT (per its `Cargo.toml`). The rest of `fenceline-net` follows the same design
  (room codes, join proof, host-authoritative sessions) and was rewritten for Fenceline.
- `app/src/entropy.rs` is adapted from the same project.
- `vendor/getrandom-0.4.3` is getrandom 0.4.3 (MIT OR Apache-2.0) with a one-line patch;
  see `vendor/README.md`.
