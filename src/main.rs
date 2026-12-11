mod terminal;
mod audit;
mod bench;
mod energy;
mod linux;
mod network;
mod process;
mod store;
mod tui;

use clap::{Parser, Subcommand};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::io::{self, IsTerminal, Write};
use std::path::PathBuf;
use std::time::Duration;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(Parser)]
#[command(version, about, after_help = "No command opens the dashboard. Pipes and dumb terminals get one sample.\nKeys: 1–4 pages, / filter, ? help, q quit. No external traffic unless --ping is used.")]
struct Cli {
    #[command(subcommand)]
    command: Option<Action>,
    /// Print one machine-readable document
    #[arg(long, global = true)]
    json: bool,
    /// Print a text sample without entering the terminal UI
    #[arg(long, global = true)]
    once: bool,
    /// Refresh period in seconds, 1–60
    #[arg(long, global = true, value_parser = clap::value_parser!(u64).range(1..=60))]
    interval: Option<u64>,
    /// Sample every ten seconds and skip detailed probes on the dashboard
    #[arg(long, global = true)]
    eco: bool,
    /// midnight, monochrome, nord, catppuccin, oled, matrix or cern
    #[arg(long, global = true)]
    theme: Option<String>,
    /// Disable colors
    #[arg(long, global = true)]
    no_color: bool,
}

#[derive(Subcommand)]
enum Action {
    /// Live system overview
    Dashboard,
    /// Battery, CPU idle, power policies, PCI runtime and RAPL
    Energy,
    /// Inspect tasks, sort by CPU, group by application or show a tree
    Processes {
        #[arg(long, conflicts_with = "tree")]
        group: bool,
        #[arg(long)]
        tree: bool,
        /// Match a substring of the task or application
        #[arg(long, default_value = "")]
        search: String,
    },
    /// Local addresses, sockets, counters, routes and DNS
    Network {
        /// Explicitly send two ICMP probes to this host
        #[arg(long)]
        ping: Option<String>,
    },
    /// Read-only observations and supporting inventory
    Audit,
    /// Inspect systemd startup and critical path
    Boot,
    /// Record a named workload without generating load
    Benchmark {
        #[arg(long, default_value_t = 60, value_parser = clap::value_parser!(u64).range(1..=86400))]
        duration: u64,
        #[arg(long, default_value = "baseline")]
        name: String,
    },
    /// Compare two named recordings, including metric coverage
    Compare { before: String, after: String },
    /// Generate a self-contained HTML report from one or two recordings
    Report {
        before: String,
        after: Option<String>,
        #[arg(short, long, default_value = "systrace.html")]
        output: PathBuf,
        /// Omit names and machine conditions
        #[arg(long)]
        anonymous: bool,
    },
    /// Save a point-in-time inventory or compare two inventories
    Snapshot {
        #[command(subcommand)]
        op: Snapshot,
    },
    /// Show effective settings and configuration location
    Config,
    /// Probe local capabilities and access restrictions
    Doctor,
}

#[derive(Subcommand)]
enum Snapshot {
    Save {
        name: String,
        /// Only retain aggregate resource metrics
        #[arg(long)]
        anonymous: bool,
    },
    Diff { before: String, after: String },
}

#[derive(Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Settings {
    theme: String,
    interval: u64,
    eco: bool,
    accent: Option<String>,
    memory_alert_pct: u8,
}

impl Default for Settings {
    fn default() -> Self {
        Self { theme: "midnight".into(), interval: 2, eco: false, accent: None, memory_alert_pct: 90 }
    }
}

fn pair(detail: bool) -> linux::Sample {
    let mut s = linux::Sampler::new();
    s.sample(detail);
    std::thread::sleep(Duration::from_millis(250));
    s.sample(detail)
}

fn doctor() -> Value {
    let probe = |path| std::fs::File::open(path).map(|_| "readable".to_owned()).unwrap_or_else(|e| e.to_string());
    let s = linux::Sampler::new().sample(true);
    json!({
        "version":env!("CARGO_PKG_VERSION"), "architecture":std::env::consts::ARCH,
        "proc":probe("/proc/stat"), "pss_self":probe("/proc/self/smaps_rollup"),
        "memory_pressure":probe("/proc/pressure/memory"), "irq":probe("/proc/interrupts"),
        "energy_uj":probe("/sys/class/powercap/intel-rapl:0/energy_uj"),
        "systemd_analyze":network::local("systemd-analyze", &["time"]).is_some(),
        "batteries":s.batteries.len(), "gpu":s.gpus, "cpu_temperature":s.cpu_temp_c.is_some(),
        "processes_visible":linux::dirs("/proc").iter().filter(|p| p.file_name().unwrap().to_string_lossy().parse::<i32>().is_ok()).count(),
        "state":store::base("XDG_STATE_HOME", ".local/state").ok()
    })
}

fn matches_task(p: &process::Process, search: &str) -> bool {
    p.name.to_lowercase().contains(search) || p.app.to_lowercase().contains(search) || p.pid.to_string() == search
}

fn execute(cli: Cli) -> Result<Option<Value>> {
    let config = store::base("XDG_CONFIG_HOME", ".config").ok().map(|p| p.join("config.json"));
    let mut cfg = Settings::default();
    if let Some(p) = &config {
        if p.try_exists()? {
            cfg = serde_json::from_slice(&std::fs::read(p)?)
                .map_err(|e| format!("{}: {e}", p.display()))?;
        }
    }
    cfg.eco |= cli.eco;
    cfg.interval = cli.interval.unwrap_or(cfg.interval);
    if cfg.eco { cfg.interval = cfg.interval.max(10); }
    if !(1..=60).contains(&cfg.interval) || cfg.memory_alert_pct > 100 {
        return Err("invalid interval (1–60) or memory threshold (0–100)".into());
    }
    if let Some(theme) = cli.theme { cfg.theme = theme; }
    let no_color = cli.no_color || std::env::var_os("NO_COLOR").is_some();
    let palette = tui::palette(&cfg, no_color)?;
    let action = cli.command.unwrap_or(Action::Dashboard);
    let interactive = !cli.once && !cli.json && io::stdin().is_terminal() && io::stdout().is_terminal()
        && !matches!(std::env::var("TERM").as_deref(), Ok("dumb" | "") | Err(_));
    if interactive && matches!(action, Action::Dashboard | Action::Processes { .. } | Action::Energy | Action::Network { ping: None }) {
        tui::run(action, cfg, palette)?;
        return Ok(None);
    }
    let value = match action {
        Action::Dashboard => json!(pair(true)),
        Action::Energy => {
            let sources = energy::wake_sources();
            let prev = audit::irqs();
            let s = pair(true);
            let mut deltas: Vec<_> = audit::irqs().into_iter().filter_map(|(id, count)| {
                let d = count.checked_sub(*prev.get(&id)?)?;
                (d > 0).then_some((d, id))
            }).collect();
            deltas.sort_by(|a, b| b.cmp(a));
            deltas.truncate(12);
            json!({"sample":s, "power":energy::info(), "irq_deltas_not_wakeups":deltas, "suspend_wakeup_counts":sources})
        }
        Action::Processes { group, tree, search } => {
            let mut previous = Default::default();
            process::scan(&mut previous, false);
            std::thread::sleep(Duration::from_millis(250));
            let mut rows = process::scan(&mut previous, true);
            let query = search.to_lowercase();
            rows.retain(|p| matches_task(p, &query));
            rows.sort_by(|a, b| b.cpu_pct.partial_cmp(&a.cpu_pct).unwrap_or(std::cmp::Ordering::Equal));
            if group { json!(process::groups(&rows)) }
            else if tree {
                json!(process::tree(&rows).into_iter().map(|(i, depth)| json!({"depth":depth,"task":rows[i]})).collect::<Vec<_>>())
            } else { json!(rows) }
        }
        Action::Network { ping } => json!({"interfaces":pair(false).links, "network":network::inspect(ping.as_deref())?}),
        Action::Audit => {
            let inv = audit::inventory();
            let apps = process::groups(&process::scan(&mut Default::default(), true));
            let s = pair(false);
            json!({"findings":audit::findings(&s, &inv, &apps), "inventory":inv,
                   "applications":apps, "memory":s.memory, "interrupts_s":s.irq_s})
        }
        Action::Boot => json!(audit::boot()),
        Action::Benchmark { duration, name } => bench::record(&name, duration, cfg.interval)?,
        Action::Compare { before, after } => bench::compare(&before, &after)?,
        Action::Report { before, after, output, anonymous } => bench::report(&before, after.as_deref(), &output, anonymous)?,
        Action::Snapshot { op: Snapshot::Save { name, anonymous } } => store::snapshot(&name, anonymous)?,
        Action::Snapshot { op: Snapshot::Diff { before, after } } => {
            let a = store::load::<Value>("snapshot", &before)?;
            let b = store::load::<Value>("snapshot", &after)?;
            if a["anonymous"] != b["anonymous"] { return Err("cannot mix anonymous and detailed snapshots".into()); }
            store::diff(&a, &b)
        }
        Action::Config => json!({"path":config, "settings":cfg}),
        Action::Doctor => doctor(),
    };
    Ok(Some(value))
}

fn text(v: &Value, depth: usize, out: &mut String) {
    let indent = "  ".repeat(depth);
    match v {
        Value::Object(map) if !map.is_empty() => {
            for (key, val) in map {
                out.push_str(&format!("{indent}{key}"));
                if val.is_object() || val.is_array() { out.push('\n'); }
                else { out.push_str("  "); }
                text(val, depth + 1, out);
            }
        }
        Value::Array(rows) if !rows.is_empty() => {
            for val in rows {
                if !val.is_object() { out.push_str(&indent); }
                text(val, depth + 1, out);
                if val.is_object() { out.push('\n'); }
            }
        }
        Value::Null => out.push_str("unavailable\n"),
        Value::String(s) => out.push_str(&format!("{s}\n")),
        Value::Number(n) if n.is_f64() => out.push_str(&format!("{:.3}\n", n.as_f64().unwrap())),
        _ => out.push_str(&format!("{v}\n")),
    }
}

fn main() {
    let cli = Cli::parse();
    let json = cli.json;
    let result = execute(cli).and_then(|value| {
        if let Some(v) = value {
            let mut out = String::new();
            if json { out = serde_json::to_string(&v)?; out.push('\n'); }
            else {
                text(&v, 0, &mut out);
                out.retain(|c| !c.is_control() || c == '\n');
            }
            io::stdout().write_all(out.as_bytes())?;
        }
        Ok(())
    });
    if let Err(e) = result {
        if e.downcast_ref::<io::Error>().is_some_and(|e| e.kind() == io::ErrorKind::BrokenPipe) { return; }
        eprintln!("systrace: {}", e.to_string().escape_debug());
        std::process::exit(1);
    }
}
