# Vendored crates

## getrandom 0.4.3

Unmodified upstream source except for one added line in `src/error.rs`:
`not(getrandom_backend = "custom"),` in the `cfg` guarding `Error::WEB_CRYPTO`.

Why: nsh builds the web runtime with `--cfg getrandom_backend="custom"`, while iroh enables
getrandom's `wasm_js` feature. With both set, getrandom 0.4.3 references `Error::WEB_CRYPTO`,
which only exists when the custom backend is not selected, so the browser build fails.
Still reproduces with nsh 0.8.0 and iroh 1.5.0 (2026-12-02).

Tracked upstream at https://github.com/n0-computer/iroh/issues/4705 (open). Drop this
directory and `.cargo/config.toml`'s patch once iroh stops enabling `wasm_js` on the web or
nsh stops forcing the custom backend. Same workaround as
https://github.com/casonadams/cards/tree/main/vendor.
