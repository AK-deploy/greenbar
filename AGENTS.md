# Working on Greenbar

A spreadsheet that is a Stellar contract. Read `README.md` first.

## Run

- `npm start` installs the page's packages and opens it on http://localhost:5173. It needs Node 22.12+ and no environment variables. It talks to Stellar testnet.
- `npm test` runs all tests: `cargo test --workspace`, then vitest in `web/`.
- `./tools/build.sh` rebuilds `web/public/{sheet,engine}.wasm` and `web/src/generated/spec.json`. Run it after any change to `engine/`, `engine-wasm/` or `contracts/`. It needs the targets `wasm32v1-none` and `wasm32-unknown-unknown`, and `stellar` 30.1.
- `cd web && node scripts/testnet.ts` uploads the contract, publishes the film's sheet, pays it, and rewrites `web/src/generated/testnet.json`. It reads `ISSUER_SECRET` and `DEPLOYER_SECRET` from `.env`; `--new-keys` makes both. Run it after the sheet contract changes, or the page keeps publishing the old code.

## Where things are

- `engine/`: parser, compiler and evaluator. `no_std`, no `unsafe`, no floating point. Numbers are `i128` with 18 decimal places.
- `engine-wasm/`: the engine for the browser.
- `contracts/sheet/`: the contract. `contracts/play-money/`: test dollars.
- `web/src/state.ts`: everything the page can do. `web/src/deal.ts`: tries a deal on thousands of amounts. `web/src/chain.ts`: the only file that talks to the network.
- `samples/`: the three example sheets, one `cell<tab>text` a line.

## Rules

- The contract and the page must run the same engine. Never work out a cell anywhere else.
- A cell's number is `sheet << 26 | row << 10 | column`, counted from zero, everywhere.
- `cargo fmt --all --check` and `cargo clippy --workspace --all-targets -- -D warnings` must pass.
- New spreadsheet behaviour needs a line in `engine/tests/excel.rs` with the answer Excel gives.
