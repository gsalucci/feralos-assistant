// Rebuild: tsc-rs sync.test.ts --outDir . --module nodenext --target esnext --erasableSyntaxOnly --skipLibCheck --noCheck
// Run: node --test   (no network: gh is injected with canned answers)
import test from "node:test";
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { existsSync, mkdtempSync, readdirSync, readFileSync, writeFileSync, appendFileSync, utimesSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { run, realDeps } from "./sync.js";
const HERE = dirname(fileURLToPath(import.meta.url));
// Invented entries; the structure is the real file's.
const FIXTURE = `# ursine: issues still to be treated

Date: 2026-01-01.
Checked against: upstream \`main\` at commit \`aaaaaaa\` (invented).

## Batch status

State on GitHub, checked 2026-01-01 10:00 (local time). Some invented sentence.

| Batch | Branch and pull request | Entries | State |
|---|---|---|---|
| alpha | \`fix/alpha\`, pull request #1 | 1, 2 | open, checks green, conflicts with \`main\` |
| beta | \`fix/beta\`, pull request #2 | 3 | open, a check still running, can merge |
| secret | \`fix/secret\` (local only) | 33 | local patch, not published |

A paragraph after the table.

## Summary table

| Brief | Title | Group | Severity | Upstream issue | Status |
|---|---|---|---|---|---|
| 33 | Invented secret item | Open, not filed | SECURITY | not filed | pull request #1, open, can merge (checked 2026-01-01 10:00) |
| 1 | Invented first | Open, not filed | wrong result | not filed | pull request #1, open, conflicts with \`main\` (checked 2026-01-01 10:00) |
| 2 | Invented second | Open, not filed | wrong result | not filed | pull request #1, open, conflicts with \`main\` (checked 2026-01-01 10:00) |
| 3 | Invented third | Open, not filed | wrong result | not filed | pull request #2, open, can merge (checked 2026-01-01 10:00) |
| 7 | Invented loose | Open, not filed | documentation | not filed | no pull request yet (added 2026-01-01) |

## 33. Invented secret item

Text.

## 1. Invented first

Text.

# Fixed, with a remainder

## 3. Invented third

Text.
`;
const pr = (number, o = {}) => ({
    number, state: "OPEN", mergedAt: null, mergeable: "CONFLICTING", mergeCommit: null,
    statusCheckRollup: [{ status: "COMPLETED", conclusion: "SUCCESS" }], ...o,
});
const GREEN = [pr(1), pr(2, { mergeable: "MERGEABLE", statusCheckRollup: [{ status: "IN_PROGRESS", conclusion: "" }] })];
const deps = (prs, over = {}) => ({
    gh: (a) => (a[0] === "api" ? JSON.stringify({ sha: "aaaaaaa1111" }) : JSON.stringify(prs)),
    now: () => new Date(2026, 10, 24, 12, 34, 56),
    rename: realDeps().rename, beforeWrite: () => { }, err: () => { }, ...over,
});
const setup = (text = FIXTURE) => {
    const dir = mkdtempSync(join(tmpdir(), "sync-test-"));
    const file = join(dir, "ISSUES.md");
    writeFileSync(file, text);
    return { dir, file, backups: join(dir, "backups") };
};
const WRITE = (f, b) => ["--file", f, "--write", "--backup-dir", b];
test("current file: exit 0, no output", () => {
    const { file } = setup();
    const r = run(["--file", file, "--check"], deps(GREEN));
    assert.deepEqual(r, { code: 0, out: [] });
});
test("a time stamp alone is not a difference", () => {
    const { file } = setup(FIXTURE.replaceAll("2026-01-01 10:00", "2020-05-05 05:05"));
    assert.equal(run(["--file", file, "--check"], deps(GREEN)).code, 0);
});
test("a changed check state gives exactly one difference", () => {
    const { file } = setup();
    const prs = [pr(1, { statusCheckRollup: [{ status: "IN_PROGRESS" }] }), GREEN[1]];
    const r = run(["--file", file, "--check"], deps(prs));
    assert.equal(r.code, 1);
    assert.deepEqual(r.out, ['batch row "alpha": state "open, checks green, conflicts with `main`" -> "open, a check still running, conflicts with `main`"']);
});
test("a failed check wins over a running one", () => {
    const { file } = setup();
    const prs = [pr(1, { statusCheckRollup: [{ status: "IN_PROGRESS" }, { status: "COMPLETED", conclusion: "FAILURE" }] }), GREEN[1]];
    assert.match(run(["--file", file, "--check"], deps(prs)).out[0], /"open, a check failed, conflicts with `main`"/);
});
test("merged: state change plus verify lines, nothing removed", () => {
    const { file, backups } = setup();
    const prs = [pr(1, { state: "MERGED", mergedAt: "2026-11-24T10:00:00Z", mergeCommit: { oid: "abcdef0123456789" } }), GREEN[1]];
    const r = run(WRITE(file, backups), deps(prs));
    assert.equal(r.code, 0);
    assert.ok(r.out.includes('batch row "alpha": state "open, checks green, conflicts with `main`" -> "merged in abcdef0"'));
    assert.ok(r.out.includes("entry 1: its pull request #1 is merged in abcdef0; verify in the code, then remove the entry"));
    assert.ok(r.out.includes("entry 2: its pull request #1 is merged in abcdef0; verify in the code, then remove the entry"));
    const after = readFileSync(file, "utf8");
    const heads = (t) => t.split("\n").filter((l) => l.startsWith("#") || /^\| \d+ \|/.test(l)).map((l) => l.split("|")[1] ?? l);
    assert.deepEqual(heads(after), heads(FIXTURE));
    assert.ok(after.includes("| 1 | Invented first | Open, not filed | wrong result | not filed | pull request #1, merged in abcdef0 (checked 2026-11-24 12:34) |"));
    assert.ok(after.includes("State on GitHub, checked 2026-11-24 12:34 (local time)."));
    assert.equal(readdirSync(backups).length, 1);
    assert.equal(readFileSync(join(backups, readdirSync(backups)[0]), "utf8"), FIXTURE);
});
test("the security row and the row without a pull request never change", () => {
    const { file, backups } = setup();
    const merged = (n) => pr(n, { state: "MERGED", mergedAt: "x", mergeCommit: { oid: "1234567890" } });
    // pull request 33 is merged too: nothing may react to it
    run(WRITE(file, backups), deps([merged(1), merged(2), merged(33)]));
    const after = readFileSync(file, "utf8").split("\n");
    const keep = (t, s) => t.filter((l) => l.includes(s));
    const before = FIXTURE.split("\n");
    for (const s of ["| 33 | Invented secret", "| secret |", "| 7 | Invented loose"])
        assert.deepEqual(keep(after, s), keep(before, s));
});
test("a pull request GitHub does not return is an error, not a guess", () => {
    const { file } = setup();
    assert.equal(run(["--file", file, "--check"], deps([GREEN[0]])).code, 2);
});
test("an unparseable table gives exit 2 and writes nothing", () => {
    for (const bad of [
        FIXTURE.replace("| 1, 2 |", "| 1 | 2 |"),
        FIXTURE.replace("| Batch | Branch and pull request |", "| Group | Branch and pull request |"),
        FIXTURE.replace("|---|---|---|---|\n| alpha", "| alpha"),
        FIXTURE.replace("## Summary table", "## Summary"),
    ]) {
        const { file, backups } = setup(bad);
        const r = run(WRITE(file, backups), deps(GREEN));
        assert.equal(r.code, 2);
        assert.equal(readFileSync(file, "utf8"), bad);
        assert.equal(existsSync(backups), false);
    }
});
test("GitHub not reachable gives exit 2", () => {
    const { file } = setup();
    const r = run(["--file", file, "--check"], deps(GREEN, { gh: () => { throw new Error("no network"); } }));
    assert.equal(r.code, 2);
});
const stale = [pr(1, { statusCheckRollup: [{ status: "IN_PROGRESS" }] }), GREEN[1]];
test("a file modified between read and write is not overwritten", () => {
    const { file, dir, backups } = setup();
    const r = run(WRITE(file, backups), deps(stale, { beforeWrite: () => appendFileSync(file, "someone else\n") }));
    assert.equal(r.code, 2);
    assert.equal(readFileSync(file, "utf8"), FIXTURE + "someone else\n");
    assert.equal(existsSync(backups), false);
    assert.deepEqual(readdirSync(dir), ["ISSUES.md"]);
});
test("same size, new modification time is also refused", () => {
    const { file, backups } = setup();
    const r = run(WRITE(file, backups), deps(stale, { beforeWrite: () => utimesSync(file, new Date(), new Date(Date.now() + 5000)) }));
    assert.equal(r.code, 2);
    assert.equal(readFileSync(file, "utf8"), FIXTURE);
});
test("the write is atomic: a failing rename leaves the file whole and no temporary file", () => {
    const { file, dir, backups } = setup();
    const r = run(WRITE(file, backups), deps(stale, { rename: () => { throw new Error("disk gone"); } }));
    assert.equal(r.code, 2);
    assert.equal(readFileSync(file, "utf8"), FIXTURE);
    assert.deepEqual(readdirSync(dir).sort(), ["ISSUES.md", "backups"]);
});
test("write then check: the file is current", () => {
    const { file, backups } = setup();
    assert.equal(run(WRITE(file, backups), deps(stale)).code, 0);
    assert.deepEqual(run(["--file", file, "--check"], deps(stale)), { code: 0, out: [] });
});
test("sync.js is not older than what sync.ts emits", () => {
    const out = mkdtempSync(join(tmpdir(), "sync-emit-"));
    const tsc = join(process.env.HOME ?? "", ".local/share/pnpm/bin/tsc-rs");
    const r = spawnSync(tsc, [join(HERE, "sync.ts"), "--outDir", out, "--module", "nodenext", "--target", "esnext", "--erasableSyntaxOnly", "--skipLibCheck", "--noCheck"], { encoding: "utf8" });
    assert.equal(r.status, 0, r.stderr + r.stdout);
    assert.equal(readFileSync(join(out, "sync.js"), "utf8"), readFileSync(join(HERE, "sync.js"), "utf8"), "run: tsc-rs sync.ts ... (see header of sync.ts)");
});
