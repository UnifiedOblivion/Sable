# Working on Sable

Sable is a native Windows 11 desktop shell in Rust (Win32, Direct2D, Windows Composition). Its Settings window is a Svelte page in `ui/`. This repository is public.

Read `CONTRIBUTING.md` for setup, checks and releases, `PRODUCT.md` for what each crate does, and `DESIGN.md` before you change anything a person sees.

## Build

- `crates/host` embeds `ui/dist/index.html`, which is not in git, so a new worktree doesn't build without it. If you don't change `ui/`, copy `ui/dist` from a checkout of the same commit. Otherwise run `npm --prefix ui ci`, then `npm --prefix ui run build`.
- The package in `crates/host` is called `sable`, not `host`, and it is a program without a library: `cargo test --locked -p sable --bin sable <name>`. Every other package has the name of its folder.
- Other builds often run on the same PC. Set `CARGO_BUILD_JOBS=4`, `CARGO_PROFILE_DEV_DEBUG=0` and `CARGO_PROFILE_TEST_DEBUG=0` for every cargo command. Changing the last two between commands compiles everything again.
- Give each worktree its own `target`. Two branches in one `target` wait for each other and overwrite each other's `sable.exe`.
- To compare speed between versions, build with `CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16 CARGO_TARGET_DIR=target/light`. Rebuilds take about half as long. Compare the finalists again as full release builds, and never ship a light one.

## Test

- While you work, test only the crate you changed. Before you finish, run the checks in `CONTRIBUTING.md` once.
- Many tests use real windows, COM and timing. `-- --test-threads=1`, as in CI, is the result that counts. If a test fails only beside others, run it alone once and report both results.

## The PC you are on

- Someone is using this PC, and probably runs Sable. Don't start or stop `sable.exe`, run the `--phase*-proof` modes, or touch `%LOCALAPPDATA%\Sable`, unless the task asks for it.
- Tests must not take the keyboard focus or the pointer, play sound, or change a Windows setting. Use offline pictures (the `--export-*` modes and the ignored review tests).
- Never write to drive D. Sable excludes it on purpose, in tests too.

## Finish

- Work and commit on your own branch, in your own worktree. Don't push, tag or release unless the owner asks: a push here is public.
- Keep keys, local paths, personal data and proof pictures out of commits.
- In your report, list every new or changed line that users read, with file and line.
- When your work is committed and no build is running, run `cargo clean` in the worktree you were given. Never run it in the main checkout.
