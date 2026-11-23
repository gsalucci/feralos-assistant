# The niri write actions use a different version of the KDL language than niri 25.11

Kind: defect. ursine tag: v0.48.0.
Status: fixed at 5c26e48 (2026-11-23), issue 8 is closed and the code shows the fix (not re-run).
Fixed by commit c017a9f (0.49.0): `Cargo.toml:49` is now `kdl = "4"` (KDL version 1), the node `autoformat` calls are gone, and the document is formatted once per applied section (`doc.fmt()` at `src/ursine-core/src/modules/niri/kdl.rs:375`).

niri 25.11 reads its configuration as KDL version 1 (KDL is the configuration language niri uses). ursine parses and writes it with the crate `kdl` version 6 ([`Cargo.toml:49`](https://github.com/skea999/ursine/blob/v0.48.0/Cargo.toml#L49)), which is KDL version 2. Two differences break `set_niri_section`:

1. **Booleans and null.** niri writes `true`, `false` and `null` bare; KDL version 2 only accepts `#true`, `#false`, `#null`. `set_niri_section` parses the current file first and stops with `niri config could not be parsed` ([`src/ursine-core/src/modules/niri/mod.rs:63`](https://github.com/skea999/ursine/blob/v0.48.0/src/ursine-core/src/modules/niri/mod.rs#L63)). A niri configuration with any bare boolean can never be edited. Converting the file to `#true` does not help: niri itself rejects that.
2. **Strings.** String values are stored as `KdlValue::String` ([`src/ursine-core/src/modules/niri/kdl.rs:1348`](https://github.com/skea999/ursine/blob/v0.48.0/src/ursine-core/src/modules/niri/kdl.rs#L1348)), and KDL version 2 prints a simple string without quotes (`accel-profile flat`). niri 25.11 rejects that form; the quoted form (`accel-profile "flat"`) is accepted.

**Observed** on FeralOS (niri 25.11, ursine v0.48.0), over the daemon socket as the desktop user (the only way in, see brief 15; `wire.sh` sends one request over that socket), on that user's own niri configuration:

```
$ sh /root/validate/wire.sh call niri {"action":"set_niri_section","section":"layout","value":{"gaps":12}}
{"v":7,"id":2,"type":"err","error":{"code":"invalid","message":"niri config could not be parsed"}}
$ sh /root/validate/wire.sh call niri {"action":"validate_niri_config"}        (this one asks niri itself)
{"valid":true,"errors":[]}
$ kdlcheck <a copy of that file>                     (a small program that parses a file with the kdl 6 crate)
ERR: Failed to parse KDL document
  Expected identifier string at SourceSpan { offset: SourceOffset(3690), length: 4 }
  ...
$ niri validate -c <the same file with #true>
  × found `#`, expected `"`, `(`, `+`, `-`, `0`, `r`, `false`, `null` or `true`
 82 │     Super+Alt+S allow-when-locked=#true hotkey-overlay-title=#null { ... }
```

On a copy without bare booleans the write is attempted, and the string form fails:

```
$ sh /root/validate/wire.sh call niri {"action":"set_niri_section","section":"input.mouse","value":{"accel_profile":"flat"}}
{"v":7,"id":2,"type":"err","error":{"code":"invalid","message":"niri rejected the configuration; run Validate for details"}}
$ sh /root/validate/wire.sh call niri {"action":"validate_niri_config","proposed":"input {\n    mouse {\n        accel-profile flat\n    }\n}\n"}
{"valid":false,"errors":[...,{"message":"identifiers cannot be used as arguments","line":3,"section":"input","field":"accel-profile"}]}
$ ... "proposed": ... accel-profile \"flat\" ...
{"valid":true,"errors":[]}
```

**Expected:** ursine reads and writes the KDL version that the installed niri reads, so a stock niri configuration can be edited and the written strings are quoted.
