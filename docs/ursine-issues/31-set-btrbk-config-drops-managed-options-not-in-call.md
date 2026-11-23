# `set_btrbk_config` removes the managed options that the call does not name

Kind: defect. first seen at v0.48.0, still present at 5c26e48.

Status: open, not filed at 5c26e48 (2026-11-23), the block is still rendered from this call's options only; not re-run (checked on a copy of the function).

The action is documented as "Update managed global btrbk options". The handler renders a managed block from the options of this one call only ([`src/ursine-core/src/modules/snapshots/conf.rs:184`](https://github.com/skea999/ursine/blob/5c26e48cd408a30eac87a6d9c2900219cb58f029/src/ursine-core/src/modules/snapshots/conf.rs#L184)) and deletes every managed option line that sits before the first section ([`src/ursine-core/src/modules/snapshots/conf.rs:214`](https://github.com/skea999/ursine/blob/5c26e48cd408a30eac87a6d9c2900219cb58f029/src/ursine-core/src/modules/snapshots/conf.rs#L214)). An option set by an earlier call and not repeated in the next one is therefore gone. A client that changes one option has to read the file, merge, and send all of them. This is a different problem from brief 25 (the block was added again on every call; upstream replaced the start marker in 0.49.0 but the end marker still stacks): here the earlier values are lost.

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
