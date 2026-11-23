# `mkfs.ext4` and the xfs tools are not shipped, so a disk cannot be formatted as ext4 or xfs

Kind: gap. FeralOS source: branch `develop`, commit e2ecda9.
Status: open at e2ecda9 (2026-11-23), `e2fsprogs` is still removed and `xfsprogs` is still not listed; still the same at c73d76d (neither name occurs in `internal_rules.yaml`). Filed as issue 6 on `skea999/feralos`, CLOSED by the reporter on 2026-11-23 by decision: "mkfs.ext4 and the xfs tools will not be shipped. Ursine on this distro will have to work around this, probably do not offer those fs if tools for them are not detected". Issue 13 is a duplicate of it, also closed. The brief stays as the record.

`e2fsprogs` was removed from the standard packages ([`CHANGELOG.md:96`](https://github.com/skea999/feralos/blob/c73d76db5e4dbb42d97ca7d3047459962bf8e0bf/CHANGELOG.md#L96)); `src/variables/internal_rules.yaml` lists `btrfs-progs` ([`:157`](https://github.com/skea999/feralos/blob/c73d76db5e4dbb42d97ca7d3047459962bf8e0bf/src/variables/internal_rules.yaml#L157)) and `dosfstools` ([`:160`](https://github.com/skea999/feralos/blob/c73d76db5e4dbb42d97ca7d3047459962bf8e0bf/src/variables/internal_rules.yaml#L160)) and nothing for xfs (no `xfsprogs` anywhere in `src`). The administration daemon `ursine` offers `format_disk` for ext4, xfs, btrfs and vfat.

**Observed** on a fresh FeralOS install, with a loop device as the target (never a real disk):

```
mkfs.ext4 on this machine: absent; mke2fs: absent; e2fsprogs: not installed

$ ursinectl-0.48.0 --json --yes disks format_disk device=/dev/loop0 fstype=ext4 confirm_device=/dev/loop0
code: Unavailable
error: mkfs tool is not installed
fix: install mkfs.ext4 (e2fsprogs, xfsprogs, btrfs-progs, dosfstools, …)

$ ursinectl-0.48.0 --json --yes disks format_disk device=/dev/loop0 fstype=xfs confirm_device=/dev/loop0
code: Unavailable
error: mkfs tool is not installed
fix: install mkfs.xfs (e2fsprogs, xfsprogs, btrfs-progs, dosfstools, …)
```

`fstype=vfat` and `fstype=btrfs` formatted the loop device.

**Expected:** `e2fsprogs` and `xfsprogs` installed, or the choice stated in the documentation (FeralOS formats btrfs and vfat only), so a user formatting a data disk or a USB stick is not surprised.
