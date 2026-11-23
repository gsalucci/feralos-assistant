# `create_snapshot` also deletes snapshots, without `--yes` and without saying so

Kind: behaviour. first seen at v0.48.0, still present at 5c26e48.

Status: open, not filed at 5c26e48 (2026-11-23), `create_snapshot` still runs `btrbk snapshot` and is still not gated by `--yes`; not re-run.

The action is documented as "Run a snapshot-only btrbk pass for a config section" ([`src/ursine-api/src/action.rs:516`](https://github.com/skea999/ursine/blob/5c26e48cd408a30eac87a6d9c2900219cb58f029/src/ursine-api/src/action.rs#L516)) and runs `btrbk snapshot` ([`src/ursine-core/src/modules/snapshots/mod.rs:28`](https://github.com/skea999/ursine/blob/5c26e48cd408a30eac87a6d9c2900219cb58f029/src/ursine-core/src/modules/snapshots/mod.rs#L28)). `btrbk snapshot` applies the retention rules of the configuration after it makes the snapshot, and deletes what they no longer keep. The action's gate is `Gate::Never` in the action catalogue ([`src/ursine-api/src/catalogue.rs:932`](https://github.com/skea999/ursine/blob/5c26e48cd408a30eac87a6d9c2900219cb58f029/src/ursine-api/src/catalogue.rs#L932); since 0.49.0 the destructive list lives there, not in `ursinectl/src/cli.rs`), so `ursinectl` asks for no confirmation, while `delete_snapshot` and `restore_snapshot` are in the list. The answer carries btrbk's own text, so the deletion is visible only to a client that reads it.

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
