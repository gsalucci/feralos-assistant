# `/var/log/messages` and the tracee log reach about 450 MB in the first half hour

Kind: observation. FeralOS source: branch `develop`, commit e2ecda9.
Status: open at e2ecda9 (2026-11-23), nothing in the source limits the growth, and the source explains why the two files have almost the same size. Filed as issue 5 on `skea999/feralos` (open, no comment). The `internal_rules.yaml:198` link was re-verified at c73d76d (unchanged).

The security tracer `tracee` writes its output to `/var/log/dinit/tracee.log` ([`feralos-aports src/tracee/tracee.dinit:8`](https://github.com/skea999/feralos-aports/blob/a92ed698ddf27d565c877160c49f5aa2b4c7006d/src/tracee/tracee.dinit#L8)) with its full event catalog by default ([`tracee.conf:9`](https://github.com/skea999/feralos-aports/blob/a92ed698ddf27d565c877160c49f5aa2b4c7006d/src/tracee/tracee.conf#L9)). The log collector `vector` reads every `/var/log/dinit/*.log` file ([`src/vector-config/vector.yaml:23`](https://github.com/skea999/feralos-aports/blob/a92ed698ddf27d565c877160c49f5aa2b4c7006d/src/vector-config/vector.yaml#L23)) and its `messages` sink writes that input, together with the syslog input, to `/var/log/messages` ([`vector.yaml:80`](https://github.com/skea999/feralos-aports/blob/a92ed698ddf27d565c877160c49f5aa2b4c7006d/src/vector-config/vector.yaml#L80)). So every tracee event is written twice. Rotation is the daily `logrotate` job with `copytruncate` ([`feralos-aports src/logrotate-config/feralos:7`](https://github.com/skea999/feralos-aports/blob/a92ed698ddf27d565c877160c49f5aa2b4c7006d/src/logrotate-config/feralos#L7), installed through [`src/variables/internal_rules.yaml:198`](https://github.com/skea999/feralos/blob/c73d76db5e4dbb42d97ca7d3047459962bf8e0bf/src/variables/internal_rules.yaml#L198)), so nothing limits the size between two runs.

**Observed** on a fresh FeralOS install, hardening on, about 35 minutes after boot (the init process's `/proc/1/exe` is stamped 10:22, the files 10:57) while a long validation run was making calls:

```
-rw------- 1 root   root   451821719 Nov 23 10:57 /var/log/dinit/tracee.log
-rw-r--r-- 1 vector vector 453901919 Nov 23 10:57 /var/log/messages
```

The two sizes differ by about 2 MB, which fits the source reading above (the same tracee lines are copied into `messages`); the content of the files was not inspected, and no rate was measured. The activity of the run affects the growth.

**Expected:** a limit on the growth (a size rotation, or fewer tracee events in `messages`), so a machine's root file system is not filled between two daily rotations.
