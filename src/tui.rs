use crate::{energy, linux, network, process, terminal::Terminal, Action, Result, Settings};
use linux::Sample;
use std::collections::{HashMap, VecDeque};
use std::time::{Duration, Instant};

pub struct Palette([String; 4]);

pub fn palette(cfg: &Settings, off: bool) -> Result<Palette> {
    let mut colors = match cfg.theme.as_str() {
        "midnight" => ["54e4c5", "dae6fa", "8499b4", "ff9963"],
        "nord" => ["88c0d0", "eceff4", "92a3bf", "ebcb8b"],
        "catppuccin" => ["cba6f7", "cdd6f4", "9399b2", "fab387"],
        "oled" => ["00ffff", "ffffff", "959595", "ff6385"],
        "matrix" => ["00ff58", "bcffca", "64af7e", "edff75"],
        "cern" => ["55b4ff", "e4f2ff", "81a0bc", "ffe04f"],
        "monochrome" => ["ffffff"; 4],
        _ => return Err("unknown theme, see --help".into()),
    };
    if let Some(hex) = &cfg.accent {
        if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err("accent must be six hexadecimal digits".into());
        }
        colors[0] = hex;
    }
    Ok(Palette(colors.map(|hex| {
        if off || cfg.theme == "monochrome" { return String::new(); }
        let v = u32::from_str_radix(hex, 16).unwrap();
        format!("\x1b[38;2;{};{};{}m", v >> 16, (v >> 8) & 255, v & 255)
    })))
}

type Row = Vec<(usize, String)>;
fn line(c: usize, s: impl Into<String>) -> Row { vec![(c, s.into())] }
fn clean(s: &str) -> String {
    s.chars().map(|c| if c.is_ascii_graphic() || c == ' ' { c } else { '?' }).collect()
}
fn num(x: Option<f64>, unit: &str) -> String {
    x.map(|v| format!("{v:.1}{unit}")).unwrap_or("—".into())
}
fn gib(n: Option<u64>) -> String { num(n.map(|x| x as f64 / 1048576.), "G") }
fn rate(n: Option<f64>) -> String {
    match n {
        Some(x) if x >= 1048576. => num(Some(x / 1048576.), " MiB/s"),
        _ => num(n.map(|x| x / 1024.), " KiB/s"),
    }
}
fn bar(n: usize, pct: Option<f64>) -> Row {
    let filled = (pct.unwrap_or(0.).clamp(0., 100.) * n as f64 / 100.).round() as usize;
    let filled = filled.max(usize::from(n > 0 && pct.is_some_and(|x| x > 0.)));
    vec![(if filled * 10 > n * 9 { 3 } else { 0 }, "━".repeat(filled)), (2, "┄".repeat(n - filled))]
}
fn render(rows: Vec<Row>, w: usize, h: usize, palette: &Palette) -> Vec<String> {
    let mut frame = Vec::new();
    for row in rows.into_iter().take(h) {
        let mut left = w.saturating_sub(1);
        let mut s = String::new();
        for (c, part) in row {
            if left == 0 { break; }
            s.push_str(&palette.0[c]);
            for ch in part.chars().filter(|ch| !ch.is_control()).take(left) {
                s.push(ch);
                left -= 1;
            }
        }
        if !palette.0[0].is_empty() { s.push_str("\x1b[0m"); }
        frame.push(s);
    }
    frame.resize(h, String::new());
    frame
}

#[derive(Default)]
struct Ui {
    page: u8,
    history: VecDeque<[Option<f64>; 4]>,
    power: energy::Window,
    info: energy::PowerInfo,
    net: Option<network::Network>,
    rows: Vec<process::Process>,
    previous: HashMap<(i32, u64), (Instant, f64)>,
    group: bool,
    tree: bool,
    sort: usize,
    cursor: usize,
    query: String,
    editing: bool,
    help: bool,
    selected: Option<(i32, u64)>,
    confirm: Option<(i32, u64)>,
    message: String,
    paused: bool,
}

impl Ui {
    fn spark(&self, n: usize, col: usize) -> String {
        let stream = || self.history.iter().skip(self.history.len().saturating_sub(n)).map(|row| row[col]);
        let max = if col < 2 { 100. } else { stream().flatten().fold(0.001, f64::max) };
        let blocks = ['▁','▂','▃','▄','▅','▆','▇','█'];
        let mut graph = String::new();
        graph.extend(stream().map(|v| match v {
            Some(x) => blocks[(x / max * 7.).round().clamp(0., 7.) as usize], None => '·',
        }));
        graph.push_str(&" ".repeat(n.saturating_sub(self.history.len())));
        graph
    }

    fn dashboard(&self, s: &Sample, w: usize, h: usize, cfg: &Settings) -> Vec<Row> {
        let mem = &s.memory;
        let ram = self.history.back().and_then(|r| r[1]);
        let n = (w.saturating_sub(23) / 2).min(42);
        let graph = w.saturating_sub(n + 23);
        let mut lines = vec![];
        let uptime = s.uptime_s.map(|v| format!("{:02}h {:02}m", v as u64 / 3600, v as u64 / 60 % 60)).unwrap_or("—".into());
        lines.push(line(2, format!("  UP  {uptime}     LOAD  {:?}    {} logical CPUs",
            s.load, s.cores.len())));
        let spacious = h >= 22 + s.gpus.len() + s.cores.len().div_ceil((w.saturating_sub(3) / 25).max(1));
        if spacious { lines.push(vec![]); }
        for (i, label, value, suffix) in [
            (0, "CPU", s.cpu_pct, "%"), (1, "RAM", ram, "%"),
        ] {
            let mut row = vec![(1, format!("  {label}  {:>7}   ", num(value, suffix)))];
            row.extend(bar(n, value));
            row.push((0, format!("   {}", self.spark(graph, i))));
            lines.push(row);
        }
        let alert = ram.is_some_and(|x| x >= cfg.memory_alert_pct as f64);
        lines.push(line(if alert { 3 } else { 1 }, format!(
            "  {}{} / {}   avail {}   cache {}   swap {} / {}   PSI {}",
            if alert { "HIGH  " } else { "" }, gib(mem.used_kib), gib(mem.total_kib),
            gib(mem.available_kib), gib(mem.cached_kib), gib(mem.swap_used_kib), gib(mem.swap_kib),
            num(mem.psi_some_10, "%"))));
        let cores = {
            let mut cores: Vec<_> = s.cores.iter().collect();
            cores.sort_by_key(|(k, _)| k[3..].parse::<usize>().unwrap_or_default());
            cores
        };
        let cols = (w.saturating_sub(3) / 25).max(1);
        if spacious { lines.push(vec![]); }
        lines.push(vec![(0, "  ┌ PROCESSOR".into()), (1, format!("    {}    {} IRQ/s", num(s.cpu_temp_c, "°C"), num(s.irq_s, ""))),
                        (2, "    / MHz".into())]);
        for chunk in cores.chunks(cols) {
            let mut row = line(2, "  ");
            for (id, value) in chunk {
                row.push((2, format!("{:>2} ", &id[3..])));
                row.extend(bar(6, **value));
                let freq = s.mhz.get(id.as_str()).map(|x| format!("{x}M")).unwrap_or("—".into());
                row.push((1, format!(" {:>6} {freq:>5}  ", num(**value, "%"))));
            }
            lines.push(row);
        }
        for g in &s.gpus {
            lines.push(line(2, format!("  GPU  {}   {}    busy {}    VRAM {} / {}",
                g.card, g.runtime.as_deref().unwrap_or("—"), num(g.busy_pct.map(|v| v as f64), "%"),
                gib(g.vram_bytes.map(|n| n / 1024)), gib(g.total_bytes.map(|n| n / 1024)))));
        }
        if spacious { lines.push(vec![]); }
        lines.push(line(0, "  ┌ THROUGHPUT"));
        lines.push(vec![(1, format!("  DISK  R {:>12}   W {:>12}", rate(s.read_bps), rate(s.write_bps))),
                        (0, format!("   {}", self.spark(w.saturating_sub(44), 2)))]);
        lines.push(line(1, format!("  NET   ↓ {:>12}   ↑ {:>12}    {} interfaces", rate(s.rx_bps), rate(s.tx_bps), s.links.len())));
        if spacious { lines.push(vec![]); }
        lines.push(line(0, "  ┌ POWER"));
        lines.extend(self.battery(s, w, false));
        lines
    }

    fn battery(&self, s: &Sample, w: usize, full: bool) -> Vec<Row> {
        let mut rows = vec![];
        for b in &s.batteries {
            let mut r = line(1, format!("  {}  {:>7}  ", b.name, num(b.percent, "%")));
            r.extend(bar((w / 4).min(28), b.percent));
            r.push((1, format!("   {}    health {}", b.status, num(b.health_pct, "%"))));
            rows.push(r);
            if full {
                rows.push(line(1, format!("  Remaining {}   full {}   design {}   est. {}",
                    num(b.remaining_wh, " Wh"), num(b.full_wh, " Wh"), num(b.design_wh, " Wh"), num(b.hours_est, " h"))));
                rows.push(line(2, format!("  Discharge {}   via {}", num(b.discharge_w, " W"), b.source)));
            }
        }
        if s.batteries.is_empty() { rows.push(line(2, "  No system battery visible")); }
        rows.push(line(1, format!("  Discharge {}    RAPL pkg {}    session {}",
            num(s.discharge_w, " W"), num(s.package_w, " W"), num(self.power.wh.map(|x| x * 1000.), " mWh"))));
        if full {
            rows.push(line(0, format!("  {}", self.spark(w.saturating_sub(5), 3))));
            rows.push(line(1, format!("  Mean   30s {}    1m {}    5m {}    covered {:.0}s",
                num(self.power.mean(30.), " W"), num(self.power.mean(60.), " W"),
                num(self.power.mean(300.), " W"), self.power.covered_s)));
            rows.push(line(0, "  ┌ CPU POLICY"));
            rows.push(line(1, format!("  {:?}   EPP {}", self.info.governors, self.info.epp.as_deref().unwrap_or("—"))));
            rows.push(line(1, format!("  CPU0 idle entries/s {}   IRQ/s {}   ≠ wakeups", num(s.idle_entries_cpu0_s, ""), num(s.irq_s, ""))));
            rows.push(line(2, format!("  CPU0 residency µs  {:?}", self.info.idle_cpu0_us)));
            for (domain, v) in &self.info.rapl_domains {
                rows.push(line(2, format!("  {domain}  {}", v.map(|x| format!("{x} µJ")).unwrap_or("unavailable".into()))));
            }
            rows.push(line(0, "  ┌ PCI    runtime / control   ↑↓ scroll"));
            for (id, status) in &self.info.pci { rows.push(line(1, format!("  {id}    {status}"))); }
        }
        rows
    }

    fn tasks(&mut self, h: usize) -> Vec<Row> {
        let q = self.query.to_lowercase();
        let mut ps: Vec<_> = self.rows.iter().filter(|p| q.is_empty() || crate::matches_task(p, &q)).collect();
        ps.sort_by(|a, b| match self.sort {
            1 => b.rss_kib.cmp(&a.rss_kib),
            2 => b.pss_kib.cmp(&a.pss_kib),
            3 => b.write_bytes.cmp(&a.write_bytes),
            _ => b.cpu_pct.partial_cmp(&a.cpu_pct).unwrap_or(std::cmp::Ordering::Equal),
        });
        let mut rows = vec![line(0, format!("  /{}    {} matches    sort {}    g group   t tree   s sort   PSS every ≥10s",
            clean(&self.query), ps.len(), if self.group { "PSS" } else { ["CPU", "RSS", "PSS", "WRITES"][self.sort] }))];
        let count = h.saturating_sub(4).max(1);
        let mib = |x: Option<u64>| num(x.map(|n| n as f64 / 1024.), "");
        self.selected = None;
        if self.group {
            let groups = process::group_refs(&ps);
            self.cursor = self.cursor.min(groups.len().saturating_sub(1));
            rows.push(line(2, "  APPLICATION                UID    PSS MiB   COVERAGE     CPU"));
            for g in groups.iter().skip(self.cursor).take(count) {
                rows.push(line(1, format!("  {:<23.23} {:>6} {:>10}   {:>4}/{:<4} {:>8}",
                    clean(&g.app), g.uid, mib(g.pss_kib), g.covered, g.count, num(g.cpu_pct, "%"))));
            }
            rows.push(line(2, "  PSS requires complete coverage. Shared pages are apportioned."));
            return rows;
        }
        let order = if self.tree { process::tree_refs(&ps) } else { (0..ps.len()).map(|i| (i, 0)).collect() };
        self.cursor = self.cursor.min(order.len().saturating_sub(1));
        rows.push(line(2, "      PID S TASK                  CPU%    RSS MiB   PSS MiB   THR OWNER          CPU s"));
        let start = (self.cursor + 1).saturating_sub(count);
        for (j, &(i, depth)) in order.iter().enumerate().skip(start).take(count) {
            let p = ps[i];
            let selected = j == self.cursor;
            if selected { self.selected = Some((p.pid, p.start)); }
            let name = format!("{}{}", "· ".repeat(depth.min(6)), clean(&p.name));
            rows.push(line(if selected { 0 } else if p.state == "Z" { 3 } else { 1 },
                format!("{}{:>7} {} {:<20.20} {:>6} {:>10} {:>9} {:>5} {:<12.12} {:>7.1}",
                    if selected { "›" } else { " " }, p.pid, p.state, name, num(p.cpu_pct, ""),
                    mib(p.rss_kib), mib(p.pss_kib), p.threads, clean(&p.owner), p.cpu_s)));
        }
        if let Some(&(i, _)) = order.get(self.cursor) {
            let p = ps[i];
            rows.push(line(2, format!("  Shared proxy {} MiB   read {} MiB   written {} MiB   k terminate",
                mib(p.shared_kib), mib(p.read_bytes.map(|n| n / 1024)), mib(p.write_bytes.map(|n| n / 1024)))));
            rows.push(line(2, format!("  {}", clean(p.cgroup.as_deref().unwrap_or("-")))));
        }
        rows
    }

    fn network(&self, s: &Sample) -> Vec<Row> {
        let mut rows = vec![line(0, "  INTERFACE       RECEIVE          SEND         ERR   DROP")];
        for (key, v) in &s.links {
            rows.push(line(1, format!("  {:<12} {:>12}  {:>12} {:>8} {:>6}",
                clean(key), rate(v.rx_bps), rate(v.tx_bps), v.errors, v.drops)));
        }
        if let Some(n) = &self.net {
            rows.push(line(2, format!("  IP   {:?}", n.addresses.as_ref().or(n.ipv6_proc.as_ref()))));
            rows.push(line(2, format!("  DNS  {:?}", n.dns)));
            for route in n.routes_v4.iter().flatten() { rows.push(line(2, format!("  {route}"))); }
            for (proto, sockets) in &n.sockets {
                rows.push(line(0, format!("  ┌ {proto}  {}", sockets.as_ref().map(|s| s.len().to_string()).unwrap_or("—".into()))));
                for socket in sockets.iter().flatten() { rows.push(line(1, format!("  {socket}"))); }
            }
        }
        rows
    }

    fn frame(&mut self, s: &Sample, cfg: &Settings, w: usize, h: usize) -> Vec<Row> {
        if w < 46 || h < 10 {
            self.selected = None;
            self.confirm = None;
            return vec![line(0, " SYS/TRACE"), line(1, format!(" CPU {}  RAM {}", num(s.cpu_pct, "%"), gib(s.memory.used_kib))),
                line(2, " Resize to 46×10 · q quit")];
        }
        let title = ["OVERVIEW", "PROCESSES", "ENERGY LAB", "NETWORK"][self.page as usize];
        let mode = if self.paused { "PAUSED" } else if cfg.eco { "ECO" } else { "LIVE" };
        let mut rows = vec![vec![(0, "  ╱╱ SYS/TRACE".into()), (1, format!("    {title}")),
            (3, format!("    ● {mode}  {}s", cfg.interval)), (2, format!("    {}", cfg.theme))]];
        let mut nav = line(2, "  ");
        for (i, label) in ["1 System", "2 Tasks", "3 Power", "4 Net"].iter().enumerate() {
            nav.push((if i == self.page as usize { 0 } else { 2 }, format!("{label}   ")));
        }
        rows.push(nav);
        rows.push(line(2, format!("  {}", "─".repeat(w - 5))));
        let space = h - 4;
        let mut content = if self.help {
            ["  1–4 / Tab    switch page", "  j or ↑ ↓      move or scroll",
             "  Space        pause / resume", "  /            filter tasks, Enter accepts, Esc clears",
             "  s            cycle CPU, RSS, PSS and writes", "  g / t        group / process tree",
             "  k            send TERM after y confirmation", "  —            unavailable or sampling",
             "  ?            close help", "  q            quit"].iter().map(|x| line(1, *x)).collect()
        } else {
            match self.page {
                0 => self.dashboard(s, w, h, cfg),
                1 => self.tasks(space),
                2 => self.battery(s, w, true),
                _ => self.network(s),
            }
        };
        if !self.help && self.page != 1 {
            self.cursor = self.cursor.min(content.len().saturating_sub(space));
            content.drain(..self.cursor);
        }
        rows.extend(content);
        rows.resize(h - 1, vec![]);
        let footer = if let Some((pid, _)) = self.confirm {
            format!("  Send SIGTERM to PID {pid}?   y confirm · any other key cancels")
        } else if self.editing { format!("  Search /{}", clean(&self.query)) }
        else if !self.message.is_empty() { format!("  {}", self.message) }
        else { "  ? help    ↑↓ scroll    Space pause    q quit     — unavailable".into() };
        rows.push(line(if self.confirm.is_some() { 3 } else { 2 }, footer));
        rows
    }

    fn key(&mut self, input: &str) -> bool {
        if input == "\x03" { return false; }
        if self.confirm.is_some() && !input.is_empty() {
            let (pid, start) = self.confirm.take().unwrap();
            self.message = if input == "y" {
                process::terminate(pid, start).map(|_| "SIGTERM sent".into()).unwrap_or_else(|e| e.to_string())
            } else { "Cancelled".into() };
            return true;
        }
        if self.editing {
            for c in input.chars() {
                match c {
                    '\x1b' => { self.query.clear(); self.editing = false; break; }
                    '\r' | '\n' => { self.editing = false; break; }
                    '\x7f' | '\x08' => { self.query.pop(); }
                    c if c.is_ascii_graphic() && self.query.len() < 60 => self.query.push(c),
                    _ => {}
                }
            }
            self.cursor = 0;
            return true;
        }
        self.message.clear();
        match input {
            "q" => return false,
            "?" => self.help = !self.help,
            _ if self.help => {}
            "1" | "2" | "3" | "4" | "\t" => {
                self.page = if input == "\t" { (self.page + 1) % 4 } else { input.as_bytes()[0] - b'1' };
                self.cursor = 0;
                self.selected = None;
            }
            " " => self.paused = !self.paused,
            "j" | "\x1b[B" => self.cursor += 1,
            "\x1b[A" => self.cursor = self.cursor.saturating_sub(1),
            "s" if self.page == 1 => { self.sort = (self.sort + 1) % 4; self.group = false; }
            "g" if self.page == 1 => { self.group = !self.group; self.tree = false; self.cursor = 0; }
            "t" if self.page == 1 => { self.tree = !self.tree; self.group = false; self.cursor = 0; }
            "/" if self.page == 1 => self.editing = true,
            "\x1b" => self.query.clear(),
            "k" if self.page == 1 && !self.group => self.confirm = self.selected,
            _ => {}
        }
        true
    }
}

pub fn run(action: Action, cfg: Settings, palette: Palette) -> Result<()> {
    let mut ui = Ui::default();
    match action {
        Action::Processes { group, tree, search } => {
            ui.page = 1; ui.group = group; ui.tree = tree; ui.query = search;
        }
        Action::Energy => ui.page = 2,
        Action::Network { .. } => ui.page = 3,
        _ => {}
    }
    let mut term = Terminal::enter()?;
    let mut sampler = linux::Sampler::new();
    let mut sample = Sample::default();
    let step = Duration::from_secs(cfg.interval);
    let mut due = Instant::now();
    let mut page = 255;
    let mut gap = false;
    let mut next_pss = Instant::now();
    let mut pss_cache = HashMap::new();
    loop {
        let changed = page != ui.page;
        page = ui.page;
        let tick = !ui.paused && Instant::now() >= due;
        if tick {
            let last = sample.discharge_w;
            sample = sampler.sample((!cfg.eco && page == 0) || page == 2);
            let power = if gap { None } else { last.zip(sample.discharge_w).map(|(a,b)| (a+b)/2.) };
            gap = false;
            ui.power.push(sample.elapsed_s, sample.interval_s, power);
            let m = &sample.memory;
            let ram = m.used_kib.zip(m.total_kib).filter(|(_, t)| *t > 0).map(|(u,t)| u as f64 * 100. / t as f64);
            ui.history.push_back([sample.cpu_pct, ram, sample.read_bps.zip(sample.write_bps).map(|(a,b)| a+b), sample.discharge_w]);
            if ui.history.len() > 320 { ui.history.pop_front(); }
            due = Instant::now() + step;
        }
        if tick || changed {
            match page {
                1 => {
                    let refresh = Instant::now() >= next_pss;
                    ui.rows = process::scan(&mut ui.previous, refresh);
                    if refresh {
                        pss_cache.clear();
                        for p in &ui.rows { pss_cache.insert((p.pid, p.start), p.pss_kib); }
                        next_pss = Instant::now() + Duration::from_secs(10);
                    } else {
                        for p in &mut ui.rows {
                            p.pss_kib = pss_cache.get(&(p.pid, p.start)).copied().flatten();
                        }
                    }
                }
                2 => ui.info = energy::info(),
                3 => ui.net = Some(network::inspect(None)?),
                _ => {}
            }
        }
        let (w, h) = term.size();
        term.draw(render(ui.frame(&sample, &cfg, w, h), w, h, &palette))?;
        let wait = if ui.paused { -1 } else { due.saturating_duration_since(Instant::now()).as_millis() as i32 + 1 };
        let input = term.input(wait)?;
        if !ui.key(&input) { break; }
        if ui.paused { gap = true; due = Instant::now(); }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn small_sizes_and_no_color() {
        let mut ui = Ui::default();
        let settings = Settings::default();
        let pal = palette(&settings, true).unwrap();
        for (w, h) in [(1,1), (12,3), (46,10), (80,24), (150,50)] {
            for page in 0..4 {
                ui.page = page;
                let rows = render(ui.frame(&Sample::default(), &settings, w, h), w, h, &pal);
                assert_eq!(rows.len(), h);
                assert!(rows.iter().all(|l| !l.contains('\x1b') && l.chars().count() < w));
            }
        }
    }
}
