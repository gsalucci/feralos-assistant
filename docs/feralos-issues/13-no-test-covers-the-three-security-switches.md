# No test can fail for the three security switches

Kind: test gap. FeralOS source: branch `develop`, commit e2ecda9.
Status: open at e2ecda9 (2026-11-23), not filed.

The split into `enableBaseSecurity`, `enableCompleteSecurity` and `enableHardening` changed what gets installed, what the harness expects and which services must run, and none of it is guarded by a Go test:

- No `_test.go` file in the repository mentions `EnableBaseSecurity`, `EnableCompleteSecurity` or `EnableHardening` (`git grep` over `*_test.go` at e2ecda9 finds none). The feature gates in `src/chrootPhase/features/basesecurity.go` ([line 21](https://github.com/skea999/feralos/blob/e2ecda95247be3400918f141b6f2593ac4ee7bb0/src/chrootPhase/features/basesecurity.go#L21)) and `completesecurity.go` ([line 26](https://github.com/skea999/feralos/blob/e2ecda95247be3400918f141b6f2593ac4ee7bb0/src/chrootPhase/features/completesecurity.go#L26)) have no test file.
- `TestGoldenExpectedServices` ([`golden_test.go:99`](https://github.com/skea999/feralos/blob/e2ecda95247be3400918f141b6f2593ac4ee7bb0/tests/harness/internal/service/golden_test.go#L99)) calls `dinitExpectedServices` and `openrcExpectedServices` only with configurations in which the switches are zero. The branches that add `auditd`, `fail2ban`, `tracee` and `set-permissions` ([`de_data.go:242`](https://github.com/skea999/feralos/blob/e2ecda95247be3400918f141b6f2593ac4ee7bb0/tests/harness/internal/service/de_data.go#L242), [`:260`](https://github.com/skea999/feralos/blob/e2ecda95247be3400918f141b6f2593ac4ee7bb0/tests/harness/internal/service/de_data.go#L260)) never run in a test, so deleting them breaks nothing. `buildSecurityStackChecks` ([`verify_builders.go:187`](https://github.com/skea999/feralos/blob/e2ecda95247be3400918f141b6f2593ac4ee7bb0/tests/harness/internal/service/verify_builders.go#L187)) has no test either.
- Of the 30 fixtures in `tests/fixtures/variables/`, the combinations of (base, complete, hardening) that occur are: all three on, all three off, hardening only (`btrfs_standard_hardening_only.yaml`) and complete plus hardening (`btrfs_standard_niri_full_test.yaml`). Missing: the documented default (base on, complete on, hardening off), base alone, complete alone, base with hardening.
- No test loads a configuration file without the keys, so the missing-key behaviour in brief 8 is not pinned either way.

**How verified:** by `git grep` and by reading the fixtures and the test file at e2ecda9; I counted the combinations with a shell loop over the fixture files. No test was run.

**Expected:** a table test over the eight combinations for both `*ExpectedServices` functions and for the keys of `buildSecurityStackChecks`; one fixture for the default combination (base on, complete on, hardening off) and one for base alone; and a configuration test for a file that omits the keys (it should pin whichever default the owner chooses in brief 8).
