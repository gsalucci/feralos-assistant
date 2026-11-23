# `create_snapshot` also deletes snapshots, without `--yes` and without saying so

Kind: behaviour. ursine tag: v0.48.0.

The action is documented as "Run a snapshot-only btrbk pass for a config section" ([`src/ursine-api/src/action.rs:513`](https://github.com/skea999/ursine/blob/v0.48.0/src/ursine-api/src/action.rs#L513)) and runs `btrbk snapshot` ([`src/ursine-core/src/modules/snapshots/mod.rs:28`](https://github.com/skea999/ursine/blob/v0.48.0/src/ursine-core/src/modules/snapshots/mod.rs#L28)). `btrbk snapshot` applies the retention rules of the configuration after it makes the snapshot, and deletes what they no longer keep. The action is not in `is_destructive` ([`src/ursinectl/src/cli.rs:339`](https://github.com/skea999/ursine/blob/v0.48.0/src/ursinectl/src/cli.rs#L339)), so `ursinectl` asks for no confirmation, while `delete_snapshot` and `restore_snapshot` are in the list. The answer carries btrbk's own text, so the deletion is visible only to a client that reads it.

**Observed** on FeralOS with the shipped retention (`snapshot_preserve 7d 4w 3m`, `snapshot_preserve_min latest`, `preserve_hour_of_day 2`), ursine v0.48.0, calls one minute apart:

```
$ ls /btrbk/snapshots
ROOT.20261123T1711
ROOT.20261123T1734
$ ursinectl-0.48.0 --json --yes snapshots create_snapshot | jq -r .stdout | sed -n '/^\//,$p'
/
+++ /btrbk/snapshots/ROOT.20261123T1736
--- /btrbk/snapshots/ROOT.20261123T1734
$ ls /btrbk/snapshots
ROOT.20261123T1711
ROOT.20261123T1736
```

Five calls in a row left the first snapshot and the newest one only. A snapshot a user made by hand with this action is gone with the next call.

**Expected:** the documentation says that retention runs, and the action is marked as one that deletes (so `--yes` is required), or it runs btrbk in a mode that does not prune.
