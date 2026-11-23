# `set_btrbk_config` adds a new "Ursine managed options" block on every call

Kind: defect. ursine tag: v0.48.0.

`set_btrbk_config` removes the old managed option lines that sit before the first section, but keeps the comment lines around them, and then puts a freshly rendered block in front of everything ([`src/ursine-core/src/modules/snapshots/conf.rs:115`](https://github.com/skea999/ursine/blob/v0.48.0/src/ursine-core/src/modules/snapshots/conf.rs#L115), [`src/ursine-core/src/modules/snapshots/conf.rs:121`](https://github.com/skea999/ursine/blob/v0.48.0/src/ursine-core/src/modules/snapshots/conf.rs#L121)). The marker lines are comments, so they are never removed: each call adds one more block, and the older ones stay behind empty.

**Observed** on FeralOS (ursine v0.48.0), reading the file back after the validation run had changed the settings several times (the number of calls was not recorded):

```
$ ursinectl --json snapshots get_btrbk_config
{"path":"/etc/btrbk/btrbk.conf","exists":true,"content":"# --- Ursine managed options ---\nsnapshot_preserve 7d 4w 3m\n# --- end Ursine managed options ---\n\n# --- Ursine managed options ---\n# --- end Ursine managed options ---\n\n# --- Ursine managed option...
```

(The saved output stops there.) `grep -v ^# /etc/btrbk/btrbk.conf` on the same file shows a run of blank lines before the first setting.

**Expected:** one managed block that is replaced in place on every call.
