# No action for reboot, shutdown, hostname or timezone

Kind: enhancement. First seen at v0.48.0, still present at 5c26e48.
Status: closed but still present at 5c26e48 (2026-11-23), issue 1 on skea999/ursine is closed but no such action exists (the owner moved it to a backlog).

A search of `src/ursine-api/src/action.rs` and of the action catalogue ([`src/ursine-api/src/catalogue.rs`](https://github.com/skea999/ursine/blob/5c26e48cd408a30eac87a6d9c2900219cb58f029/src/ursine-api/src/catalogue.rs)) at 5c26e48 finds no reboot, shutdown, poweroff, hostname or timezone action (the only match for "power" is `set_bluetooth_power`). These are among the first things asked of an administration tool, and on FeralOS they have distribution-specific forms (`dinit-reboot` and `dinit-poweroff`, since busybox `poweroff` does nothing under dinit).
