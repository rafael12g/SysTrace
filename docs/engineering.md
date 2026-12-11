# Engineering guide

## Runtime

The foreground process owns one sampling clock. `linux::Sampler` retains the previous counters and hardware paths. `energy::Window` integrates battery power. `tui::Ui` keeps at most 320 history points, the current page and selection. PTY rendering emits only changed lines. A blocking poll waits for a key or deadline. Pausing stops the timer and excludes the next battery interval. Changing pages can still probe the newly selected page. After a long pause, rate counters describe the elapsed interval. They are not instantaneous.

The terminal uses Linux termios, poll, SIGWINCH and ANSI directly. This alpha was built offline where Ratatui and Crossterm were unavailable. The narrow backend avoids an event thread and a second widget model. The tradeoffs are UTF-8 and truecolor assumptions, basic key decoding, limited paste support and no mouse. `TERM=dumb` and non-interactive streams use text. The guard restores terminal state on normal exits and handled signals. If killed forcibly, use `reset`. The Rust Linux ABI calls are in `terminal.rs`, `network.rs` and `process.rs`.

The CLI uses Clap's derive API without its color backend. Serde JSON provides one document per command, configuration and file storage. No database or background writer. Names allow 1–64 ASCII letters, digits, hyphens or underscores. New state directories use mode 0700 and new files 0600. Existing files are never overwritten. Only completed benchmarks are written. Interrupted writes can leave a partial file. Live views make no persistent writes. Benchmark memory grows with samples, up to 86,400 intervals per run. Do not extrapolate the dashboard footprint to long recordings or large socket tables.

External probes look up `timeout` and their command in the absolute entries of `PATH`, using the system default search path when `PATH` is unset. They retain a four-second timeout. If either executable is unavailable, optional results stay unavailable and an explicit `network --ping` reports an error.

Privileged runs search the NixOS system directories `/run/wrappers/bin` and `/run/current-system/sw/bin`, followed by the system default search path. SysTrace checks root ownership and group/other write permissions along each path, including symlink targets, and accepts writable mode bits on read-only mounts. Child processes receive the filtered system search path.

## Data dictionary

| Metric | Source and calculation | Limit |
|---|---|---|
| CPU total and cores | `/proc/stat` first eight ticks. `100 × (Δtotal − Δidle − Δiowait) / Δtotal` | Excludes guest counters already counted. Reset or zero interval gives null |
| Frequency and temperature | CPU `scaling_cur_freq` kHz / 1000. Max `temp1_input` / 1000 for coretemp, k10temp, zenpower or cpu_thermal | Driver policy reading and selected sensors only |
| Uptime and load | `/proc/uptime` first field in seconds and `/proc/loadavg` first three fields | Load is runnable and uninterruptible work, not a percent |
| RAM and swap | `/proc/meminfo` in KiB. Total minus available. SwapTotal minus SwapFree. Cached reported independently | Cache can overlap other categories. TUI G means GiB |
| Pressure | `/proc/pressure/memory` some avg10 | Percent of recent time at least one task stalled |
| Storage | `/proc/diskstats` sectors read and written × 512 divided by monotonic seconds | Whole block devices with a device link, excluding partitions, zram and typical logical layers. Network storage and virtual disks can be absent |
| Network | `/proc/net/dev` byte deltas per second. JSON `*_bps` means bytes/s. Errors and drops are cumulative RX + TX | Aggregate excludes lo. Bridges, tunnels and physical interfaces may count the same bytes |
| Sockets and DNS | getifaddrs, `/proc/net/{tcp,tcp6,udp,udp6,snmp,route,if_inet6}` and resolv.conf | Current namespace, IPv4 route table, DNS can be a stub. Unknown states remain hexadecimal. Socket details may be restricted |
| GPU | DRM device `gpu_busy_percent` and `mem_info_vram_{used,total}` when visible | Suspended GPUs skipped. Some AMD drivers export these, Intel i915 may expose none |
| Processes | `/proc/PID/stat` utime + stime divided by CLK_TCK, delta divided by elapsed time × 100. Status, io, cgroup and exe | Per-task CPU can exceed 100%. Names are kernel comm, user names from local passwd with UID fallback. Short-lived tasks can race reads |
| Memory attribution | `smaps_rollup` Pss in KiB apportions shared pages. Shared proxy = RssFile + RssShmem | Proxy includes private file mappings. No RSS sum for a group. TUI PSS cached for at least 10 s by PID + start tick. Fresh scan in CLI |
| Battery | Power supply uevent. µWh and µW / 10⁶, capacity percent as exported | System batteries only. Full, charging or unknown gives no discharge estimate. All batteries must report discharge for an aggregate |
| Health and time | 100 × full/design using energy or charge. Remaining Wh/W or charge/current in hours | Current × voltage fallback converts µA and µV separately. Runtime assumes steady draw. Zero denominator gives null |
| Power history | Interval power = mean of consecutive valid discharge readings. Mean = Σ(W × valid seconds)/Σ(valid seconds), clipped to window. Wh = Σ(W × seconds)/3600 | Coverage is sampled active time. Missing intervals contribute no energy. Session total may be partial |
| RAPL | `intel-rapl:0` package Δenergy_uj / 10⁶ / seconds with one range wrap allowed. Domains enumerated separately | Read permissions and driver support required. A device reset or multiple wraps can invalidate a result. Package excludes other system components |
| Idle and events | CPU0 cpuidle usage deltas and cumulative state time in µs. `intr` from /proc/stat, top count deltas from /proc/interrupts. Suspend counters in /sys/class/wakeup | Neither idle entries nor interrupts give exact CPU wakeups or per-process power. Wakeup source counters relate to system sleep |
| Boot | `systemd-analyze time`, `blame` and `critical-chain` | Requires a reachable system manager. Snapshot comparison preserves raw text and line membership, not normalized service duration deltas |

Hardware discovery refreshes every 60 s. Optional collectors return null or an empty inventory if unavailable. Empty lists may reflect namespace or permission limits. `doctor` probes representative access. Values are sampled sequentially, so a frame is not an atomic kernel snapshot. Monotonic time excludes suspend. During rapid workload changes, short intervals are noisy. Do not grant the binary elevated privileges to fill missing metrics.

## Configuration and themes

Read `$XDG_CONFIG_HOME/systrace/config.json` or `~/.config/systrace/config.json`. See [the example](../examples/config.json). Omitted fields use defaults. Unknown keys fail fast. `systrace config --json` shows effective settings. CLI interval and theme override JSON. Eco enforces at least 10 s and omits the detailed dashboard probes. Default interval 2 s, range 1–60. Set `memory_alert_pct` from 0 to 100 for an inline RAM warning. `accent` is six RGB digits without a hash. Remove the override to see each preset's default accent. For a new built-in theme add four hex values to `tui::palette` for accent, text, secondary and warning. Check contrast and update the CLI help and completion files. No external theme code executes.

Exit 0 means the request completed, possibly with missing optional metrics. Exit 1 means a runtime failure, including conflicting names, denied writes, unreadable config or failed ping. Exit 2 means invalid CLI syntax or argument range. Diagnostics go to stderr. Do not parse the human-readable output. JSON and recording schema 1 may evolve before 1.0.

## Extending the code

1. Write a parser independent of the filesystem. Include reset, malformed input, permission and missing-hardware cases.
2. Add optional values with units to `Sample`. Cache stable paths in `Hardware`, gate expensive readings and avoid waking suspended devices. Use an actual time delta and never replace missing readings with zero.
3. Add a small-window display plus a non-interactive test. If changing the positional benchmark point array, bump the schema and add migration or a clear rejection path.
4. Compare the PTY cost with the same machine, binary profile, process visibility and terminal. Update the data dictionary and both READMEs.

## Dependency review

The lock resolves 19 third-party packages. Direct versions tested on Rust 1.100.0 are [libc 0.2.180](https://docs.rs/crate/libc/0.2.180), [Clap 4.5.54](https://docs.rs/crate/clap/4.5.54), [Serde 1.0.228](https://docs.rs/crate/serde/1.0.228) and [serde_json 1.0.149](https://docs.rs/crate/serde_json/1.0.149). The manifest declares Rust 1.85 for edition 2024. The minimum compiler was not tested. Local Cargo metadata and compilation verified compatibility with the installed compiler. A fresh upstream maintenance/advisory check for every package remains pending. Offline availability constrained version selection.

Cargo metadata offers MIT terms for every resolved dependency. The Unicode tables in unicode-ident additionally require the [Unicode v3 notice](https://spdx.org/licenses/Unicode-3.0.html). The selected grants permit redistribution with preserved notices. See [GNU's license list](https://www.gnu.org/licenses/license-list.html#Expat), [the shipped notices](../THIRD_PARTY.txt) and `scripts/notices.py`. Re-evaluate dependencies before upgrading, including build tools. SysTrace is GPL-3.0-only.
