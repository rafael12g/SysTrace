use crate::energy::{self, PowerInfo};
use crate::linux::{dirs, read, Sample};
use crate::network::local;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Default, Serialize, Deserialize)]
pub struct Boot {
    pub time: Option<String>,
    pub blame: Option<Vec<String>>,
    pub critical_chain: Option<String>,
    pub guidance: String,
}

pub fn boot() -> Boot {
    let analyze = |arg: &str| local("systemd-analyze", &[arg]);
    Boot {
        time: analyze("time"),
        blame: analyze("blame").map(|s| s.lines().take(20).map(str::to_string).collect()),
        critical_chain: analyze("critical-chain"),
        guidance: "Check repeated delays on the critical chain across boots. Units run in parallel. Inspect logs and dependencies before changing anything.".into(),
    }
}

fn services(command: &str, state: &str) -> Option<Vec<String>> {
    let data = local("systemctl", &[command, "--type=service", state, "--no-pager", "--no-legend", "--plain"])?;
    Some(data.lines().filter_map(|line| line.split_whitespace().next().map(str::to_string)).collect())
}

fn autostart() -> BTreeMap<String, bool> {
    let mut list = BTreeMap::new();
    let config = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from)
        .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".config")));
    for dir in [Some(PathBuf::from("/etc/xdg")), config].into_iter().flatten() {
        for p in dirs(dir.join("autostart")) {
            if p.extension().is_some_and(|s| s == "desktop") {
                if let Some(text) = read(&p) {
                    let enabled = !text.lines().any(|s| matches!(s.trim(), "Hidden=true" | "X-GNOME-Autostart-enabled=false"));
                    list.insert(p.file_name().unwrap().to_string_lossy().into(), enabled);
                }
            }
        }
    }
    list
}

pub fn irqs() -> BTreeMap<String, u64> {
    let data = read("/proc/interrupts").unwrap_or_default();
    let mut lines = data.lines();
    let n = lines.next().unwrap_or("").split_whitespace().count();
    lines.filter_map(|line| {
        let (id, rest) = line.split_once(':')?;
        let mut f = rest.split_whitespace();
        let sum: u64 = f.by_ref().take(n).map(str::parse::<u64>).sum::<Result<_, _>>().ok()?;
        Some((format!("{} {}", id.trim(), f.last()?), sum))
    }).collect()
}

#[derive(Serialize, Deserialize)]
pub struct Inventory {
    pub active: Option<Vec<String>>,
    pub enabled: Option<Vec<String>>,
    pub autostart: BTreeMap<String, bool>,
    pub zram: Vec<String>,
    pub swappiness: Option<u64>,
    pub root_used_pct: Option<f64>,
    pub recent_errors: Option<usize>,
    pub power: PowerInfo,
}

pub fn inventory() -> Inventory {
    let zram = dirs("/sys/block").iter().filter_map(|p| {
        let name = p.file_name()?.to_str()?;
        name.starts_with("zram").then(|| name.to_string())
    }).collect();
    let root_used_pct = local("df", &["--output=pcent", "/"]).and_then(|s|
        s.lines().nth(1)?.trim().trim_end_matches('%').parse().ok());
    let recent_errors = local("journalctl", &["-b", "-p", "err", "-n", "50", "-q", "--no-pager"])
        .map(|s| s.lines().count());
    Inventory {
        active: services("list-units", "--state=running"),
        enabled: services("list-unit-files", "--state=enabled"),
        autostart: autostart(), zram, root_used_pct, recent_errors,
        swappiness: crate::linux::number("/proc/sys/vm/swappiness"), power: energy::info(),
    }
}

#[derive(Serialize)]
pub struct Finding {
    pub observation: &'static str,
    pub evidence: String,
    pub confidence: &'static str,
    pub impact: &'static str,
    pub recommendation: &'static str,
    pub risk: &'static str,
    pub verify: &'static str,
    pub restore: &'static str,
}

pub fn findings(s: &Sample, inv: &Inventory, apps: &[crate::process::Group]) -> Vec<Finding> {
    let mut out = vec![];
    let mut add = |observation, evidence, confidence, impact, recommendation, risk, verify, restore| {
        out.push(Finding { observation, evidence, confidence, impact, recommendation, risk, verify, restore });
    };
    if let Some(psi) = s.memory.psi_some_10.filter(|v| *v >= 5.) {
        add("Memory stalls", format!("PSI some avg10={psi}% swap={:?} zram={:?}", s.memory.swap_kib, inv.zram),
            "high", "Interactive latency", "Save work and close one large application",
            "Unsaved work", "cat /proc/pressure/memory", "Reopen the application");
    }
    if let Some(p) = inv.root_used_pct.filter(|v| *v >= 90.) {
        add("Root volume near capacity", format!("{p}% used"), "high", "Writes may fail",
            "Inspect large files and move verified backups", "Loss if removed without backup",
            "df -h /", "Restore from the verified copy");
    }
    if inv.power.governors.contains_key("performance") && s.discharge_w.is_some() {
        add("Performance governor on battery", format!("{:?}", inv.power.governors), "medium",
            "Possible idle energy cost", "Trial a balanced desktop profile", "Reduced throughput",
            "Compare identical battery runs", "Select the original profile");
    }
    let pinned: Vec<_> = inv.power.pci.iter().filter(|(_, v)| *v == "active on").map(|(k, _)| k).collect();
    if !pinned.is_empty() {
        add("Runtime suspend forbidden", format!("{pinned:?}"), "low", "Potential idle draw",
            "Identify the device and check driver support first", "Forced suspend can break I/O",
            "lspci -k", "No change recommended");
    }
    if let Some(n) = inv.recent_errors.filter(|n| *n > 0) {
        add("Visible error log lines", format!("{n} lines in last 50 error entries"), "medium",
            "Possible repeated failures", "Inspect recurring units locally", "Logs may contain secrets",
            "journalctl -b -p err -n 50", "Read only");
    }
    if let Some(rate) = s.irq_s.filter(|v| *v > 10000.) {
        add("High interrupt rate", format!("{rate:.0} IRQ/s"), "low", "Possible idle disruption",
            "Repeat at idle and compare IRQ deltas", "Interrupts are not wakeups",
            "cat /proc/interrupts", "Read only");
    }
    for g in apps.iter().filter(|g| g.pss_kib.is_some_and(|n| n >= 1048576)).take(5) {
        add("Large application footprint", format!("{} PSS {:?} KiB", g.app, g.pss_kib), "high",
            "Less memory headroom", "Check idle tabs and tasks", "Closing tasks may lose work",
            "systrace processes --group", "Restore the saved session");
    }
    out
}
