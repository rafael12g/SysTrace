use crate::linux::{dirs, field, read};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::fs::MetadataExt;
use std::time::Instant;

#[derive(Default, Clone, Serialize)]
pub struct Process {
    pub pid: i32,
    pub parent: i32,
    pub name: String,
    pub app: String,
    pub state: String,
    pub owner: String,
    pub uid: u32,
    pub start: u64,
    pub threads: u64,
    pub cpu_s: f64,
    pub cpu_pct: Option<f64>,
    pub rss_kib: Option<u64>,
    pub pss_kib: Option<u64>,
    pub shared_kib: Option<u64>,
    pub read_bytes: Option<u64>,
    pub write_bytes: Option<u64>,
    pub cgroup: Option<String>,
}

fn parse_stat(line: &str, hz: f64) -> Option<Process> {
    let (pid, rest) = line.split_once(" (")?;
    let (name, rest) = rest.rsplit_once(") ")?;
    let fields: Vec<_> = rest.split_whitespace().collect();
    let n = |i: usize| fields.get(i)?.parse::<u64>().ok();
    Some(Process {
        pid: pid.parse().ok()?, name: name.into(), state: fields.first()?.to_string(),
        parent: fields.get(1)?.parse().ok()?, cpu_s: (n(11)? + n(12)?) as f64 / hz,
        threads: n(17)?, start: n(19)?, ..Process::default()
    })
}

pub fn scan(previous: &mut HashMap<(i32, u64), (Instant, f64)>, pss: bool) -> Vec<Process> {
    let passwd = read("/etc/passwd").unwrap_or_default();
    let users: HashMap<u32, _> = passwd.lines().filter_map(|s| {
        let mut f = s.split(':');
        Some((f.clone().nth(2)?.parse().ok()?, f.next()?))
    }).collect();
    // POSIX sysconf requires no pointers.
    let hz = unsafe { libc::sysconf(libc::_SC_CLK_TCK) } as f64;
    let mut next = HashMap::new();
    let mut out = vec![];
    for dir in dirs("/proc") {
        if dir.file_name().unwrap().to_string_lossy().parse::<i32>().is_err() { continue; }
        let file = |s: &str| read(dir.join(s));
        let Some(mut p) = file("stat").and_then(|s| parse_stat(&s, hz)) else { continue; };
        let id = (p.pid, p.start);
        let now = Instant::now();
        if let Some((t, old)) = previous.get(&id) {
            let dt = now.duration_since(*t).as_secs_f64();
            if dt > 0. && p.cpu_s >= *old { p.cpu_pct = Some((p.cpu_s - old) * 100. / dt); }
        }
        next.insert(id, (now, p.cpu_s));
        let status = file("status").unwrap_or_default();
        let Some(uid) = field(&status, "Uid:").or_else(|| Some(fs::metadata(&dir).ok()?.uid() as u64)) else { continue; };
        p.uid = uid as u32;
        p.owner = users.get(&p.uid).map(|s| s.to_string()).unwrap_or_else(|| uid.to_string());
        p.rss_kib = field(&status, "VmRSS:");
        p.shared_kib = field(&status, "RssFile:").zip(field(&status, "RssShmem:")).map(|(a, b)| a + b);
        if pss {
            p.pss_kib = file("smaps_rollup").and_then(|s| field(&s, "Pss:"));
        }
        if let Some(data) = file("io") {
            p.read_bytes = field(&data, "read_bytes:");
            p.write_bytes = field(&data, "write_bytes:");
        }
        p.cgroup = file("cgroup");
        let exe = fs::read_link(dir.join("exe")).ok();
        let base = exe.as_ref().and_then(|e| e.file_name()).and_then(|s| s.to_str()).unwrap_or(&p.name);
        let brave = matches!(base, "brave" | "brave-browser" | "brave-browser-stable")
            || exe.as_ref().is_some_and(|e| e.starts_with("/opt/brave.com/brave"))
            || p.cgroup.as_deref().is_some_and(|s| s.contains("com.brave.Browser") || s.contains("app-brave-browser-"));
        p.app = if brave { "brave".into() } else { base.into() };
        out.push(p);
    }
    *previous = next;
    // Helpers can have a different executable. Only inherit across same-UID edges.
    propagate_brave(&mut out);
    out
}

fn propagate_brave(rows: &mut [Process]) {
    let mut children = HashMap::<_, Vec<usize>>::new();
    let mut stack = Vec::new();
    for (i, p) in rows.iter().enumerate() {
        children.entry((p.uid, p.parent)).or_default().push(i);
        if p.app == "brave" { stack.push((p.uid, p.pid)); }
    }
    while let Some(key) = stack.pop() {
        for &i in children.get(&key).into_iter().flatten() {
            let p = &mut rows[i];
            if p.app != "brave" {
                p.app = "brave".into();
                stack.push((p.uid, p.pid));
            }
        }
    }
}

#[derive(Serialize)]
pub struct Group {
    pub app: String,
    pub uid: u32,
    pub count: usize,
    pub covered: usize,
    pub pss_kib: Option<u64>,
    pub cpu_pct: Option<f64>,
}

pub fn groups(rows: &[Process]) -> Vec<Group> {
    group_refs(&rows.iter().collect::<Vec<_>>())
}

pub fn group_refs(rows: &[&Process]) -> Vec<Group> {
    let mut map = BTreeMap::<_, Vec<_>>::new();
    for p in rows { map.entry((p.uid, &p.app)).or_default().push(p); }
    let mut result: Vec<_> = map.into_iter().map(|((uid, app), ps)| Group {
        app: app.clone(), uid, count: ps.len(),
        covered: ps.iter().filter(|p| p.pss_kib.is_some()).count(),
        pss_kib: ps.iter().map(|p| p.pss_kib).sum(),
        cpu_pct: ps.iter().map(|p| p.cpu_pct).sum(),
    }).collect();
    result.sort_by_key(|g| std::cmp::Reverse(g.pss_kib));
    result
}

pub fn tree(rows: &[Process]) -> Vec<(usize, usize)> {
    tree_refs(&rows.iter().collect::<Vec<_>>())
}

pub fn tree_refs(rows: &[&Process]) -> Vec<(usize, usize)> {
    let mut children = HashMap::<_, Vec<usize>>::new();
    let ids: HashSet<_> = rows.iter().map(|p| p.pid).collect();
    let mut stack = Vec::new();
    for (i, p) in rows.iter().enumerate().rev() {
        children.entry(p.parent).or_default().push(i);
        if !ids.contains(&p.parent) { stack.push((i, 0)); }
    }
    let mut result = vec![];
    while let Some((i, depth)) = stack.pop() {
        result.push((i, depth));
        for &j in children.get(&rows[i].pid).into_iter().flatten() {
            stack.push((j, depth + 1));
        }
    }
    result
}

// Pin the process before rechecking start time. Never fall back to kill(pid).
pub fn terminate(pid: i32, start: u64) -> io::Result<()> {
    if pid <= 1 || pid as u32 == std::process::id() {
        return Err(io::Error::other("refusing protected PID"));
    }
    // SAFETY: Linux pidfd_open returns a new descriptor on success.
    let raw = unsafe { libc::syscall(libc::SYS_pidfd_open, pid, 0) };
    if raw < 0 { return Err(io::Error::last_os_error()); }
    let fd = unsafe { OwnedFd::from_raw_fd(raw as i32) };
    let stat = fs::read_to_string(format!("/proc/{pid}/stat"))?;
    if parse_stat(&stat, 1.).map(|p| p.start) != Some(start) {
        return Err(io::Error::other("process changed, refresh first"));
    }
    // No siginfo pointer, flags or escalation.
    let rc = unsafe {
        libc::syscall(libc::SYS_pidfd_send_signal, fd.as_raw_fd(), libc::SIGTERM, std::ptr::null::<libc::siginfo_t>(), 0)
    };
    if rc < 0 { return Err(io::Error::last_os_error()); }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn large_tree_and_incomplete_pss() {
        let mut rows: Vec<_> = (1..=10000).map(|pid| Process {
            pid, parent: pid - 1, pss_kib: Some(12), ..Process::default()
        }).collect();
        rows[0].app = "brave".into();
        propagate_brave(&mut rows);
        assert_eq!(tree(&rows).last(), Some(&(9999, 9999)));
        assert_eq!(groups(&rows)[0].pss_kib, Some(120000));
        rows[42].pss_kib = None;
        let g = groups(&rows);
        assert_eq!((g[0].covered, g[0].pss_kib), (9999, None));
    }
    #[test]
    fn stat_parentheses() {
        let p = parse_stat("17 (a) b) Z 2 0 0 0 0 0 0 0 0 0 20 30 0 0 0 0 5 0 340", 100.).unwrap();
        assert_eq!((p.state.as_str(), p.cpu_s, p.start), ("Z", 0.5, 340));
        assert!(terminate(1, 0).is_err());
    }
}
