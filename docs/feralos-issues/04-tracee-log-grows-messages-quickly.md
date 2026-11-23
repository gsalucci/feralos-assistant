# `/var/log/messages` and the tracee log reach about 450 MB in the first half hour

Kind: observation. FeralOS source: branch `develop`, commit 8a5c900.

The security tracer `tracee` writes its output to `/var/log/dinit/tracee.log`, and the log collector `vector` writes every syslog message to `/var/log/messages` (`docs/vector_config_reference.yaml:47` is the `messages` sink, which takes all parsed input). Rotation is the daily `logrotate` job (`src/variables/internal_rules.yaml:198`), so nothing limits the size between two runs.

**Observed** on a fresh FeralOS install, hardening on, about 35 minutes after boot (the init process's `/proc/1/exe` is stamped 10:22, the files 10:57) while a long validation run was making calls:

```
-rw------- 1 root   root   451821719 Nov 23 10:57 /var/log/dinit/tracee.log
-rw-r--r-- 1 vector vector 453901919 Nov 23 10:57 /var/log/messages
```

The two sizes differ by about 2 MB, so most of `messages` is probably tracee output; the content of the files was not inspected, and no rate was measured. The activity of the run affects the growth.

**Expected:** a limit on the growth (a size rotation, or fewer tracee events in `messages`), so a machine's root file system is not filled between two daily rotations.
