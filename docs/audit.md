# Reading an audit

`systrace audit --json` returns an inventory, observations, visible application groups, memory and system interrupt rate. It does not execute recommendations. Each observation contains evidence, confidence, impact, a recommended next step, risk, verification and recovery. The verification strings are for human review.

| Trigger | Interpretation | Confidence and follow-up |
|---|---|---|
| Memory PSI some avg10 ≥ 5% | At least one task recently stalled | High for stalls. Save work, inspect large groups, repeat the reading |
| Root filesystem ≥ 90% used | Low space for writes | High for occupancy. Inspect `df -h /` and verify backups before moving files |
| Performance governor with measurable battery draw | Policy may cost battery life | Medium. Compare the same workload with a balanced profile, then restore the old profile |
| PCI runtime active and control on | Runtime suspension forbidden | Low for wasted energy. Inspect driver support. Never force suspend on a storage device |
| Visible journal errors | Log lines from the latest 50 matching entries this boot | Medium. A line is not a unique failure. Inspect recurring units locally |
| System interrupts > 10,000/s | Possible idle disruption | Low. Repeat at idle and compare IRQ sources. Workload and core count matter |
| Complete application PSS ≥ 1 GiB | Large attributed footprint | High for the reading. Inspect up to five groups and check workload before closing anything |

These thresholds are triage heuristics. A quiet audit does not guarantee a healthy machine. High usage may be intentional. The inventory includes running system services, enabled service files, XDG autostart candidates, zram device names, swappiness, CPU policies and PCI state. Enabled units may never start. Autostart detection checks /etc/xdg and the user directory with Hidden and GNOME enabled flags. It cannot resolve desktop-specific launch logic, all XDG search paths or user manager dependencies. Only root filesystem saturation is tested.

The system helper calls use fixed /usr/bin paths with a four-second timeout. Access to systemd or the journal may fail in a container. No raw journal messages enter the report. Boot blame durations overlap. Repeated critical path delays deserve inspection with `systemctl status UNIT` and `systemctl list-dependencies --reverse UNIT`. Leave security, update and firewall services enabled. Audit never writes tunables or manages services.
