use crate::linux::read;
use serde::Serialize;
use std::collections::BTreeMap;
use std::ffi::{CStr, CString, OsStr, OsString};
use std::fs;
use std::net::{Ipv4Addr, Ipv6Addr};
use std::os::unix::ffi::OsStringExt;
use std::os::unix::fs::MetadataExt;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

fn privileged() -> bool {
    // SAFETY: these calls query the current process and take no pointers.
    if unsafe { libc::geteuid() == 0 || libc::getuid() == 0 || libc::getauxval(libc::AT_SECURE) != 0 } {
        return true;
    }
    // Ambient capabilities survive exec even without AT_SECURE.
    read("/proc/self/status").is_none_or(|status| {
        status.lines().find_map(|line| line.strip_prefix("CapAmb:"))
            .and_then(|caps| u64::from_str_radix(caps.trim(), 16).ok()) != Some(0)
    })
}

fn read_only(path: &Path) -> bool {
    let Ok(path) = CString::new(path.as_os_str().as_encoded_bytes()) else { return false; };
    let mut info = std::mem::MaybeUninit::<libc::statvfs>::uninit();
    // SAFETY: path is NUL-terminated and statvfs initializes info on success.
    unsafe { libc::statvfs(path.as_ptr(), info.as_mut_ptr()) == 0 &&
        info.assume_init().f_flag & libc::ST_RDONLY != 0 }
}

fn trusted_path(path: &Path) -> bool {
    // Check each component before traversing it, including symlink targets.
    let mut remaining = path.to_path_buf();
    let mut resolved = PathBuf::new();
    'resolve: for _ in 0..=40 {
        let mut components = remaining.components();
        while let Some(component) = components.next() {
            if component == Component::ParentDir {
                resolved.pop();
                continue;
            }
            resolved.push(component.as_os_str());
            let Ok(info) = fs::symlink_metadata(&resolved) else { return false; };
            if info.uid() != 0 { return false; }
            if info.is_symlink() {
                let Ok(target) = fs::read_link(&resolved) else { return false; };
                remaining = target.join(components.as_path());
                resolved.pop();
                continue 'resolve;
            }
            // NixOS can mount the system store read-only despite its mode bits.
            if info.mode() & 0o022 != 0 && !read_only(&resolved) { return false; }
        }
        return fs::canonicalize(path).is_ok_and(|actual| actual == resolved);
    }
    false
}

fn executable(program: &str, paths: &[PathBuf], privileged: bool) -> Option<PathBuf> {
    paths.iter().map(|dir| dir.join(program)).find(|path| {
        if privileged && !trusted_path(path) { return false; }
        if !fs::metadata(path).is_ok_and(|info| info.is_file()) { return false; }
        let Ok(path) = CString::new(path.as_os_str().as_encoded_bytes()) else { return false; };
        // SAFETY: path is NUL-terminated. Check access with the effective IDs used for exec.
        unsafe { libc::faccessat(libc::AT_FDCWD, path.as_ptr(), libc::X_OK, libc::AT_EACCESS) == 0 }
    })
}

fn local_with_path(program: &str, args: &[&str], path: &OsStr, privileged: bool) -> Option<String> {
    let paths: Vec<_> = std::env::split_paths(path)
        .filter(|dir| dir.is_absolute() && (!privileged || (trusted_path(dir) && dir.is_dir())))
        .collect();
    let timeout = executable("timeout", &paths, privileged)?;
    let program = executable(program, &paths, privileged)?;
    let mut command = Command::new(timeout);
    if privileged {
        command.env("PATH", std::env::join_paths(&paths).ok()?);
    }
    let output = command.arg("4").arg(program).args(args)
        .env("LC_ALL", "C").env("SYSTEMD_COLORS", "0").env("SYSTEMD_PAGER", "")
        .output().ok()?;
    output.status.success().then(|| String::from_utf8_lossy(&output.stdout).trim().to_string())
}

fn default_path() -> Option<OsString> {
    // SAFETY: the first call queries the required length, including the NUL.
    // The second call has a writable buffer of that length.
    unsafe {
        let len = libc::confstr(libc::_CS_PATH, std::ptr::null_mut(), 0);
        if len == 0 { return None; }
        let mut path = vec![0u8; len];
        if libc::confstr(libc::_CS_PATH, path.as_mut_ptr().cast(), len) != len { return None; }
        path.truncate(len - 1);
        Some(OsString::from_vec(path))
    }
}

fn search_path(path: Option<OsString>, privileged: bool) -> Option<OsString> {
    if !privileged { return path.or_else(default_path); }

    // A user can populate a Nix store with root-owned files. Trust the system profile.
    let nixos = [PathBuf::from("/run/wrappers/bin"), PathBuf::from("/run/current-system/sw/bin")];
    let default = default_path().unwrap_or_default();
    std::env::join_paths(nixos.into_iter().chain(std::env::split_paths(&default))).ok()
}

pub fn local(program: &str, args: &[&str]) -> Option<String> {
    let privileged = privileged();
    let path = search_path(std::env::var_os("PATH"), privileged)?;
    local_with_path(program, args, &path, privileged)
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
    use std::os::unix::fs::{PermissionsExt, symlink};

    struct CommandPath(PathBuf);

    impl CommandPath {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("systrace-test-{}-{name}", std::process::id()));
            fs::create_dir(&dir).unwrap();
            Self(dir)
        }

        fn script(&self, name: &str, body: &str) {
            let paths: Vec<_> = std::env::split_paths(&std::env::var_os("PATH").unwrap())
                .filter(|dir| dir.is_absolute()).collect();
            let shell = executable("sh", &paths, false).unwrap();
            let path = self.0.join(name);
            fs::write(&path, format!("#!{}\n{body}\n", shell.display())).unwrap();
            fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
        }
    }

    impl Drop for CommandPath {
        fn drop(&mut self) { fs::remove_dir_all(&self.0).unwrap(); }
    }

    #[test]
    fn resolves_commands_in_path_order() {
        let first = CommandPath::new("command-first");
        let second = CommandPath::new("command-second");
        fs::write(first.0.join("timeout"), "not executable").unwrap();
        first.script("probe", r#"
            case "$0" in */ping) ;; *) exit 1 ;; esac
            test "$LC_ALL" = C && test "$SYSTEMD_COLORS" = 0 && test -z "$SYSTEMD_PAGER" || exit 1
            printf '  first: %s\n' "$1"
        "#);
        symlink("probe", first.0.join("ping")).unwrap();
        second.script("timeout", r#"
            test "$1" = 4 || exit 1
            case "$2" in /*) ;; *) exit 1 ;; esac
            shift
            exec "$@"
        "#);
        second.script("ping", "exit 1");
        let path = std::env::join_paths([&first.0, &second.0]).unwrap();
        assert_eq!(local_with_path("ping", &["two words"], &path, false).as_deref(), Some("first: two words"));
        let reversed = std::env::join_paths([&second.0, &first.0]).unwrap();
        assert_eq!(local_with_path("ping", &[], &reversed, false), None);
    }

    #[test]
    fn missing_commands_are_unavailable() {
        let dir = CommandPath::new("command-missing");
        dir.script("ping", "exit 0");
        assert_eq!(local_with_path("ping", &[], dir.0.as_os_str(), false), None);
        dir.script("timeout", "printf 'unexpected timeout launch'");
        assert_eq!(local_with_path("systemd-analyze", &[], dir.0.as_os_str(), false), None);
        assert_eq!(local_with_path("ping", &[], OsStr::new(":"), false), None);
    }

    #[test]
    fn privileged_lookup_rejects_writable_paths() {
        let dir = CommandPath::new("command-writable");
        fs::set_permissions(&dir.0, fs::Permissions::from_mode(0o777)).unwrap();
        dir.script("timeout", "printf 'unexpected timeout launch'");
        dir.script("ping", "exit 0");
        assert_eq!(search_path(Some(dir.0.clone().into_os_string()), true), search_path(None, true));
        assert_eq!(local_with_path("ping", &[], dir.0.as_os_str(), true), None);
    }

    #[test]
    fn loopback() {
        assert_eq!(endpoint("0100007F:01BB").unwrap(), "[127.0.0.1]:443");
        assert_eq!(ip("00000000000000000000000001000000").unwrap(), "::1");
        assert!(inspect(Some("-f")).is_err());
    }
}
