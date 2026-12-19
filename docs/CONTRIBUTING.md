# Contributing to U3Picasa

Thank you for contributing to **U3Picasa**!

## Prerequisites

- **Rust** `1.85+` (Edition 2024) via [rustup](https://rustup.rs/)
- **Windows**: Visual Studio Build Tools (MSVC)
- **Linux**: `libgtk-3-dev libxkbcommon-dev libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev libwayland-dev libgl1-mesa-dev pkg-config`
- **macOS**: Xcode Command Line Tools

## Common Commands

```bash
# Run the desktop app (dependencies compile with opt-level=2 for fast dev testing)
cargo run --bin u3picasa

# Build maximum-speed release binary
cargo build --release --bin u3picasa

# Run all unit, integration, and doc tests across the workspace
cargo test --workspace

# Run Clippy lints (CI enforces -D warnings)
cargo clippy --workspace --all-targets -- -D warnings

# Format code with rustfmt
cargo fmt --all

# Generate & open automated rustdoc API documentation
cargo doc --workspace --no-deps --open
```

## Documentation Standards

- U3Picasa uses **`rustdoc`** (`cargo doc`) as its primary automated documentation tool, automatically checked in CI and published to GitHub Pages via `.github/workflows/docs.yml`.
- Every public crate, module, struct, enum, and function in `u3picasa-core` and `u3picasa-index` must include `//!` or `///` doc comments.
- Include runnable `rust` doc-test examples on pure utilities in `u3picasa-core` so documentation stays verified by `cargo test`.
- Keep `docs/ARCHITECTURE.md` and `HANDOFF.md` updated whenever crate boundaries, database schemas, or threading invariants change.

## Commit Style

Use concise [Conventional Commits](https://www.conventionalcommits.org/):
- `feat(core): add vignette and straighten controls`
- `perf(library): virtualize grouped folder grid rows`
- `fix(watcher): debounce rapid file copy bursts`
- `docs: update architecture diagram and handoff`
- `ci: add cross-platform release workflow`
