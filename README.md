![SysTrace — Linux performance and energy monitor](assets/banner.svg)

[Français](README.fr.md) · [Install](#install) · [Workflows](#workflows) · [Keys](#keys) · [Measurements](#measurements) · [Engineering guide](docs/engineering.md) · [Portfolio](https://galaup.tech)

[![GPL v3 only](https://img.shields.io/badge/license-GPL--3.0--only-54e4c5)](LICENSE)
[![Rust 2024](https://img.shields.io/badge/Rust-edition_2024-ff9963)](Cargo.toml)
[![Recorded on Fedora](https://img.shields.io/badge/measured-Fedora_45-92b8ff)](benchmarks/fedora.json)

# SysTrace

**What changed after the last tweak to your Linux desktop?** Watch a CPU spike, find the application holding memory, then record two comparable runs and open the results offline. A single Rust executable reads Linux counters on demand. No daemon, account or telemetry.

![Real overview, recorded in a 108 by 27 pseudo-terminal](assets/overview.png)

`0.1.0-alpha.1` · Local x86-64 build tested on Fedora 45. Public distribution is pending. A dash means unavailable or still sampling. The recording host was fully charged and its network namespace contained only loopback.

<details><summary>Watch a real session · overview and Energy Lab</summary>

![Actual terminal frames](assets/session.gif)

Frames rendered from the executable's PTY output by [capture.py](scripts/capture.py). No recorded inputs are simulated metrics.
</details>

## Install

From a checkout with Cargo and a Linux linker, run

```sh
cargo install --locked --path .
```

From the prepared **local release directory**, inspect `install.sh` and run the following command. The installer checks the executable and license files against `SHA256SUMS` and installs to `~/.local/bin`.

```sh
bash install.sh install
```

The build directory `dist/` is generated locally and excluded from Git. The local binary needs x86-64, glibc ≥ 2.39 and libgcc. Check the provenance of the checksum list separately. No crates.io publication is assumed. See [installation and packages](docs/install.md) for updates, removal, completions, RPM, DEB and Arch.

```sh
systrace doctor
systrace
systrace energy --theme nord
systrace --eco
systrace --json
```

## Workflows

### How much memory does Brave actually hold?

```sh
systrace processes --group --search brave --once
systrace processes --tree
systrace processes --json
```

Use the **PSS** total when coverage is complete. Shared pages contribute proportionally. SysTrace groups by UID and executable, recognizes Brave helpers and follows same-user descendants. An unreadable member suppresses the total. Grouping is heuristic and can include a separate application launched from a browser. The task view also shows RSS, a shared-memory proxy, CPU, state (`Z` for zombies), owner, thread count, cumulative CPU time, I/O and cgroups.

### Does the battery explain the difference?

![Energy Lab showing the full battery and inaccessible RAPL domains](assets/energy.png)

Read discharge power, rolling 30/60/300 s means, covered session energy, battery wear and estimated runtime. Inspect CPU0 idle residency, policy, PCI runtime state and Intel RAPL coverage. `systrace energy --json` includes interrupt deltas and suspend wake source counters. Package power covers one package. SysTrace never assigns measured watts to a process.

### Compare changes to HyprKILL or another desktop

```sh
systrace benchmark --duration 300 --name before
# Change one setting, restore the same workload and let it settle.
systrace benchmark --duration 300 --name after
systrace compare before after
systrace report before after --anonymous -o comparison.html
```

Record RAM, CPU, battery, CPU package, temperature, physical block I/O, network rates, interrupts and CPU0 idle entries. Open [the sample HTML](examples/comparison.html) locally to see two 15-second recordings of the **same configuration**. Check interval coverage before comparing watt-hours. [Reproduction protocol](docs/measurements.md)

### Inspect a boot, a network or an inventory

```sh
systrace audit
systrace boot
systrace snapshot save baseline
# Reboot or change a setting.
systrace snapshot save optimized
systrace snapshot diff baseline optimized
systrace network --once
systrace network --ping 127.0.0.1
```

- **Overview** tracks CPU, clocks, temperature, load, uptime, RAM, cache, swap, memory PSI, GPU counters where exported, I/O and power.
- **Audit** lists system services, XDG autostart candidates, swap, zram, memory pressure, policy and other evidence. [Rules and limits](docs/audit.md) document confidence, risk and verification.
- **Boot** exposes systemd timing, critical chain and up to 20 blame entries. Detailed snapshots retain those outputs for comparisons across reboots.
- **Network** shows IPs, TCP/UDP sockets and statistics, DNS configuration, IPv4 routes, errors and drops. Only `--ping` requests network traffic.
- **Headless** mode prints one sample with `--once`, a pipe or `TERM=dumb`. Use `--json` for a single document and `--help` on any command.

## Keys

| Input | Effect |
|---|---|
| `1` `2` `3` `4` / Tab | Overview, processes, energy, network |
| ↑ ↓ / `j` | Scroll or move selection, `j` moves down |
| `/` · Enter · Esc | Filter tasks, accept, clear |
| `s` · `t` · `g` | Sort CPU/RSS/PSS/writes, tree, group |
| `k` then `y` | Confirm SIGTERM for the selected PID. Other keys cancel |
| Space · `?` · `q` | Pause, help, quit |

Use a UTF-8 terminal, preferably at least 100×26. Smaller windows clip columns and switch to a compact readout below 46×10. Choose `midnight` for teal, `monochrome` for plain text, `nord` for ice blue, `catppuccin` for lilac, `oled` for cyan, `matrix` for green or `cern` for blue and gold. These are independent palettes. No affiliation is implied. `NO_COLOR` and `--no-color` disable color. Set your own accent and RAM alert in [config.json](examples/config.json).

## Measurements

![Real PTY measurements, CPU and RSS](assets/cost.svg)

Fedora 45, x86-64, i5-12450HX, isolated PTY, 30 s per view. Overview **3.22 MiB RSS** and **0.1099% of one core**. Median time to the first complete frame **2.215 ms** over 15 starts. Release executable **1,165,000 bytes**. These measurements include startup and a restricted process namespace. Power draw attributable to the monitor was unavailable. [Raw results](benchmarks/fedora.json) · [Method and caveats](docs/measurements.md)

| Environment | Evidence |
|---|---|
| Fedora 45 x86-64 | Local build, PTY, CLI, user install, package extraction and metrics |
| Debian, Ubuntu, Arch x86-64 | Smoke workflow configured, no local distro validation |
| ARM64 | Planned, no binary |
| Intel Arc on the test host | DRM runtime state available, busy/VRAM unavailable |
| systemd and RAPL | Access restricted on the test host. Missing-data paths tested |

## Architecture

```mermaid
flowchart LR
  K["procfs · sysfs"] --> S["Sampler + monotonic clock"]
  S --> T["Terminal · bounded history"]
  S --> J["CLI · JSON"]
  S --> B["Benchmark · samples"]
  B --> H["HTML + inline SVG"]
  D["systemd · XDG"] --> A["Audit + snapshots"]
  A --> J
```

[Sources, units, extensions and error model](docs/engineering.md) · [ASCII mark](assets/logo.txt) · [SVG logo](assets/logo.svg)

## Security and privacy

No telemetry or automatic tuning. Live monitoring does not create recordings. Detailed inventories can contain names, unit identifiers and configuration. Use `snapshot save NAME --anonymous` or `report RUN --anonymous` for aggregate exports. Always review before sharing. [Security policy](SECURITY.md)

## FAQ

**Why are watts missing while plugged in?** A full or charging battery cannot measure whole-system AC draw. RAPL has different coverage and may require privileges.

**Why is my first CPU sample blank?** Utilization requires two counter readings. The UI appears immediately. One-shot mode waits about 250 ms.

**Can I run it in a container?** Yes, with mixed visibility. Some host counters remain global while PID and network namespaces can hide most activity.

**Is it ready for production?** This alpha still needs unrestricted systemd, battery discharge, driver and distribution validation. It has no replay UI, mouse navigation or signed release packages yet.

## Project

Next milestones cover sensor validation, boot comparisons, signed distribution and ARM64. See the [roadmap](ROADMAP.md), [changelog](CHANGELOG.md), [contribution guide](CONTRIBUTING.md) and [code of conduct](CODE_OF_CONDUCT.md).

Created by [rafael12g](https://galaup.tech) · [GPL-3.0-only](LICENSE) · [Dependency notices](THIRD_PARTY.txt)
