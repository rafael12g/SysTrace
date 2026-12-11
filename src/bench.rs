use crate::{energy, linux, store, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::Path;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const LABELS: [&str; 11] = [
    "RAM MiB", "CPU %", "Battery W", "Package W", "CPU °C",
    "Read KiB/s", "Write KiB/s", "RX KiB/s", "TX KiB/s", "Interrupts/s", "CPU0 idle entries/s",
];

#[derive(Serialize, Deserialize)]
struct Point {
    end_s: f64,
    dt: f64,
    values: [Option<f64>; 11],
}

fn point(s: linux::Sample, last_w: Option<f64>) -> Point {
    let kib = |v: f64| v / 1024.;
    Point {
        end_s: s.elapsed_s, dt: s.interval_s,
        values: [
            s.memory.used_kib.map(|n| kib(n as f64)), s.cpu_pct,
            last_w.zip(s.discharge_w).map(|(a, b)| (a + b) / 2.),
            s.package_w, s.cpu_temp_c, s.read_bps.map(kib), s.write_bps.map(kib),
            s.rx_bps.map(kib), s.tx_bps.map(kib), s.irq_s, s.idle_entries_cpu0_s,
        ],
    }
}

#[derive(Serialize, Deserialize)]
struct Run {
    schema: u8,
    conditions: Value,
    points: Vec<Point>,
}

#[derive(Serialize)]
struct Metric {
    mean: f64,
    peak: f64,
    coverage_s: f64,
}

fn metric(points: &[Point], i: usize) -> Option<Metric> {
    let (mut sum, mut peak, mut time) = (0., f64::NEG_INFINITY, 0.);
    for p in points {
        if let Some(v) = p.values[i] {
            sum += v * p.dt;
            peak = peak.max(v);
            time += p.dt;
        }
    }
    (time > 0.).then(|| Metric { mean: sum / time, peak, coverage_s: time })
}

fn summary(r: &Run) -> Value {
    let mut metrics = BTreeMap::new();
    for (i, label) in LABELS.iter().enumerate() { metrics.insert(label, metric(&r.points, i)); }
    let wh = |i| metric(&r.points, i).map(|m| m.mean * m.coverage_s / 3600.);
    json!({"conditions":r.conditions, "samples":r.points.len(), "metrics":metrics,
           "battery_wh":wh(2), "package_wh":wh(3), "elapsed_s":r.points.last().map(|p| p.end_s)})
}

pub fn record(name: &str, duration: u64, interval: u64) -> Result<Value> {
    let file = store::path("run", name)?;
    if file.try_exists()? { return Err("run already exists, use a unique --name".into()); }
    let mut sampler = linux::Sampler::new();
    let first = sampler.sample(true);
    let mut last_w = first.discharge_w;
    let conditions = json!({
        "start_unix": SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs(),
        "interval_s":interval, "requested_s":duration, "cores":first.cores.len(),
        "kernel":linux::read("/proc/sys/kernel/osrelease"), "arch":std::env::consts::ARCH,
        "version":env!("CARGO_PKG_VERSION"), "governors":energy::info().governors,
        "battery":first.batteries.iter().map(|b| (&b.status,b.percent,&b.source)).collect::<Vec<_>>(),
        "load":first.load, "uptime_s":first.uptime_s,
    });
    let mut run = Run { schema: 1, conditions, points: vec![] };
    let start = Instant::now();
    let end = Duration::from_secs(duration);
    let step = Duration::from_secs(interval);
    let mut next = step.min(end);
    loop {
        std::thread::sleep(next.saturating_sub(start.elapsed()));
        let s = sampler.sample(true);
        let w = s.discharge_w;
        run.points.push(point(s, last_w));
        last_w = w;
        if next >= end || start.elapsed() >= end { break; }
        next = (next + step).min(end);
        if next < start.elapsed() { next = (start.elapsed() + step).min(end); }
    }
    store::save(&file, &run)?;
    Ok(summary(&run))
}

fn get(name: &str) -> Result<Run> {
    let r: Run = store::load("run", name)?;
    if r.schema != 1 || r.points.is_empty() { return Err("unsupported or empty recording".into()); }
    Ok(r)
}

pub fn compare(a: &str, b: &str) -> Result<Value> {
    let (a, b) = (summary(&get(a)?), summary(&get(b)?));
    Ok(json!({"before":a, "after":b, "changes":store::diff(&a, &b)}))
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn graph(r: &Run, i: usize, max: f64, color: &str) -> String {
    let total = r.points.last().unwrap().end_s.max(0.001);
    let mut d = String::new();
    let mut pen = "M";
    for p in &r.points {
        if let Some(value) = p.values[i] {
            let x = p.end_s / total * 600.;
            let y = 93. - 86. * value / max;
            if pen == "M" {
                d.push_str(&format!("M{:.2} {y:.2}", (p.end_s - p.dt) / total * 600.));
                pen = "L";
            }
            d.push_str(&format!("{pen}{x:.2} {y:.2}"));
        } else { pen = "M"; }
    }
    format!("<path fill='none' stroke='{color}' stroke-width='2' d='{d}'/>")
}

pub fn report(a: &str, b: Option<&str>, output: &Path, anonymous: bool) -> Result<Value> {
    let (one, two) = (get(a)?, b.map(get).transpose()?);
    let mut html = String::from(include_str!("../assets/report.html"));
    let names = if anonymous { ("A", "B") } else { (a, b.unwrap_or("")) };
    let mut details = String::new();
    for (r, name, color) in [(&one, names.0, "#57ebbf")].into_iter()
        .chain(two.as_ref().map(|r| (r, names.1, "#ff995e"))) {
        let duration = r.points.last().unwrap().end_s;
        let energy = |i| metric(&r.points, i).map(|m| format!("{:.5} Wh", m.mean * m.coverage_s / 3600.)).unwrap_or("—".into());
        html.push_str(&format!("<p style='color:{color}'>{name} · {duration:.2} s · Battery {} · Package {}</p>", energy(2), energy(3)));
        if !anonymous {
            let cond = escape(&serde_json::to_string_pretty(&r.conditions)?);
            details.push_str(&format!("<details><summary>{name} · Conditions</summary><pre>{cond}</pre></details>"));
        }
    }
    if let Some(second) = &two {
        for (i, name) in [(2, "Battery"), (3, "Package")] {
            let wh = |run: &Run| metric(&run.points, i).map(|m| m.mean * m.coverage_s / 3600.);
            if let (Some(a), Some(b)) = (wh(&one), wh(second)) {
                html.push_str(&format!("<p>Δ {name} energy {:+.5} Wh (check coverage)</p>", b - a));
            }
        }
    }
    for (i, label) in LABELS.iter().enumerate() {
        let x = metric(&one.points, i);
        let y = two.as_ref().and_then(|r| metric(&r.points, i));
        let max = x.iter().chain(y.iter()).map(|m| m.peak).fold(0.001, f64::max);
        html.push_str(&format!("<section><h2>{label}</h2>"));
        if x.is_some() || y.is_some() {
            html.push_str("<svg viewBox='0 0 600 100' role='img' aria-label='Relative elapsed time'>");
            html.push_str(&graph(&one, i, max, "#57ebbf"));
            if let Some(r) = &two { html.push_str(&graph(r, i, max, "#ff995e")); }
            html.push_str("</svg>");
        }
        for (m, name) in [(&x, names.0), (&y, names.1)].into_iter().take(1 + usize::from(two.is_some())) {
            let stats = m.as_ref().map(|v| format!("mean {:.3} · peak {:.3} · {:.2} s covered", v.mean, v.peak, v.coverage_s)).unwrap_or("unavailable".into());
            html.push_str(&format!("<p>{name} &nbsp; {stats}</p>"));
        }
        if let (Some(x), Some(y)) = (x, y) {
            html.push_str(&format!("<b>Δ mean {:+.3} · Δ peak {:+.3}</b>", y.mean - x.mean, y.peak - x.peak));
        }
        html.push_str("</section>");
    }
    html.push_str(&details);
    html.push_str("</main>");
    store::write(output, html.as_bytes())?;
    Ok(json!({"saved":output}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn partial_intervals() {
        let p = |dt, n| Point { end_s: dt, dt, values: [n; 11] };
        let m = metric(&[p(1., Some(20.)), p(3., Some(4.)), p(2., None)], 0).unwrap();
        assert_eq!((m.mean, m.coverage_s, m.peak), (8., 4., 20.));
        assert_eq!(escape("</pre>"), "&lt;/pre&gt;");
    }
}
