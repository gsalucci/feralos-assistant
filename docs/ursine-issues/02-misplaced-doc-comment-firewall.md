# A doc comment is attached to the wrong firewall action

Kind: defect. ursine tag: v0.48.0.

`/// Reload firewalld.` sits directly above the comment of `SetFirewallEnabled` ([`src/ursine-api/src/action.rs:487`](https://github.com/skea999/ursine/blob/v0.48.0/src/ursine-api/src/action.rs#L487)), so it became the first line of that action's documentation. `ReloadFirewall` ([`src/ursine-api/src/action.rs:506`](https://github.com/skea999/ursine/blob/v0.48.0/src/ursine-api/src/action.rs#L506)) has no doc comment.

**Expected:** the line moved down to `ReloadFirewall`.

**How found:** using doc comments as action descriptions; verified in the source at v0.48.0.
