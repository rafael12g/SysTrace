# Installation and distribution

## Local binary bundle

Run these commands from the prepared `dist` directory. It contains the binary, checksums, both licenses and installer. Verify the origin of the files first. The unsigned SHA-256 list checks integrity only. No signing key has been issued for this alpha.

```sh
less install.sh
sha256sum --strict -c SHA256SUMS
bash install.sh install
"$HOME/.local/bin/systrace" --version
"$HOME/.local/bin/systrace" doctor
```

Make sure `~/.local/bin` is on PATH. The installer refuses unmanaged or locally modified executables. Use `bash install.sh version` to check the managed build and `bash install.sh update` from a newer verified bundle. `bash install.sh uninstall` removes managed files while preserving user data. An optional system prefix is supported with `PREFIX=/usr/local bash install.sh install` from a trusted administrator shell. Only install reviewed files into a trusted prefix. Use the same prefix for removal.

`download` is reserved for the corresponding public GitHub release. It fetches the exact version over HTTPS and checks the published digests. It will fail until release assets exist. Do not pipe remote scripts into a shell.

## Source and packaging

```sh
cargo install --path . --locked
cargo uninstall systrace
```

Cargo normally installs under `~/.cargo/bin`. No crates.io name or version is claimed. Rust edition 2024, a Linux linker and libc headers are needed. Reproduce the local distribution with `scripts/package.sh` from an x86-64 checkout with Cargo, binutils, rpm-build, dpkg-deb, Bash and coreutils. `scripts/test-install.sh` needs cpio, rpm2cpio and Python is needed for additional checks. Packaging remaps local build paths. See `dist/SHA256SUMS` for the exact build. Do not mix the Cargo, managed bundle and package manager copies on one PATH.

| Format | Build / contents | Local validation |
|---|---|---|
| RPM | `packaging/systrace.spec` wraps the release binary with glibc and libgcc requirements | librpmbuild 6.1 on Fedora, SHA256 header and payload checked, extracted executable compared and run |
| DEB | `scripts/package.sh` derives glibc minimum from ELF version info | dpkg-deb built and extracted on Fedora, executable compared and run |
| Arch | `makepkg -p packaging/PKGBUILD` from repository root | Recipe only |
| Cargo | Local path with the lockfile | Installed and executed in a temporary prefix |

Local RPM generation used the available [RPM build API](https://rpm.org/docs/latest/api/group__rpmbuild.html) because the CLI, build-root postprocessing tools and check-files helper were absent. The library emitted a check-files diagnostic. The package was independently listed and extracted. Signature verification fails under a signing-required policy. No package manager transaction was attempted. Use the local user bundle for this alpha. Do not relax system signature policies. No Docker or Podman distribution run was available locally.

## Shell completion

Source `completions/systrace.bash` for Bash. For Zsh copy `completions/_systrace` into a directory on `fpath` before compinit. For Fish copy `completions/systrace.fish` into `~/.config/fish/completions/`. The files cover common subcommands and flags. Bash and Zsh syntax was checked. Fish was unavailable here.

## Files and removal

`$XDG_STATE_HOME/systrace` defaults to `~/.local/state/systrace`. Files are `run-NAME.json` and `snapshot-NAME.json`. The optional configuration file lives under `$XDG_CONFIG_HOME/systrace` or `~/.config/systrace`. Review and remove individual files if no longer needed. HTML paths are chosen by the caller. No service is registered.
