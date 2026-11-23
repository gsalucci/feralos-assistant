# AppArmor profile backups are written into `/etc/apparmor.d`, where the parser reads them as profiles

Kind: defect. ursine tag: v0.48.0.

Status: fixed at 5c26e48 (2026-11-23), issue 11 is closed and the code shows the fix; not re-run.

Fixed by commit e4fcb7e (released in 0.49.0): `src/ursine-core/src/modules/apparmor.rs:630` now calls `rotate_profile`, which writes the slots under `/var/backups/ursine/apparmor` with the profile path encoded (lines 635 to 666). Backups already written into `/etc/apparmor.d` by 0.48.0 are not removed by any code I found, so a machine that ran 0.48.0 may still need them deleted by hand.

`apparmor_profile_set` rotates the profile file before writing it ([`src/ursine-core/src/modules/apparmor.rs:584`](https://github.com/skea999/ursine/blob/v0.48.0/src/ursine-core/src/modules/apparmor.rs#L584)). The rotation names its slots by appending `.ursine-backup`, `.ursine-backup.1`, ... to the file name ([`src/ursine-core/src/backup_configs.rs:26`](https://github.com/skea999/ursine/blob/v0.48.0/src/ursine-core/src/backup_configs.rs#L26)), so the backups sit in `/etc/apparmor.d` next to the profile, and the profile directory is exactly what AppArmor tools read. Once two backups of one profile exist, they define the same profile twice.

**Observed** on FeralOS (AppArmor tools installed, ursine v0.48.0), after `usr.bin.jq` had been written more than once:

```
$ ls /etc/apparmor.d | grep jq
usr.bin.jq
usr.bin.jq.ursine-backup
usr.bin.jq.ursine-backup.1

$ ursinectl --json --yes apparmor apparmor_set_mode mode=complain path=/etc/apparmor.d/usr.bin.tmux
code: Internal
error: command failed: ERROR: Conflicting profiles for /usr/bin/true defined in two files:
- /etc/apparmor.d/usr.bin.jq.ursine-backup.1
- /etc/apparmor.d/usr.bin.jq.ursine-backup
```

A profile unrelated to the one that was written (tmux) can no longer have its mode changed. In the same state `apparmor_reload_all` still answered normally, so which tools read the whole directory was not traced.

**Expected:** backups stored outside the directory the AppArmor tools read.
