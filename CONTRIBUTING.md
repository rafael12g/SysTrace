# Contributing to SysTrace

Start with an observed problem and a small reproduction. Mention the Linux distribution, kernel, terminal dimensions and which kernel files were readable. Use anonymized fixtures for hardware-specific issues. Please avoid raw logs and system inventories.

```sh
cargo test --locked
cargo fmt --all -- --check
cargo clippy --locked --all-targets
cargo build --locked --release
python3 scripts/test-terminal.py
python3 benchmarks/measure.py target/release/systrace
python3 scripts/privacy.py
```

After dependency changes, inspect `cargo tree --locked` and the license metadata, run `cargo audit`, regenerate `THIRD_PARTY.txt` with `python3 scripts/notices.py` and commit Cargo.lock. Keep unsafe blocks small and document their lifetime and ABI constraints. Every new metric needs a source, unit, unavailable path, test and resource-cost rationale. See [engineering](docs/engineering.md) and [measurements](docs/measurements.md).

For artwork, `env -u NO_COLOR python3 scripts/capture.py` needs Pillow and JetBrains Mono. Set MONO_FONT to your local font file. Inspect all frames before committing. Never include a real process or network listing in public captures.

The alpha uses SemVer prereleases. Breaking recording formats need a schema change. Version bumps must update Cargo.toml, Cargo.lock, installer and packaging metadata. Protected tag publication should follow [the release checklist](docs/releasing.md). Contributions are accepted under GPL-3.0-only.
