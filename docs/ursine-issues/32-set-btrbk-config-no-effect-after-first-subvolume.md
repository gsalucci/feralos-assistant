# `set_btrbk_config` has no effect on an option that the file also sets below the first `subvolume` line

Kind: defect. ursine tag: v0.48.0.

The handler puts its managed block at the top of the file and removes managed option lines only while no `volume`, `subvolume` or `target` line has been seen ([`src/ursine-core/src/modules/snapshots/conf.rs:108`](https://github.com/skea999/ursine/blob/v0.48.0/src/ursine-core/src/modules/snapshots/conf.rs#L108) to [`src/ursine-core/src/modules/snapshots/conf.rs:115`](https://github.com/skea999/ursine/blob/v0.48.0/src/ursine-core/src/modules/snapshots/conf.rs#L115)). The same option written below such a line is kept, and btrbk reads an option below a `subvolume` line as the setting of that subvolume, which wins over the global one. The call answers success and the setting that btrbk uses does not change. FeralOS ships its `btrbk.conf` with `subvolume /` before its options, so every managed option is affected there.

**Observed** on FeralOS (ursine v0.48.0, btrbk 0.32.6):

```
$ ursinectl-0.48.0 --json --yes snapshots set_btrbk_config settings={"snapshot_preserve":"14d 4w"}
$ grep -v '^#' /etc/btrbk/btrbk.conf
snapshot_preserve 14d 4w

snapshot_dir         /btrbk/snapshots
subvolume            /
incremental          yes
timestamp_format     long
preserve_hour_of_day 2
snapshot_preserve    7d 4w 3m
snapshot_preserve_min latest
$ btrbk -c /etc/btrbk/btrbk.conf --format raw list config
format="config" source_url='/' ... snapshot_preserve='7d 4w 3m (sunday, 02:00)' ...
```

**Expected:** a typed error (or a warning in the answer) when the option is already set in a section, or the call changes the value that btrbk uses.
