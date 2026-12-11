use serde_json::Value;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::os::unix::fs::PermissionsExt;

struct Sandbox(PathBuf);
impl Sandbox {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("systrace-test-{}-{name}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        Self(dir)
    }
    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_systrace")).env_clear()
            .env("HOME", &self.0).env("PATH", "/usr/bin:/bin").env("TERM", "dumb")
            .current_dir(&self.0).args(args).output().unwrap()
    }
    fn json(&self, args: &[&str]) -> Value {
        let out = self.run(&[&["--json"], args].concat());
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        serde_json::from_slice(&out.stdout).unwrap()
    }
}
impl Drop for Sandbox {
    fn drop(&mut self) { std::fs::remove_dir_all(&self.0).unwrap(); }
}

#[test]
fn live_interfaces() {
    let dir = Sandbox::new("live");
    let sample = dir.json(&[]);
    assert!(sample["memory"]["total_kib"].as_u64().unwrap() > 0);
    assert!((0.0..=100.0).contains(&sample["cpu_pct"].as_f64().unwrap()));
    assert!(dir.json(&["processes", "--search", "systrace"]).as_array().unwrap().iter()
        .any(|p| p["name"] == "systrace"));
    assert!(dir.json(&["network"])["network"]["latency"].is_null());
    assert!(dir.json(&["energy"])["sample"]["batteries"].is_array());
    assert!(dir.json(&["doctor"])["proc"].is_string());
    assert!(dir.json(&["audit"])["findings"].is_array());
    assert!(dir.json(&["boot"])["guidance"].is_string());
    assert!(!dir.0.join(".local").exists());
}

#[test]
fn benchmark_and_private_report() {
    let dir = Sandbox::new("bench");
    for name in ["hiddenA", "hiddenB"] {
        let v = dir.json(&["benchmark", "--duration", "1", "--name", name]);
        assert_eq!(v["samples"], 1);
        assert!(v["metrics"]["RAM MiB"]["mean"].is_number());
    }
    assert!(dir.json(&["compare", "hiddenA", "hiddenB"])["changes"].is_object());
    dir.json(&["report", "hiddenA", "hiddenB", "--anonymous"]);
    let path = dir.0.join("systrace.html");
    let html = std::fs::read_to_string(&path).unwrap();
    assert!(html.contains("<svg") && html.contains("Δ mean"));
    assert!(!html.contains("hiddenA") && !html.contains("<script") && !html.contains("start_unix"));
    assert_eq!(std::fs::metadata(path).unwrap().permissions().mode() & 0o077, 0);
    assert!(!dir.run(&["report", "hiddenA"]).status.success());
}

#[test]
fn anonymous_snapshots() {
    let dir = Sandbox::new("snap");
    for name in ["a", "b"] {
        let result = dir.json(&["snapshot", "save", name, "--anonymous"]);
        let text = std::fs::read_to_string(result["saved"].as_str().unwrap()).unwrap();
        assert!(!text.contains("kernel") && !text.contains("processes") && !text.contains("inventory"));
    }
    assert!(dir.json(&["snapshot", "diff", "a", "b"]).is_object());
    assert!(!dir.run(&["snapshot", "save", "a", "--anonymous"]).status.success());
}

#[test]
fn error_codes_and_text_fallback() {
    let dir = Sandbox::new("errors");
    assert_eq!(dir.run(&["--interval", "0"]).status.code(), Some(2));
    assert_eq!(dir.run(&["benchmark", "--name", "../x"]).status.code(), Some(1));
    assert_eq!(dir.run(&["network", "--ping", "-f"]).status.code(), Some(2));
    assert_eq!(dir.run(&["--theme", "mystery"]).status.code(), Some(1));
    let out = dir.run(&["dashboard"]);
    assert!(out.status.success() && !out.stdout.contains(&27));
    let config = dir.0.join(".config/systrace");
    std::fs::create_dir_all(&config).unwrap();
    std::fs::write(config.join("config.json"), r#"{"interval":6,"theme":"nord"}"#).unwrap();
    assert_eq!(dir.json(&["config"])["settings"]["interval"], 6);
    std::fs::write(config.join("config.json"), r#"{"accent":"nope"}"#).unwrap();
    assert_eq!(dir.run(&["config"]).status.code(), Some(1));
}
