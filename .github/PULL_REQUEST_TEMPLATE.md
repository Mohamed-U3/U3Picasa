## Summary

<!-- Briefly describe what this PR changes and why. -->

## Type of Change

- [ ] Feature (`feat`)
- [ ] Performance improvement (`perf`)
- [ ] Bug fix (`fix`)
- [ ] Documentation (`docs`)
- [ ] CI / Build / Tooling (`ci`, `chore`)

## Verification Checklist

- [ ] `cargo fmt --all -- --check` passes
- [ ] `cargo clippy --workspace --all-targets -- -D warnings` passes
- [ ] `cargo test --workspace` passes (including doc-tests)
- [ ] `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps` passes
- [ ] Originals on disk remain non-destructive and UI thread remains non-blocking
- [ ] Updated `docs/` and/or `HANDOFF.md` if architecture or invariants changed
