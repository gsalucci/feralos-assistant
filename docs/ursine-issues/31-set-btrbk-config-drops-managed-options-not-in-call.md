# `set_btrbk_config` removes the managed options that the call does not name

Kind: defect. ursine tag: v0.48.0.

The action is documented as "Update managed global btrbk options". The handler renders a managed block from the options of this one call only ([`src/ursine-core/src/modules/snapshots/conf.rs:194`](https://github.com/skea999/ursine/blob/v0.48.0/src/ursine-core/src/modules/snapshots/conf.rs#L194)) and deletes every managed option line that sits before the first section ([`src/ursine-core/src/modules/snapshots/conf.rs:115`](https://github.com/skea999/ursine/blob/v0.48.0/src/ursine-core/src/modules/snapshots/conf.rs#L115)). An option set by an earlier call and not repeated in the next one is therefore gone. A client that changes one option has to read the file, merge, and send all of them. This is a different problem from brief 25 (the block is added again on every call): here the earlier values are lost.

**Observed** on FeralOS (ursine v0.48.0), two calls in a row on the shipped file:

```
$ ursinectl-0.48.0 --json --yes snapshots set_btrbk_config settings={"snapshot_preserve":"14d 4w"}
$ ursinectl-0.48.0 --json --yes snapshots set_btrbk_config settings={"timestamp_format":"short"}
$ cat /etc/btrbk/btrbk.conf
# --- Ursine managed options ---
timestamp_format short
# --- end Ursine managed options ---

# --- Ursine managed options ---
# --- end Ursine managed options ---
...
```

After the first call the file began with `snapshot_preserve 14d 4w`; after the second that line is gone and the older block is empty.

**Expected:** options that the call does not name keep their value, or the documentation says that the call replaces the whole set.
