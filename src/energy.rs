use crate::linux::{dirs, number, read};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};
use std::path::Path;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Battery {
    pub name: String,
    pub status: String,
    pub percent: Option<f64>,
    pub remaining_wh: Option<f64>,
    pub full_wh: Option<f64>,
    pub design_wh: Option<f64>,
    pub health_pct: Option<f64>,
    pub discharge_w: Option<f64>,
    pub source: String,
    pub hours_est: Option<f64>,
}

pub fn battery(name: String, data: &str) -> Option<Battery> {
    let fields: BTreeMap<_, _> = data.lines()
        .filter_map(|s| s.strip_prefix("POWER_SUPPLY_")?.split_once('=')).collect();
    let field = |key: &str| fields.get(key).copied().unwrap_or("");
    if field("TYPE") != "Battery" || field("PRESENT") == "0" || field("SCOPE") == "Device" {
        return None;
    }
    let val = |key| field(key).parse::<u64>().ok().map(|x| x as f64);
    let wh = |key| val(key).map(|x| x / 1e6);
    let remaining_wh = wh("ENERGY_NOW");
    let full_wh = wh("ENERGY_FULL");
    let design_wh = wh("ENERGY_FULL_DESIGN");
    let ratio = |a: Option<f64>, b: Option<f64>| Some(a? / b.filter(|x| *x > 0.)?);
    let health_pct = ratio(full_wh, design_wh)
        .or_else(|| ratio(val("CHARGE_FULL"), val("CHARGE_FULL_DESIGN"))).map(|x| x * 100.);
    let status = field("STATUS").to_string();
    let mut source = "unavailable";
    let mut discharge_w = None;
    let mut hours_est = None;
    if status == "Discharging" {
        if let Some(w) = wh("POWER_NOW") {
            source = "power_now";
            discharge_w = Some(w);
        } else if let (Some(a), Some(v)) = (wh("CURRENT_NOW"), wh("VOLTAGE_NOW")) {
            source = "current × voltage";
            discharge_w = Some(a * v);
        }
        hours_est = ratio(remaining_wh, discharge_w)
            .or_else(|| ratio(val("CHARGE_NOW"), val("CURRENT_NOW")));
    }
    Some(Battery {
        name, status, percent: val("CAPACITY"), remaining_wh, full_wh, design_wh,
        health_pct, discharge_w, source: source.into(), hours_est,
    })
}

pub fn batteries(paths: &[std::path::PathBuf]) -> Vec<Battery> {
    paths.iter().filter_map(|p| {
        battery(p.file_name()?.to_str()?.into(), &read(p.join("uevent"))?)
    }).collect()
}

// Require complete coverage before summing across multiple batteries.
pub fn watts(b: &[Battery]) -> Option<f64> {
    if b.is_empty() { return None; }
    b.iter().map(|x| x.discharge_w).sum()
}

#[derive(Default)]
pub struct Window {
    entries: VecDeque<(f64, f64, Option<f64>)>,
    pub wh: Option<f64>,
    pub covered_s: f64,
}

impl Window {
    pub fn push(&mut self, end: f64, dt: f64, w: Option<f64>) {
        if dt <= 0. { return; }
        if let Some(w) = w {
            *self.wh.get_or_insert(0.) += dt * w / 3600.;
            self.covered_s += dt;
        }
        self.entries.push_back((end, dt, w));
        while self.entries.front().is_some_and(|x| x.0 <= end - 300.) {
            self.entries.pop_front();
        }
    }

    pub fn mean(&self, seconds: f64) -> Option<f64> {
        let start = self.entries.back()?.0 - seconds;
        let (mut joules, mut duration) = (0., 0.);
        for &(end, dt, w) in self.entries.iter().rev() {
            if end <= start { break; }
            if let Some(w) = w {
                let t = dt.min(end - start);
                joules += w * t;
                duration += t;
            }
        }
        (duration > 0.).then(|| joules / duration)
    }
}

#[derive(Default, Serialize, Deserialize)]
pub struct PowerInfo {
    pub pci: BTreeMap<String, String>,
    pub idle_cpu0_us: BTreeMap<String, u64>,
    pub rapl_domains: BTreeMap<String, Option<u64>>,
    pub governors: BTreeMap<String, usize>,
    pub epp: Option<String>,
}

pub fn info() -> PowerInfo {
    let mut out = PowerInfo::default();
    for p in dirs("/sys/bus/pci/devices") {
        let status = read(p.join("power/runtime_status")).unwrap_or_default();
        let control = read(p.join("power/control")).unwrap_or_default();
        out.pci.insert(p.file_name().unwrap().to_string_lossy().into(), format!("{status} {control}"));
    }
    for p in dirs("/sys/devices/system/cpu/cpu0/cpuidle") {
        if let (Some(name), Some(t)) = (read(p.join("name")), number(p.join("time"))) {
            out.idle_cpu0_us.insert(name, t);
        }
    }
    for p in dirs("/sys/class/powercap") {
        if let Some(name) = read(p.join("name")) {
            let id = p.file_name().unwrap().to_string_lossy();
            out.rapl_domains.insert(format!("{id} {name}"), number(p.join("energy_uj")));
        }
    }
    for p in dirs("/sys/devices/system/cpu/cpufreq") {
        if let Some(g) = read(p.join("scaling_governor")) {
            *out.governors.entry(g).or_default() += 1;
        }
    }
    out.epp = read("/sys/devices/system/cpu/cpu0/cpufreq/energy_performance_preference");
    out
}

pub fn idle_entries(paths: &[std::path::PathBuf]) -> Option<u64> {
    if paths.is_empty() { return None; }
    paths.iter().map(|p| number(p.join("usage"))).sum()
}

pub fn wake_sources() -> BTreeMap<String, Option<u64>> {
    let mut entries = BTreeMap::new();
    for p in dirs("/sys/class/wakeup") {
        if let Some(name) = read(p.join("name")) {
            let key = format!("{} {name}", p.file_name().unwrap().to_string_lossy());
            entries.insert(key, number(p.join("wakeup_count")));
        }
    }
    entries
}

pub fn package() -> Option<(u64, u64)> {
    let p = Path::new("/sys/class/powercap/intel-rapl:0");
    if !read(p.join("name"))?.starts_with("package") { return None; }
    Some((number(p.join("energy_uj"))?, number(p.join("max_energy_range_uj"))?))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn charge_fallback() {
        let b = battery("BAT".into(), include_str!("../tests/fixtures/charge")).unwrap();
        assert_eq!((b.discharge_w, b.hours_est, b.health_pct), (Some(12.), Some(3.), Some(80.)));
        assert_eq!(b.full_wh, None);
        assert!(watts(&[]).is_none());
        assert!(battery(String::new(), "").is_none());
    }
    #[test]
    fn full_is_not_zero_draw() {
        let data = "POWER_SUPPLY_TYPE=Battery\nPOWER_SUPPLY_STATUS=Full\nPOWER_SUPPLY_POWER_NOW=0";
        let b = battery("BAT".into(), data).unwrap();
        assert_eq!((b.discharge_w, b.hours_est), (None, None));
    }
    #[test]
    fn time_weighted() {
        let mut w = Window::default();
        w.push(10., 10., Some(30.));
        w.push(30., 20., Some(15.));
        assert_eq!(w.mean(30.), Some(20.));
        assert_eq!(w.mean(15.), Some(15.));
        w.push(350., 320., None);
        assert_eq!(w.mean(300.), None);
        assert_eq!(w.covered_s, 30.);
    }
}
