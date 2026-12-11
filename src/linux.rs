use crate::energy::{self, Battery};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Instant;

pub fn read(path: impl AsRef<Path>) -> Option<String> {
    let mut s = fs::read_to_string(path).ok()?;
    s.truncate(s.trim_end().len());
    Some(s)
}
pub fn number(path: impl AsRef<Path>) -> Option<u64> {
    // sysfs numeric attributes fit in one page and return the value in one read.
    let mut buf = [0; 64];
    let n = fs::File::open(path).ok()?.read(&mut buf).ok()?;
    if n == buf.len() { return None; }
    std::str::from_utf8(&buf[..n]).ok()?.trim().parse().ok()
}
pub fn dirs(path: impl AsRef<Path>) -> Vec<PathBuf> {
    let mut list: Vec<_> = fs::read_dir(path).into_iter().flatten().flatten().map(|e| e.path()).collect();
    list.sort();
    list
}
pub fn field(text: &str, name: &str) -> Option<u64> {
    text.lines().find_map(|s| s.strip_prefix(name))?.split_whitespace().next()?.parse().ok()
}

#[derive(Default, Debug, Serialize, Deserialize)]
pub struct Memory {
    pub total_kib: Option<u64>,
    pub available_kib: Option<u64>,
    pub used_kib: Option<u64>,
    pub cached_kib: Option<u64>,
    pub swap_kib: Option<u64>,
    pub swap_used_kib: Option<u64>,
    pub psi_some_10: Option<f64>,
}

fn memory(data: &str, psi: &str) -> Memory {
    let total = field(data, "MemTotal:");
    let avail = field(data, "MemAvailable:");
    let swap = field(data, "SwapTotal:");
    Memory {
        total_kib: total, available_kib: avail, cached_kib: field(data, "Cached:"),
        used_kib: total.zip(avail).and_then(|(a, b)| a.checked_sub(b)),
        swap_kib: swap,
        swap_used_kib: swap.zip(field(data, "SwapFree:")).and_then(|(a, b)| a.checked_sub(b)),
        psi_some_10: psi.strip_prefix("some avg10=").and_then(|s| s.split_whitespace().next()?.parse().ok()),
    }
}

type Pair = (u64, u64);
fn cpu(line: &str) -> Option<Pair> {
    let mut fields = line.split_whitespace().skip(1);
    let mut ticks = [0u64; 8];
    for v in &mut ticks { *v = fields.next()?.parse().ok()?; }
    Some((ticks.iter().sum(), ticks[3] + ticks[4]))
}
fn busy(old: Pair, new: Pair) -> Option<f64> {
    let total = new.0.checked_sub(old.0)?;
    let used = total.checked_sub(new.1.checked_sub(old.1)?)?;
    (total > 0).then(|| 100. * used as f64 / total as f64)
}

#[derive(Default, Serialize, Deserialize)]
pub struct Link {
    pub rx: u64,
    pub tx: u64,
    pub rx_bps: Option<f64>,
    pub tx_bps: Option<f64>,
    pub errors: u64,
    pub drops: u64,
}
fn links(text: &str) -> BTreeMap<String, Link> {
    text.lines().filter_map(|line| {
        let (name, data) = line.rsplit_once(':')?;
        let n: Vec<u64> = data.split_whitespace().map(str::parse).collect::<Result<_, _>>().ok()?;
        if n.len() < 12 { return None; }
        Some((name.trim().into(), Link {
            rx: n[0], tx: n[8], errors: n[2] + n[10], drops: n[3] + n[11], ..Link::default()
        }))
    }).collect()
}

fn disks(names: &[String]) -> Option<Pair> {
    let data = read("/proc/diskstats")?;
    let (mut r, mut w, mut count) = (0u64, 0u64, 0);
    for line in data.lines() {
        let mut f = line.split_whitespace();
        let name = f.nth(2)?;
        if names.iter().any(|s| s == name) {
            r += f.nth(2)?.parse::<u64>().ok()?;
            w += f.nth(3)?.parse::<u64>().ok()?;
            count += 1;
        }
    }
    (count != 0 && count == names.len()).then_some((r * 512, w * 512))
}

#[derive(Serialize, Deserialize)]
pub struct Gpu {
    pub card: String,
    pub runtime: Option<String>,
    pub busy_pct: Option<u64>,
    pub vram_bytes: Option<u64>,
    pub total_bytes: Option<u64>,
}
fn gpu(p: &Path) -> Option<Gpu> {
    let card = p.file_name()?.to_str()?;
    card.strip_prefix("card")?.parse::<u32>().ok()?;
    let d = p.join("device");
    let runtime = read(d.join("power/runtime_status"));
    let metric = |key| (runtime.as_deref() != Some("suspended")).then(|| number(d.join(key))).flatten();
    Some(Gpu {
        card: card.into(), busy_pct: metric("gpu_busy_percent"),
        vram_bytes: metric("mem_info_vram_used"), total_bytes: metric("mem_info_vram_total"), runtime,
    })
}

#[derive(Default, Serialize, Deserialize)]
pub struct Sample {
    pub elapsed_s: f64,
    pub interval_s: f64,
    pub uptime_s: Option<f64>,
    pub load: Vec<f64>,
    pub cpu_pct: Option<f64>,
    pub cores: BTreeMap<String, Option<f64>>,
    pub mhz: BTreeMap<String, u64>,
    pub memory: Memory,
    pub cpu_temp_c: Option<f64>,
    pub read_bps: Option<f64>,
    pub write_bps: Option<f64>,
    pub links: BTreeMap<String, Link>,
    pub rx_bps: Option<f64>,
    pub tx_bps: Option<f64>,
    pub batteries: Vec<Battery>,
    pub discharge_w: Option<f64>,
    pub package_w: Option<f64>,
    pub irq_s: Option<f64>,
    pub idle_entries_cpu0_s: Option<f64>,
    pub gpus: Vec<Gpu>,
}

#[derive(Default)]
struct Counters {
    cores: BTreeMap<String, Pair>,
    links: BTreeMap<String, Pair>,
    disk: Option<Pair>,
    irq: Option<u64>,
    idle: Option<u64>,
    package: Option<Pair>,
}

#[derive(Default)]
struct Hardware {
    temps: Vec<PathBuf>,
    disks: Vec<String>,
    cards: Vec<PathBuf>,
    battery_paths: Vec<PathBuf>,
    idle_paths: Vec<PathBuf>,
}
impl Hardware {
    fn detect() -> Self {
        let mut hw = Self::default();
        for p in dirs("/sys/class/hwmon") {
            if matches!(read(p.join("name")).as_deref(), Some("coretemp" | "k10temp" | "zenpower" | "cpu_thermal")) {
                hw.temps.push(p.join("temp1_input"));
            }
        }
        for p in dirs("/sys/block") {
            if p.join("device").exists() {
                hw.disks.push(p.file_name().unwrap().to_string_lossy().into());
            }
        }
        hw.cards = dirs("/sys/class/drm");
        hw.battery_paths = dirs("/sys/class/power_supply").into_iter()
            .filter(|p| read(p.join("type")).as_deref() == Some("Battery")).collect();
        hw.idle_paths = dirs("/sys/devices/system/cpu/cpu0/cpuidle");
        hw
    }
}

pub struct Sampler {
    start: Instant,
    last: Option<f64>,
    prev: Counters,
    hw: Hardware,
    refresh: f64,
}

impl Sampler {
    pub fn new() -> Self {
        Self { start: Instant::now(), last: None, prev: Counters::default(), hw: Hardware::default(), refresh: 0. }
    }

    pub fn sample(&mut self, detailed: bool) -> Sample {
        let now = self.start.elapsed().as_secs_f64();
        let dt = now - self.last.replace(now).unwrap_or(now);
        if now >= self.refresh {
            let hw = Hardware::detect();
            if hw.disks != self.hw.disks { self.prev.disk = None; }
            self.hw = hw;
            self.refresh = now + 60.;
        }
        let rate = |a: u64, b: u64| {
            let delta = b.checked_sub(a)?;
            (dt > 0.).then(|| delta as f64 / dt)
        };
        let mut s = Sample { elapsed_s: now, interval_s: dt, ..Sample::default() };
        let mut next = Counters::default();
        let stat = read("/proc/stat").unwrap_or_default();
        for line in stat.lines().take_while(|l| l.starts_with("cpu")) {
            let Some(ticks) = cpu(line) else { continue };
            let name = line.split_whitespace().next().unwrap();
            let usage = self.prev.cores.get(name).and_then(|old| busy(*old, ticks));
            next.cores.insert(name.into(), ticks);
            if name == "cpu" { s.cpu_pct = usage; } else {
                s.cores.insert(name.into(), usage);
                if detailed {
                    let path = format!("/sys/devices/system/cpu/{name}/cpufreq/scaling_cur_freq");
                    if let Some(khz) = number(path) { s.mhz.insert(name.into(), khz / 1000); }
                }
            }
        }
        next.irq = field(&stat, "intr ");
        s.irq_s = self.prev.irq.zip(next.irq).and_then(|(a, b)| rate(a, b));
        if detailed {
            next.idle = energy::idle_entries(&self.hw.idle_paths);
            s.idle_entries_cpu0_s = self.prev.idle.zip(next.idle).and_then(|(a, b)| rate(a, b));
            s.gpus = self.hw.cards.iter().filter_map(|p| gpu(p)).collect();
        }
        next.package = energy::package();
        if let (Some((a, max)), Some((b, limit))) = (self.prev.package, next.package) {
            if max == limit && a <= max && b <= max && dt > 0. {
                let delta = if b >= a { b - a } else { (max - a) + b };
                s.package_w = Some(delta as f64 / dt / 1e6);
            }
        }
        s.memory = memory(&read("/proc/meminfo").unwrap_or_default(),
                          &read("/proc/pressure/memory").unwrap_or_default());
        s.uptime_s = read("/proc/uptime").and_then(|x| x.split_whitespace().next()?.parse().ok());
        s.load = read("/proc/loadavg").unwrap_or_default().split_whitespace().take(3)
            .filter_map(|x| x.parse().ok()).collect();
        s.cpu_temp_c = self.hw.temps.iter().filter_map(number).max().map(|t| t as f64 / 1000.);
        next.disk = disks(&self.hw.disks);
        if let (Some(a), Some(b)) = (self.prev.disk, next.disk) {
            s.read_bps = rate(a.0, b.0);
            s.write_bps = rate(a.1, b.1);
        }
        s.links = links(&read("/proc/net/dev").unwrap_or_default());
        for (name, link) in &mut s.links {
            if let Some(&(r, w)) = self.prev.links.get(name) {
                link.rx_bps = rate(r, link.rx);
                link.tx_bps = rate(w, link.tx);
            }
            next.links.insert(name.clone(), (link.rx, link.tx));
        }
        let external = || s.links.iter().filter(|(k, _)| *k != "lo").map(|(_, v)| v);
        if external().next().is_some() {
            s.rx_bps = external().map(|x| x.rx_bps).sum();
            s.tx_bps = external().map(|x| x.tx_bps).sum();
        }
        s.batteries = energy::batteries(&self.hw.battery_paths);
        s.discharge_w = energy::watts(&s.batteries);
        self.prev = next;
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn guest_and_wait() {
        assert_eq!(cpu("cpu 20 1 5 70 4 0 0 0 6 1"), Some((100, 74)));
        assert_eq!(busy((100, 74), (200, 154)), Some(20.));
        assert_eq!(busy((100, 20), (10, 0)), None);
        assert_eq!(busy((10, 0), (10, 0)), None);
    }
    #[test]
    fn memory_pressure() {
        let m = memory("MemTotal: 1000 kB\nMemAvailable: 360 kB\nCached: 70 kB", "some avg10=2.40 avg60=2");
        assert_eq!((m.used_kib, m.psi_some_10), (Some(640), Some(2.4)));
        assert_eq!(memory("", "").used_kib, None);
    }
    #[test]
    fn missing_devices() {
        assert!(gpu(Path::new("/missing/card0")).unwrap().busy_pct.is_none());
        assert!(gpu(Path::new("/missing/card0-HDMI")).is_none());
        assert!(links("unreadable").is_empty());
    }
}
