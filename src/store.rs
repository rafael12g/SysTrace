use crate::{audit, linux, process, Result};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, DirBuilder, OpenOptions};
use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

pub fn base(var: &str, fallback: &str) -> Result<PathBuf> {
    let dir = match std::env::var_os(var).filter(|s| !s.is_empty()) {
        Some(dir) => PathBuf::from(dir),
        None => PathBuf::from(std::env::var_os("HOME").ok_or("HOME is unset")?).join(fallback),
    };
    if !dir.is_absolute() { return Err(format!("{var} or HOME must be absolute").into()); }
    Ok(dir.join("systrace"))
}

pub fn path(kind: &str, name: &str) -> Result<PathBuf> {
    if name.is_empty() || name.len() > 64 || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b)) {
        return Err("name must be 1–64 ASCII letters, digits, '-' or '_'".into());
    }
    Ok(base("XDG_STATE_HOME", ".local/state")?.join(format!("{kind}-{name}.json")))
}

pub fn write(path: &Path, data: &[u8]) -> Result<()> {
    let mut f = OpenOptions::new().create_new(true).write(true).mode(0o600).open(path)
        .map_err(|e| format!("cannot create {} (choose a new name): {e}", path.display()))?;
    if let Err(e) = f.write_all(data).and_then(|_| f.sync_all()) {
        let _ = fs::remove_file(path);
        return Err(e.into());
    }
    Ok(())
}

pub fn save(path: &Path, data: &impl Serialize) -> Result<()> {
    DirBuilder::new().recursive(true).mode(0o700).create(path.parent().unwrap())?;
    write(path, &serde_json::to_vec(data)?)
}

pub fn load<T: serde::de::DeserializeOwned>(kind: &str, name: &str) -> Result<T> {
    let p = path(kind, name)?;
    let data = fs::read(&p).map_err(|e| format!("{}: {e}", p.display()))?;
    Ok(serde_json::from_slice(&data)?)
}

pub fn snapshot(name: &str, anonymous: bool) -> Result<Value> {
    let file = path("snapshot", name)?;
    let s = crate::pair(true);
    let mut snap = json!({
        "anonymous": anonymous, "memory": s.memory, "cpu_pct": s.cpu_pct, "temp_c": s.cpu_temp_c,
        "discharge_w": s.discharge_w, "read_bps": s.read_bps, "write_bps": s.write_bps,
        "rx_bps": s.rx_bps, "tx_bps": s.tx_bps,
    });
    if !anonymous {
        let mut apps = BTreeMap::<String, usize>::new();
        for p in process::scan(&mut Default::default(), false) {
            *apps.entry(format!("{}@{}", p.app, p.uid)).or_default() += 1;
        }
        snap["processes"] = json!(apps);
        snap["inventory"] = json!(audit::inventory());
        snap["boot"] = json!(audit::boot());
        snap["kernel"] = json!(linux::read("/proc/sys/kernel/osrelease"));
    }
    save(&file, &snap)?;
    Ok(json!({"saved":file}))
}

pub fn diff(a: &Value, b: &Value) -> Value {
    if let (Some(a), Some(b)) = (a.as_object(), b.as_object()) {
        let mut changes = json!({});
        for key in a.keys().chain(b.keys()).collect::<BTreeSet<_>>() {
            if a.get(key) != b.get(key) { changes[key] = diff(&a[key], &b[key]); }
        }
        return changes;
    }
    if let (Some(a), Some(b)) = (a.as_array(), b.as_array()) {
        return json!({"added":b.iter().filter(|x| !a.contains(x)).collect::<Vec<_>>(),
                      "removed":a.iter().filter(|x| !b.contains(x)).collect::<Vec<_>>()});
    }
    json!({"before":a, "after":b, "delta":a.as_f64().zip(b.as_f64()).map(|(x,y)| y-x)})
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn changes() {
        assert!(path("run", "../bad").is_err());
        let v = diff(&json!({"ram":20,"services":["a"]}), &json!({"ram":10,"services":["b"]}));
        assert_eq!(v["ram"]["delta"], -10.);
        assert_eq!(v["services"]["added"][0], "b");
    }
}
