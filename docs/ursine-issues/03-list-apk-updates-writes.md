# `list_apk_updates` refreshes the package index, so it is not a read

Kind: behaviour. ursine tag: v0.48.0.
Status: fixed at 5c26e48 (2026-11-23), issue 1 is closed; the option "document it" was taken, the refresh itself remains (not re-run).
Fixed by commit e3a3681: the doc comment of `ListApkUpdates` (`src/ursine-api/src/action.rs:184`) says "Not read-only: the handler runs `apk update` first", and the new action catalogue classes it `Effect::Mutating` (`src/ursine-api/src/catalogue.rs:1790`, test). No `refresh` flag was added.

The handler of `ListApkUpdates` ([`src/ursine-core/src/modules/packages_apk/mod.rs:104`](https://github.com/skea999/ursine/blob/v0.48.0/src/ursine-core/src/modules/packages_apk/mod.rs#L104)) runs `apk update` first ([`src/ursine-core/src/modules/packages_apk/mod.rs:109`](https://github.com/skea999/ursine/blob/v0.48.0/src/ursine-core/src/modules/packages_apk/mod.rs#L109)), which rewrites the index cache and needs the network. A client that treats listing as harmless gets a write and a possible network failure.

**Options:** document it on the action, or split the refresh from the listing (a `refresh` flag that defaults to today's behaviour).

**How found:** classifying actions as read-only by reading each handler.
