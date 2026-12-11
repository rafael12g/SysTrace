use crate::linux::read;
use serde::Serialize;
use std::collections::BTreeMap;
use std::ffi::CStr;
use std::net::{Ipv4Addr, Ipv6Addr};
use std::process::Command;

pub fn local(program: &str, args: &[&str]) -> Option<String> {
    let output = Command::new("/usr/bin/timeout").arg("4").arg(format!("/usr/bin/{program}"))
        .args(args).env("LC_ALL", "C").env("SYSTEMD_COLORS", "0").env("SYSTEMD_PAGER", "")
        .output().ok()?;
    output.status.success().then(|| String::from_utf8_lossy(&output.stdout).trim().to_string())
}

fn addresses() -> Option<BTreeMap<String, Vec<String>>> {
    let mut result = BTreeMap::<_, Vec<_>>::new();
    let mut head = std::ptr::null_mut();
    // SAFETY: getifaddrs allocates a linked list valid through freeifaddrs.
    // The address family selects the concrete sockaddr layout.
    unsafe {
        if libc::getifaddrs(&mut head) != 0 { return None; }
        let mut ptr = head;
        while let Some(node) = ptr.as_ref() {
            ptr = node.ifa_next;
            let Some(addr) = node.ifa_addr.as_ref() else { continue; };
            let ip = match addr.sa_family as i32 {
                libc::AF_INET => {
                    let v = &*node.ifa_addr.cast::<libc::sockaddr_in>();
                    Ipv4Addr::from(v.sin_addr.s_addr.to_ne_bytes()).to_string()
                }
                libc::AF_INET6 => {
                    let v = &*node.ifa_addr.cast::<libc::sockaddr_in6>();
                    Ipv6Addr::from(v.sin6_addr.s6_addr).to_string()
                }
                _ => continue,
            };
            let name = CStr::from_ptr(node.ifa_name).to_string_lossy().into_owned();
            result.entry(name).or_default().push(ip);
        }
        libc::freeifaddrs(head);
    }
    Some(result)
}

fn ip(s: &str) -> Option<String> {
    let bytes = |s| Some(u32::from_str_radix(s, 16).ok()?.to_ne_bytes());
    if s.len() == 8 { return Some(Ipv4Addr::from(bytes(s)?).to_string()); }
    if s.len() != 32 || !s.is_ascii() { return None; }
    let mut v = [0u8; 16];
    for i in 0..4 { v[4*i..4*i+4].copy_from_slice(&bytes(&s[8*i..8*i+8])?); }
    Some(Ipv6Addr::from(v).to_string())
}

fn endpoint(s: &str) -> Option<String> {
    let (a, p) = s.split_once(':')?;
    Some(format!("[{}]:{}", ip(a)?, u16::from_str_radix(p, 16).ok()?))
}

#[derive(Serialize)]
pub struct Network {
    pub addresses: Option<BTreeMap<String, Vec<String>>>,
    pub ipv6_proc: Option<BTreeMap<String, Vec<String>>>,
    pub dns: Option<Vec<String>>,
    pub routes_v4: Option<Vec<String>>,
    pub sockets: BTreeMap<String, Option<Vec<String>>>,
    pub stats: BTreeMap<String, BTreeMap<String, String>>,
    pub latency: Option<String>,
}

pub fn inspect(target: Option<&str>) -> Result<Network, String> {
    let latency = match target {
        Some(t) if !t.is_empty() && !t.starts_with('-') && t.len() <= 253 &&
            t.bytes().all(|c| c.is_ascii_alphanumeric() || b".:-".contains(&c)) => {
            Some(local("ping", &["-n", "-c", "2", "-W", "1", t])
                .ok_or("ping failed or unavailable (timeout, permissions or no response)")?)
        }
        Some(_) => return Err("invalid latency destination".into()),
        None => None,
    };
    let dns = read("/etc/resolv.conf").map(|data| data.lines()
        .filter_map(|s| s.strip_prefix("nameserver")?.split_whitespace().next().map(str::to_string)).collect());
    let routes_v4 = read("/proc/net/route").map(|data| data.lines().skip(1).filter_map(|line| {
        let v: Vec<_> = line.split_whitespace().collect();
        Some(format!("{} {} mask {} via {}", v.first()?, ip(v.get(1)?)?, ip(v.get(7)?)?, ip(v.get(2)?)?))
    }).collect());
    let mut sockets = BTreeMap::new();
    for proto in ["tcp", "tcp6", "udp", "udp6"] {
        let rows = read(format!("/proc/net/{proto}")).map(|data| data.lines().skip(1).filter_map(|line| {
            let mut f = line.split_whitespace().skip(1);
            let a = endpoint(f.next()?)?;
            let b = endpoint(f.next()?)?;
            let state = match f.next()? {
                "01" => "ESTABLISHED", "0A" => "LISTEN", "06" => "TIME_WAIT",
                "07" => "UNCONNECTED/CLOSED", other => other,
            };
            Some(format!("{state} {a} -> {b}"))
        }).collect());
        sockets.insert(proto.to_string(), rows);
    }
    let mut stats = BTreeMap::new();
    let snmp = read("/proc/net/snmp").unwrap_or_default();
    let mut lines = snmp.lines();
    while let (Some(a), Some(b)) = (lines.next(), lines.next()) {
        let mut names = a.split_whitespace();
        if let Some(proto @ ("Tcp:" | "Udp:")) = names.next() {
            stats.insert(proto.trim_end_matches(':').into(),
                names.zip(b.split_whitespace().skip(1)).map(|(k, v)| (k.into(), v.into())).collect());
        }
    }
    let ipv6_proc = read("/proc/net/if_inet6").map(|text| {
        let mut map = BTreeMap::<_, Vec<_>>::new();
        for row in text.lines() {
            let mut fields = row.split_whitespace();
            if let (Some(hex), Some(name)) = (fields.next(), fields.nth(4)) {
                if let Ok(value) = u128::from_str_radix(hex, 16) {
                    map.entry(name.to_string()).or_default().push(Ipv6Addr::from(value).to_string());
                }
            }
        }
        map
    });
    Ok(Network { addresses: addresses(), ipv6_proc, dns, routes_v4, sockets, stats, latency })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn loopback() {
        assert_eq!(endpoint("0100007F:01BB").unwrap(), "[127.0.0.1]:443");
        assert_eq!(ip("00000000000000000000000001000000").unwrap(), "::1");
        assert!(inspect(Some("-f")).is_err());
    }
}
