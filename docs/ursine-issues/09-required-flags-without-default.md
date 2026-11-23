# Required yes/no flags that have an obvious default

Kind: enhancement. ursine tag: v0.48.0.

Several actions require a flag every caller must state: `system` on the flatpak actions ([`src/ursine-api/src/action.rs:67`](https://github.com/skea999/ursine/blob/v0.48.0/src/ursine-api/src/action.rs#L67) and following), `all` on nix `upgrade` ([`src/ursine-api/src/action.rs:107`](https://github.com/skea999/ursine/blob/v0.48.0/src/ursine-api/src/action.rs#L107)), `remove_files` on `delete_user`. People rarely say them ("install the gimp flatpak"), so a client must either ask every time or guess.

**Proposal:** `#[serde(default)]` with a documented default where one is safe (user scope for flatpak, keep files on delete), leaving the flag required only where no default is safe.
