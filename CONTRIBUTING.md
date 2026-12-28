# Contributing to Nami

Thanks for your interest in contributing to **Nami**!

For full architectural context and contribution guidelines, please read:
- [docs/internals/contributing.md](docs/internals/contributing.md)
- [docs/internals/architecture.md](docs/internals/architecture.md)
- [docs/internals/stability-policy.md](docs/internals/stability-policy.md)

## Quick Development Checks

Before opening a pull request, please make sure the following pass locally:

```bash
cargo fmt --check
cargo test
```

If your change touches `nami_codegen_c`, ARC ownership, or C runtime helpers (`std/*`), also verify:
- Zero leaks (`ARC_LIVE=0`) when compiled with `-DNAMI_ARC_DEBUG`.
- Clean execution under **ASan** and **UBSan**.
- Relevant entries in `CHANGELOG.md` and `docs/` are updated.

## Licensing

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in Nami shall be dual licensed under **MIT** and **Apache-2.0**, without any additional terms or conditions.
