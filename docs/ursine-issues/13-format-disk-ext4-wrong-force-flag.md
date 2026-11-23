# `format_disk` fails for ext4: `mkfs.ext4` is given `-f`, its force flag is `-F`

Kind: defect. ursine tag: v0.48.0.
Status: fixed at 5c26e48 (2026-11-23), issue 2 is closed and the code shows the fix (not re-run).
Fixed by commit e4fcb7e (0.49.0): `src/ursine-core/src/modules/disks/mod.rs:698` is now `"ext4" | "ntfs" => vec!["-F".to_string()],` and btrfs and xfs keep `-f` (line 699).

`mkfs_args` returns `-f` for `ext4`, `btrfs` and `xfs` alike ([`src/ursine-core/src/modules/disks/mod.rs:697`](https://github.com/skea999/ursine/blob/v0.48.0/src/ursine-core/src/modules/disks/mod.rs#L697)). `-f` is the force flag of `mkfs.btrfs` and `mkfs.xfs`, but `mkfs.ext4` (e2fsprogs) uses `-F`; it rejects `-f`.

**Observed** on Alpine edge with ursine v0.48.0, `disks_format = true`, a loop device as target: `ursinectl --yes disks format_disk device=<loop device> confirm_device=<same> fstype=ext4` ran `/sbin/mkfs.ext4 -f` and failed with `unrecognized option: f`.

**Expected:** `-F` for ext4 (as the code already does for ntfs on the next line).

**Also on FeralOS** (dinit, btrfs root, ursine v0.48.0): there `mkfs.ext4` and `mke2fs` are not installed at all (e2fsprogs is absent), so the answer is `Unavailable` and the `-f` problem is not reached:

```
$ ursinectl-0.48.0 --json --yes disks format_disk device=/dev/loop0 fstype=ext4 confirm_device=/dev/loop0
code: Unavailable
error: mkfs tool is not installed
fix: install mkfs.ext4 (e2fsprogs, xfsprogs, btrfs-progs, dosfstools, …)
```

With a stand-in `mkfs.ext4` that records its arguments, the first call ran it as `-f /dev/loop0`, the same arguments as on Alpine. `fstype=xfs` also answers `Unavailable`; `btrfs` and `vfat` format the loop device.
