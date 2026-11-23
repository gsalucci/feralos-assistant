# `enableBaseSecurity` and `enableCompleteSecurity` are documented as default true but are false when the key is missing

Kind: behaviour. FeralOS source: branch `develop`, commit e2ecda9.
Status: open at e2ecda9 (2026-11-23). Filed as issue 8 on `skea999/feralos` (open, no comment).

The split of the security stack into three switches (architecture decision record `docs/adr/ADR-014-security-variables.md`) sets the defaults `enableBaseSecurity: true`, `enableCompleteSecurity: true`, `enableHardening: false`. The defaults exist only in documents and in the template file:

- the template `src/variables/variables.yaml` has both keys true ([`variables.yaml:45`](https://github.com/skea999/feralos/blob/e2ecda95247be3400918f141b6f2593ac4ee7bb0/src/variables/variables.yaml#L45));
- `docs/guides/variables.md` says "Default `true`" in the table rows ([`variables.md:95`](https://github.com/skea999/feralos/blob/e2ecda95247be3400918f141b6f2593ac4ee7bb0/docs/guides/variables.md#L95), [`:96`](https://github.com/skea999/feralos/blob/e2ecda95247be3400918f141b6f2593ac4ee7bb0/docs/guides/variables.md#L96));
- the code has no default: the fields are plain booleans ([`config.go:50`](https://github.com/skea999/feralos/blob/e2ecda95247be3400918f141b6f2593ac4ee7bb0/src/utils/config/config.go#L50)) and `LoadConfig` ([`config.go:189`](https://github.com/skea999/feralos/blob/e2ecda95247be3400918f141b6f2593ac4ee7bb0/src/utils/config/config.go#L189)) unmarshals the file into an empty struct, so a missing key is `false`;
- with no configuration file at all, `src/main.go` starts from an empty configuration ([`main.go:45`](https://github.com/skea999/feralos/blob/e2ecda95247be3400918f141b6f2593ac4ee7bb0/src/main.go#L45)); the interactive wizard then offers `false` as the default answer for both switches ([`create_values.go:214`](https://github.com/skea999/feralos/blob/e2ecda95247be3400918f141b6f2593ac4ee7bb0/src/utils/createConfig/create_values.go#L214), [`:219`](https://github.com/skea999/feralos/blob/e2ecda95247be3400918f141b6f2593ac4ee7bb0/src/utils/createConfig/create_values.go#L219));
- the full example in `docs/guides/variables.md` lists `enableHardening` ([`variables.md:29`](https://github.com/skea999/feralos/blob/e2ecda95247be3400918f141b6f2593ac4ee7bb0/docs/guides/variables.md#L29)) but neither new key, so a user who copies that example gets both switches off;
- nothing warns about a missing key (no code reports a missing key).

The architecture decision record itself says that a configuration file without the new keys gets `false` and asks to "document the defaults in the template and `variables.md`" ([`ADR-014:80`](https://github.com/skea999/feralos/blob/e2ecda95247be3400918f141b6f2593ac4ee7bb0/docs/adr/ADR-014-security-variables.md#L80)). The template is done; the guide's example is not, and the effect is larger than the record admits: before the split the stack (AppArmor, auditd, AIDE (Advanced Intrusion Detection Environment), fail2ban, Tracee, lynis) was installed on every target (`docs/adr/ADR-012-security-stack.md`).

**Failing case:** an unattended install with a `variables.yaml` written before the split (or copied from the guide's example, or any file that omits the two keys). Result: no `base-security-config`, no `complete-security-config`, so no AppArmor, no auditd, AIDE, fail2ban or Tracee, and no message saying so. The harness checks for these are gated on the same switches, so verification passes too.

**How verified:** by reading the code at e2ecda9 (lines above) and the three documents. I did not run an installation.

**Expected:** the code default matches the documented default. Smallest fix: build the configuration with both switches already true before unmarshalling (`yaml` leaves a key that is absent from the file untouched), in `LoadConfig` and at `main.go:45`; add the two keys to the example in `docs/guides/variables.md`. Optionally print a line when a switch came from the default.
