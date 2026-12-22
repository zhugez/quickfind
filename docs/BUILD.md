# Build performance

CI uses the release profile for the desktop build and its tests. It restores the Cargo cache and uploads build timings. It also tests Windows shortcut execution before it uploads the desktop executable. The Windows artifact does not include the CLI.

On Windows, run `cargo check --locked -p quickfind-prototype` to check a local change. Run `cargo test --locked -p quickfind-core` to test the search core separately.

Future runtime work: benchmark actual memory/latency; replace full rescans with an incremental permission-aware index. No runtime speed claim is implied by CI optimization.


For the v0.4 candidate, Linux-to-Windows GNU checks and Windows test-executable compilation pass. The release cross-build fails in GPUI's Windows shader generation. A native MSVC release build and sequential native release tests now pass in an isolated Windows copy. Desktop behavior and same-machine before/after benchmarks remain separate release gates. Use a native Windows host with the Windows SDK. Do not create placeholder shader files or treat a cross-target check as runtime validation. See [VERIFICATION-v0.4.md](VERIFICATION-v0.4.md).
