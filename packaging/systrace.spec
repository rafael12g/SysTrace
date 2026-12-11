%global debug_package %{nil}
%global _build_id_links none
%global _buildhost localhost
Name: systrace
Version: 0.1.0~alpha.1
Release: 1
Summary: Local Linux performance and energy monitor
License: GPL-3.0-only
URL: https://github.com/rafael12g/SysTrace
Source0: systrace
Source1: LICENSE
Source2: THIRD_PARTY.txt
ExclusiveArch: x86_64
Requires: glibc >= 2.39, libgcc

%description
Terminal system monitor with read-only audit, power telemetry and offline reports.

%prep
%build
%install
install -Dm755 "%{SOURCE0}" "%{buildroot}%{_bindir}/systrace"
install -Dm644 "%{SOURCE1}" "%{buildroot}%{_datadir}/licenses/systrace/LICENSE"
install -Dm644 "%{SOURCE2}" "%{buildroot}%{_datadir}/licenses/systrace/THIRD_PARTY.txt"

%files
%{_bindir}/systrace
%license %{_datadir}/licenses/systrace/*
