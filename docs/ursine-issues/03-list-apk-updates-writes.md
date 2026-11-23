# `list_apk_updates` refreshes the package index, so it is not a read

Kind: behaviour. ursine tag: v0.48.0.

The handler of `ListApkUpdates` ([`src/ursine-core/src/modules/packages_apk/mod.rs:104`](https://github.com/skea999/ursine/blob/v0.48.0/src/ursine-core/src/modules/packages_apk/mod.rs#L104)) runs `apk update` first ([`src/ursine-core/src/modules/packages_apk/mod.rs:109`](https://github.com/skea999/ursine/blob/v0.48.0/src/ursine-core/src/modules/packages_apk/mod.rs#L109)), which rewrites the index cache and needs the network. A client that treats listing as harmless gets a write and a possible network failure.

**Options:** document it on the action, or split the refresh from the listing (a `refresh` flag that defaults to today's behaviour).

**How found:** classifying actions as read-only by reading each handler.
