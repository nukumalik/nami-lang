## Summary

<!-- Briefly describe what this PR changes and why. -->

## Type of Change

- [ ] Bug fix (non-breaking change fixing an issue)
- [ ] New feature (backward-compatible)
- [ ] Performance improvement
- [ ] Documentation / tooling
- [ ] Breaking change (explain migration below)

## Verification Checklist

- [ ] `cargo fmt --check` passes
- [ ] `cargo test` passes
- [ ] If touching codegen/ARC/runtime: verified `ARC_LIVE=0` with `-DNAMI_ARC_DEBUG`
- [ ] If touching codegen/ARC/runtime: clean under ASan & UBSan
- [ ] Updated `CHANGELOG.md` and relevant `docs/` if user-facing behavior changed
