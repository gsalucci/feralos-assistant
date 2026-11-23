# `complete-security-config` post-install inserts the audit watches again on every run

Kind: defect. Package source: `skea999/feralos-aports`, commit a92ed69 (found while reviewing FeralOS e2ecda9).
Status: open at a92ed69 (2026-11-23). Filed as issue 2 on `skea999/feralos-aports` (open, no comment). The only later change in that repository, e05c36e, adds `niri-base-config` and edits `wayle-config`, not this package.

The post-install script of `complete-security-config` adds the sudo, doas and secure shell watches to `/etc/audit/audit.rules` and is meant to be idempotent ("a watch line already present in the file is never inserted twice", [`post-install:5`](https://github.com/skea999/feralos-aports/blob/a92ed698ddf27d565c877160c49f5aa2b4c7006d/src/complete-security-config/complete-security-config.post-install#L5)). Its presence test is `grep -qF "$line" "$rules"` ([`post-install:22`](https://github.com/skea999/feralos-aports/blob/a92ed698ddf27d565c877160c49f5aa2b4c7006d/src/complete-security-config/complete-security-config.post-install#L22)) and every `$line` starts with `-w`. BusyBox `grep`, which Alpine uses, reads the pattern `-w /etc/ssh/ ...` as options and fails with "unrecognized option" (exit status 2), so the test never succeeds and the line is added on every run. The script runs on every install and upgrade of the package.

**Observed**, in `alpine:3.22` (BusyBox v1.37.0), with the script and the shipped `audit.rules` from the package commit, `/etc/sudoers`, `/etc/sudoers.d` and `/etc/ssh` present, running the script three times:

```
run 1: 3 watch lines
run 2: 6 watch lines
run 3: 9 watch lines
grep -qF "-w /etc/ssh/ -p wa -k sshd_config" audit.rules   -> "grep: unrecognized option" and exit=2
grep -qxF -e "-w /etc/ssh/ -p wa -k sshd_config" audit.rules -> exit=0 (after the first insertion)
```

The rules file grows by the same lines with every install and upgrade of the package. I did not test how the kernel audit system treats the duplicate watches.

**How verified:** the script's own logic (the loop and the `awk` insertion, with the file path changed to a copy) was run three times in a throw-away container; the container was removed afterwards.

**Expected:** the presence test takes the line as a pattern, not as an option, and matches whole lines. Smallest fix at `post-install:22`: `grep -qxF -e "$line" "$rules"`.
