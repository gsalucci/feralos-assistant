#!/bin/sh
# Inside the guest, as root: each daemon finding of the second pass, with the exact command and what it printed.
U=ursinectl-0.48.0
run() { echo; echo "\$ $*"; sh -c "$*" 2>&1 | head -${LINES_MAX:-14}; echo "[exit ${PIPESTATUS_FAKE:-?}]" >/dev/null; }
sh /root/validate/fixture.sh prepare apparmor apparmor_easyprof '{}' >/dev/null 2>&1
echo "== 1. apparmor_cleanprof: aa-cleanprof is run without a silent flag and asks a question (needs a terminal)"
[ -f /etc/apparmor.d/usr.bin.tmux ] || printf '#include <tunables/global>\n/usr/bin/tmux {\n  #include <abstractions/base>\n}\n' > /etc/apparmor.d/usr.bin.tmux
run "$U --json --yes apparmor apparmor_cleanprof name=/usr/bin/tmux </dev/null"
run "aa-cleanprof -s /usr/bin/tmux </dev/null | head -3"
echo; echo "== 2. apparmor_easyprof with policy_groups cannot succeed: aa-easyprof verifies the policy and the group uses @{APPNAME}, which the daemon cannot define"
run "$U --json --yes apparmor apparmor_easyprof binary=/opt/tools/scanner-app policy_groups=opt-application"
run "$U --json --yes apparmor apparmor_easyprof binary=/usr/bin/ffmpeg policy_groups=user-application"
run "$U --json --yes apparmor apparmor_easyprof binary=/usr/bin/ffmpeg"
run "aa-easyprof -p opt-application /opt/tools/scanner-app >/tmp/p.txt 2>/tmp/e.txt; tail -1 /tmp/e.txt; apparmor_parser -QTK /tmp/p.txt 2>&1 | head -3"
run "aa-easyprof --no-verify -p opt-application /opt/tools/scanner-app | grep -n 'APPNAME' | head -3"
run "aa-easyprof --help | grep -i -A1 'template-var\|variable' | head -6"
echo; echo "== 3. init_btrbk_config writes a configuration for a layout FeralOS does not have (volume / subvolume home, snapshot_dir /.snapshots) and then create_snapshot fails"
cp /etc/btrbk/btrbk.conf /root/btrbk.conf.keep; rm -f /etc/btrbk/btrbk.conf
run "$U --json --yes snapshots init_btrbk_config | jq -r .content"
run "$U --json --yes snapshots create_snapshot"
run "ls -d /.snapshots /btrbk/snapshots"
cp /root/btrbk.conf.keep /etc/btrbk/btrbk.conf
echo; echo "== 4. set_default_firewall_zone passes --permanent together with --set-default-zone"
run "$U --json --yes firewall set_default_firewall_zone zone=work"
run "firewall-cmd --set-default-zone=work --permanent"
run "firewall-cmd --set-default-zone=work"
firewall-cmd --set-default-zone=public >/dev/null 2>&1
run "firewall-cmd --version"
echo; echo "== 5. format_disk: FeralOS ships no mkfs.ext4 (or xfs, exfat tools); fstypes the machine can make:"
run "ls /sbin/mkfs.* /usr/sbin/mkfs.* 2>/dev/null"
run "$U --json --yes disks format_disk device=/dev/loop3p1 fstype=ext4 confirm_device=/dev/loop3p1"
run "$U --json --yes disks format_disk device=/dev/loop3p1 fstype=vfat confirm_device=/dev/loop3p1"
