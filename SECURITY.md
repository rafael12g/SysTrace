# Security policy

The current alpha is experimental. Run as an ordinary user. Do not set setuid, grant broad capabilities or change system security settings to expose metrics. The audit is observational. The only task action is confirmed SIGTERM via pidfd. PID 1 and SysTrace itself are protected. Changing permissions, disabling system protections and applying tuning automatically are outside the runtime's duties.

Live monitoring neither sends data externally nor starts a service. `network --ping HOST` explicitly invokes ping and may resolve a hostname. The separate installer contacts GitHub only in download mode. No command lines or environment blocks are collected from tasks. Process names, UID, cgroups, service names, timing, kernel version, IP addresses and file paths may still identify a machine. Protect terminal recordings and JSON. Anonymous reports omit names and conditions. Anonymous snapshots omit detailed inventory. Aggregate timing and memory data can still reveal characteristics of a host.

Review all files before publication. `scripts/privacy.py` checks committed and staged data with a small pattern set. It cannot certify the absence of secrets. Unsigned checksums do not authenticate a publisher.

Report vulnerabilities privately through GitHub private vulnerability reporting if enabled or contact the maintainer via [galaup.tech](https://galaup.tech) to arrange confidential disclosure. Include the affected version, impact and a minimal redacted reproduction. Avoid public exploit details or personal data.
