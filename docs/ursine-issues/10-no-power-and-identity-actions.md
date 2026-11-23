# No action for reboot, shutdown, hostname or timezone

Kind: enhancement. ursine tag: v0.48.0.

A search of `src/ursine-api/src/action.rs` at v0.48.0 finds no reboot, shutdown, poweroff, hostname or timezone action. These are among the first things asked of an administration tool, and on FeralOS they have distribution-specific forms (`dinit-reboot` and `dinit-poweroff`, since busybox `poweroff` does nothing under dinit).
