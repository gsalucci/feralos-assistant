# `set_niri_section` writes `cursor { size N }`, a key niri 25.11 rejects

Kind: defect. ursine tag: v0.48.0.

Status: fixed at 5c26e48 (2026-11-23), issue 9 is closed and the code shows the fix; not re-run.

Fixed by commit e4fcb7e (released in 0.49.0): `src/ursine-core/src/modules/niri/kdl.rs` now reads `["cursor", "xcursor-size"]` (line 30) and writes `set_integer(doc, "cursor", "xcursor-size", size);` (line 305). The theme key was changed in the same way, `set_string(doc, "cursor", "xcursor-theme", theme);` (line 316), which this brief had not tested. Commit c017a9f separately moved the niri editor to the KDL dialect niri 25.11 parses.

The `cursor` section writes the node `size` inside `cursor { }` ([`src/ursine-core/src/modules/niri/kdl.rs:305`](https://github.com/skea999/ursine/blob/v0.48.0/src/ursine-core/src/modules/niri/kdl.rs#L305)) and reads the same place back ([`src/ursine-core/src/modules/niri/kdl.rs:30`](https://github.com/skea999/ursine/blob/v0.48.0/src/ursine-core/src/modules/niri/kdl.rs#L30)). niri 25.11 does not know a node `size` there; the name it accepts is `xcursor-size`. The theme is written as `theme` in the same way ([`src/ursine-core/src/modules/niri/kdl.rs:316`](https://github.com/skea999/ursine/blob/v0.48.0/src/ursine-core/src/modules/niri/kdl.rs#L316)); that name was not tested.

**Observed** on FeralOS (niri 25.11, ursine v0.48.0), over the daemon socket as the desktop user (`wire.sh` sends one request over that socket):

```
$ sh /root/validate/wire.sh call niri {"action":"set_niri_section","section":"cursor","value":{"size":32}}
{"v":7,"id":2,"type":"err","error":{"code":"invalid","message":"niri rejected the configuration; run Validate for details"}}
$ sh /root/validate/wire.sh call niri {"action":"validate_niri_config","proposed":"cursor {\n    size 32\n}\n"}
{"valid":false,"errors":[...,{"message":"unexpected node `size`","line":2,"section":"cursor","field":"size"}]}
$ sh /root/validate/wire.sh call niri {"action":"validate_niri_config","proposed":"cursor {\n    xcursor-size 32\n}\n"}
{"valid":true,"errors":[]}
```

**Expected:** the `cursor` section writes and reads `xcursor-size` (and, after checking against niri, the matching theme key).
