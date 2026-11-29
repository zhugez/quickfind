# Build performance

CI uses the release profile for the desktop build and its tests. It restores the Cargo cache and uploads build timings. It also tests Windows shortcut execution before it uploads the desktop executable. The Windows artifact does not include the CLI.

On Windows, run `cargo check --locked -p quickfind-prototype` to check a local change. Run `cargo test --locked -p quickfind-core` to test the search core separately.

Future runtime work: benchmark actual memory/latency; replace full rescans with an incremental permission-aware index. No runtime speed claim is implied by CI optimization.
