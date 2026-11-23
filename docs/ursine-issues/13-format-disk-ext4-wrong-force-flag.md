# `format_disk` fails for ext4: `mkfs.ext4` is given `-f`, its force flag is `-F`

Kind: defect. ursine tag: v0.48.0.

`mkfs_args` returns `-f` for `ext4`, `btrfs` and `xfs` alike ([`src/ursine-core/src/modules/disks/mod.rs:697`](https://github.com/skea999/ursine/blob/v0.48.0/src/ursine-core/src/modules/disks/mod.rs#L697)). `-f` is the force flag of `mkfs.btrfs` and `mkfs.xfs`, but `mkfs.ext4` (e2fsprogs) uses `-F`; it rejects `-f`.

**Observed** on Alpine edge with ursine v0.48.0, `disks_format = true`, a loop device as target: `ursinectl --yes disks format_disk device=<loop device> confirm_device=<same> fstype=ext4` ran `/sbin/mkfs.ext4 -f` and failed with `unrecognized option: f`.

**Expected:** `-F` for ext4 (as the code already does for ntfs on the next line).
