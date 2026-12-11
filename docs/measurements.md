# Measurement notebook

## Cost of SysTrace

```sh
cargo build --release --locked
NO_COLOR=1 python3 benchmarks/measure.py target/release/systrace --seconds 30 --starts 15
```

Recorded locally on Fedora 45 x86-64, Intel Core i5-12450HX, 12 logical CPUs, 24 GB installed, battery full. Rust 1.100.0, size optimization, LTO, one codegen unit, symbols stripped, build paths remapped. The benchmark opens a fresh 110×28 PTY and waits for the last row of the first frame. Durations use monotonic time. The 15 process starts are consecutive with warm caches. The terminal emulator and physical screen are excluded. No initial toolchain build is counted.

Each 30 s run includes startup and teardown. CPU is 100 × user plus system CPU seconds from wait4 divided by elapsed wall seconds. RSS and high-water RSS come from /proc/PID/status just before quit. Reads are syscr, including more than sensor reads. Storage writes use write_bytes. Voluntary context switches are scheduler data, not a hardware wakeup count. No power attribution or heap profiler was available. NO_COLOR was set. The PID and network namespaces were restricted. Full desktops, many PSS mappings, an active graphical terminal and large socket tables can cost substantially more.

| View | RSS KiB | One core % | Read calls | Voluntary switches | Storage writes |
|---|---:|---:|---:|---:|---:|
| Overview 2 s | 3300 | 0.1099 | 1013 | 27 | 0 |
| Processes 2 s | 3240 | 0.1510 | 2147 | 28 | 0 |
| Eco 10 s | 3356 | 0.0218 | 170 | 4 | 0 |
| Paused after first frame | 3252 | 0.0156 | 104 | 3 | 0 |

All four runs observed one thread. Median startup 2.215 ms. The local binary is 1,165,000 bytes. [Raw data](../benchmarks/fedora.json). Regenerate the plot with `python3 benchmarks/plot.py`.

The earlier optimization pass used separate 12 s runs [before](../benchmarks/before.json) and [after](../benchmarks/after.json). Reusing discovered battery and idle paths, stack-buffer numeric reads, borrowing task rows and caching expensive PSS values reduced overview read calls from 554 to 428 and process view calls from 1262 to 898. Overview CPU changed from 0.1149% to 0.1153%, too small to infer an improvement. The binary grew. No comparison to htop, btop or PowerTOP was possible on this host. Heap allocations, exact wakeups and self-induced battery drain remain unmeasured.

## Comparing desktops

1. Record the kernel, desktop build, CPU policy, brightness, refresh rate, radios, peripherals, power source and workload. Keep ambient temperature similar. Close competing monitors, pause nonessential interactive activity and let the system stabilize.
2. For battery tests stay unplugged and avoid sleep. Use the same state-of-charge range. For AC comparisons use an external energy meter if whole-system power matters.
3. Run `systrace benchmark --duration 300 --interval 2 --name before1`. Change exactly one setting. Recreate the workload and repeat as `after1`. Alternate order and collect at least three pairs. Keep raw recordings and compare medians and spread.
4. Use `systrace compare before1 after1 --json` and `systrace report before1 after1 --anonymous -o test1.html`. The signed difference is after minus before. A lower mean is not necessarily better if the work took longer.
5. Check duration, sample count and valid seconds per metric. Means weight observed intervals. Peaks are sampled maxima. Battery integration requires valid endpoints. Graphs share a vertical maximum for each metric, each series spans its own duration. Missing data breaks the path. Unsampled spikes are lost.

The [example report](../examples/comparison.html) used two consecutive 15 s runs at one-second intervals on the same host with no deliberate setting change. Global CPU averaged 2.114% and 1.913%. RAM averaged 4976.60 and 4973.97 MiB. Other development activity continued. These differences illustrate variation. Neither battery nor RAPL power was observable.
