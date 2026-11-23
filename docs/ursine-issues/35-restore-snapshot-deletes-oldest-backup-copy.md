# `restore_snapshot` deletes the oldest backup copy of the target once three exist, and says nothing about it

Kind: behaviour. first seen at v0.48.0, still present at 5c26e48.

Status: open, not filed at 5c26e48 (2026-11-23), `backup_configs.rs` is unchanged and the action documentation does not mention the limit; not re-run.

A restore moves the live target to `<target>.ursine-backup` first ([`src/ursine-core/src/modules/snapshots/restore.rs:92`](https://github.com/skea999/ursine/blob/5c26e48cd408a30eac87a6d9c2900219cb58f029/src/ursine-core/src/modules/snapshots/restore.rs#L92)). The backup chain keeps the number of copies set in `backup_configs.copies` (3 by default) and, to make room, removes the oldest slot with `remove_dir_all` ([`src/ursine-core/src/backup_configs.rs:48`](https://github.com/skea999/ursine/blob/5c26e48cd408a30eac87a6d9c2900219cb58f029/src/ursine-core/src/backup_configs.rs#L48) to [`src/ursine-core/src/backup_configs.rs:62`](https://github.com/skea999/ursine/blob/5c26e48cd408a30eac87a6d9c2900219cb58f029/src/ursine-core/src/backup_configs.rs#L62)). For a restore that slot is a whole directory tree, for example an earlier copy of `/home`, so the fourth restore permanently deletes the data of the first. The documentation of the action ("Restore a snapshot to a target. `dry_run` returns the preview", [`src/ursine-api/src/action.rs:520`](https://github.com/skea999/ursine/blob/5c26e48cd408a30eac87a6d9c2900219cb58f029/src/ursine-api/src/action.rs#L520)) does not mention the limit, and the preview names only the first backup path.

**Observed** on FeralOS (ursine v0.48.0, `copies = 3`), four restores in a row onto an unmounted directory, each time after `touch /mnt/rt/gen<N>` so the copies can be told apart:

```
$ ursinectl-0.48.0 --json --yes snapshots restore_snapshot snapshot=/.snapshots/home.20261101T0300 target=/mnt/rt dry_run=false
listing of /mnt after restore 3:
  /mnt/rt.ursine-backup holds: gen3
  /mnt/rt.ursine-backup.1 holds: gen2
  /mnt/rt.ursine-backup.2 holds: gen1
listing of /mnt after restore 4:
  /mnt/rt.ursine-backup holds: gen4
  /mnt/rt.ursine-backup.1 holds: gen3
  /mnt/rt.ursine-backup.2 holds: gen2
```

The copy that held `gen1` was deleted by the fourth call, which answered success.

**Expected:** the documentation of the action says that at most `backup_configs.copies` backups are kept and that older ones are deleted; better, the preview names the backup that the call would delete.
