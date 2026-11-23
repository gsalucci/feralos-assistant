# `restore_snapshot` cannot restore onto a mounted subvolume, and the dry run says it can

Kind: defect. ursine tag: v0.48.0.

Status: fixed at 5c26e48 (2026-11-23), issue 13 is closed and the code shows the fix; not re-run.

Fixed by commit 51a470b (released in 0.49.0): `src/ursine-core/src/modules/snapshots/restore.rs:50-58` refuses a target found in `/proc/self/mountinfo` with `ErrorCode::Invalid` and the fix "unmount the target before restoring, or restore it from a recovery boot", in the preview and again in apply, before the backup chain rotates. One gap I read but did not run: the comparison is a plain string match (`mountinfo_contains`, line 142, and its own test says `/home/` does not match `/home`), so a target given with a trailing slash may still pass the preview.

The restore moves the live target to a backup name with a rename ([`src/ursine-core/src/backup_configs.rs:124`](https://github.com/skea999/ursine/blob/v0.48.0/src/ursine-core/src/backup_configs.rs#L124), called from [`src/ursine-core/src/modules/snapshots/restore.rs:83`](https://github.com/skea999/ursine/blob/v0.48.0/src/ursine-core/src/modules/snapshots/restore.rs#L83)) and then takes a snapshot into the old place. A mount point cannot be renamed, so the restore fails for any target that is a mounted subvolume. A normal btrfs layout mounts its subvolumes separately (on FeralOS `/home` is the mounted subvolume `@home`). The preview only checks that the target is a directory ([`src/ursine-core/src/modules/snapshots/restore.rs:50`](https://github.com/skea999/ursine/blob/v0.48.0/src/ursine-core/src/modules/snapshots/restore.rs#L50)) and prints the command it would run ([`src/ursine-core/src/modules/snapshots/restore.rs:18`](https://github.com/skea999/ursine/blob/v0.48.0/src/ursine-core/src/modules/snapshots/restore.rs#L18)), so it reports success for a restore that cannot work. The chain of older backups is shifted before the rename ([`src/ursine-core/src/backup_configs.rs:48`](https://github.com/skea999/ursine/blob/v0.48.0/src/ursine-core/src/backup_configs.rs#L48)), so a failed restore can still move an existing `/home.ursine-backup` one slot older and drop the oldest.

**Observed** on FeralOS (btrfs root; `/home` is the mounted subvolume `@home`), ursine v0.48.0:

```
$ ursinectl --json --yes snapshots restore_snapshot snapshot=/.snapshots/home.20261101T0300 target=/home dry_run=true
{"dry_run":true,"snapshot":"/.snapshots/home.20261101T0300","target":"/home","backup":"/home.ursine-backup","command":"mv /home /home.ursine-backup; btrfs subvolume snapshot /.snapshots/home.20261101T0300 /home"}
$ ursinectl --json --yes snapshots restore_snapshot snapshot=/.snapshots/home.20261101T0300 target=/home dry_run=false
code: Internal
error: backup rotation failed for /home: Resource busy (os error 16)
```

**Expected:** the preview refuses a target that is a mount point, with a typed error and a `fix`, or the restore uses a method that works for a mounted subvolume.
