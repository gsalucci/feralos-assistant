// Rebuild: tsc-rs sync.ts --outDir . --module nodenext --target esnext --erasableSyntaxOnly --skipLibCheck --noCheck
// Keeps the pull request states in ursine's ISSUES.md in step with GitHub (read only, through `gh`).
// Exit codes: 0 file current, 1 file stale, 2 error (GitHub, structure, file changed during the run).
import { execFileSync } from "node:child_process";
import { copyFileSync, mkdirSync, readFileSync, renameSync, statSync, unlinkSync, writeFileSync } from "node:fs";
import { basename, dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const REPO = "skea999/ursine";
const BATCH_HEADER = ["Batch", "Branch and pull request", "Entries", "State"];
const SUMMARY_HEADER = ["Brief", "Title", "Group", "Severity", "Upstream issue", "Status"];
const SECURITY_BRIEF = "33";

export class SyncError extends Error {}

type Pr = {
  number: number;
  state: string;
  mergedAt?: string | null;
  mergeable?: string;
  mergeCommit?: { oid?: string } | null;
  statusCheckRollup?: Array<Record<string, string | null>> | null;
};

export type Deps = {
  gh: (args: string[]) => string;
  now: () => Date;
  rename: (from: string, to: string) => void;
  beforeWrite: () => void; // test hook: runs between the read and the guard check
  err: (line: string) => void;
};

export const realDeps = (): Deps => ({
  gh: (args) => execFileSync("gh", args, { encoding: "utf8", maxBuffer: 64 << 20 }),
  now: () => new Date(),
  rename: renameSync,
  beforeWrite: () => {},
  err: (line) => process.stderr.write(line + "\n"),
});

const pad = (n: number) => String(n).padStart(2, "0");
export const stamp = (d: Date) =>
  `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${pad(d.getHours())}:${pad(d.getMinutes())}`;

function checks(pr: Pr): string {
  // shortcut: an open pull request with no checks at all reads "checks green"; change if the owner wants a fourth word.
  let running = false;
  for (const c of pr.statusCheckRollup ?? []) {
    const concl = c.conclusion ?? "";
    const st = c.state ?? "";
    if (["FAILURE", "TIMED_OUT", "CANCELLED", "ACTION_REQUIRED", "STARTUP_FAILURE"].includes(concl) || ["FAILURE", "ERROR"].includes(st))
      return "a check failed";
    if ((c.status && c.status !== "COMPLETED") || ["PENDING", "EXPECTED"].includes(st)) running = true;
  }
  return running ? "a check still running" : "checks green";
}

function merge(pr: Pr): string {
  if (pr.mergeable === "CONFLICTING") return "conflicts with `main`";
  if (pr.mergeable === "MERGEABLE") return "can merge";
  return "mergeability not yet known";
}

const isMerged = (pr: Pr) => pr.state === "MERGED" || !!pr.mergedAt;
const sha = (pr: Pr) => (pr.mergeCommit?.oid ?? "").slice(0, 7) || "unknown commit";

export const batchState = (pr: Pr) =>
  isMerged(pr) ? `merged in ${sha(pr)}` : pr.state === "CLOSED" ? "closed without merging" : `open, ${checks(pr)}, ${merge(pr)}`;

export const summaryState = (pr: Pr) =>
  isMerged(pr) ? `merged in ${sha(pr)}` : pr.state === "CLOSED" ? "closed without merging" : `open, ${merge(pr)}`;

type Table = { first: number; rows: { line: number; cells: string[] }[] };

function parseTable(lines: string[], section: string, header: string[]): Table {
  const start = lines.findIndex((l) => l === section);
  if (start < 0) throw new SyncError(`section "${section}" not found`);
  const next = lines.findIndex((l, i) => i > start && l.startsWith("## "));
  const end = next < 0 ? lines.length : next;
  const h = lines.findIndex((l, i) => i > start && i < end && l.startsWith("|"));
  const split = (l: string) => l.trim().replace(/^\||\|$/g, "").split("|");
  if (h < 0 || split(lines[h]).map((c) => c.trim()).join("|") !== header.join("|"))
    throw new SyncError(`table header under "${section}" not recognised (expected ${header.join(" | ")})`);
  if (!/^\|[\s:|-]+\|$/.test((lines[h + 1] ?? "").trim())) throw new SyncError(`table under "${section}" has no separator line`);
  const rows: Table["rows"] = [];
  for (let i = h + 2; i < end && lines[i].startsWith("|"); i++) {
    const cells = split(lines[i]);
    if (cells.length !== header.length)
      throw new SyncError(`line ${i + 1}: ${cells.length} cells, expected ${header.length}; the table cannot be parsed`);
    rows.push({ line: i, cells });
  }
  if (rows.length === 0) throw new SyncError(`table under "${section}" has no rows`);
  return { first: h, rows };
}

const setCell = (lines: string[], row: { line: number; cells: string[] }, idx: number, text: string) => {
  const raw = row.cells[idx];
  row.cells[idx] = raw.replace(raw.trim(), text);
  lines[row.line] = "|" + row.cells.join("|") + "|";
};

export type Plan = { text: string; diffs: string[]; verify: string[] };

export function plan(text: string, prs: Pr[], now: Date): Plan {
  const lines = text.split("\n");
  const byNumber = new Map(prs.map((p) => [p.number, p]));
  const batch = parseTable(lines, "## Batch status", BATCH_HEADER);
  const summary = parseTable(lines, "## Summary table", SUMMARY_HEADER);
  const stampLine = lines.findIndex((l) => /^State on GitHub, checked \d{4}-\d\d-\d\d \d\d:\d\d/.test(l));
  if (stampLine < 0) throw new SyncError('the "State on GitHub, checked ..." sentence was not found');

  const find = (n: number) => {
    const pr = byNumber.get(n);
    if (!pr) throw new SyncError(`pull request #${n} is named in the file but GitHub did not return it`);
    return pr;
  };
  const diffs: string[] = [];
  const edits: Array<() => void> = [];
  const verify: string[] = [];
  const merged = new Set<number>();

  for (const row of batch.rows) {
    const m = /pull request #(\d+)/.exec(row.cells[1]);
    if (!m) continue; // the row without a pull request is never changed
    const pr = find(Number(m[1]));
    if (isMerged(pr)) merged.add(pr.number);
    const old = row.cells[3].trim();
    const next = batchState(pr);
    if (old !== next) {
      diffs.push(`batch row "${row.cells[0].trim()}": state "${old}" -> "${next}"`);
      edits.push(() => setCell(lines, row, 3, next));
    }
  }

  const summaryHits: Array<{ row: Table["rows"][number]; next: string }> = [];
  for (const row of summary.rows) {
    const brief = row.cells[0].trim();
    const old = row.cells[5].trim();
    const m = /^pull request #(\d+), (.*?)(?: \(checked \d{4}-\d\d-\d\d \d\d:\d\d\))?$/.exec(old);
    if (brief === SECURITY_BRIEF || !m) continue; // the security row and rows without a pull request are never changed
    const pr = find(Number(m[1]));
    const next = `pull request #${pr.number}, ${summaryState(pr)}`;
    summaryHits.push({ row, next });
    if (m[2] !== summaryState(pr)) {
      diffs.push(`summary row ${brief}: status "pull request #${pr.number}, ${m[2]}" -> "${next}"`);
    }
    if (isMerged(pr)) verify.push(`entry ${brief}: its pull request #${pr.number} is merged in ${sha(pr)}; verify in the code, then remove the entry`);
  }

  if (diffs.length > 0) {
    const ts = stamp(now);
    for (const e of edits) e();
    for (const { row, next } of summaryHits) setCell(lines, row, 5, `${next} (checked ${ts})`);
    lines[stampLine] = lines[stampLine].replace(/^(State on GitHub, checked )\d{4}-\d\d-\d\d \d\d:\d\d/, `$1${ts}`);
  }
  return { text: lines.join("\n"), diffs, verify };
}

type Args = { file: string; mode: "check" | "write"; backupDir?: string };

function parseArgs(argv: string[]): Args {
  let file: string | undefined, backupDir: string | undefined, check = false, write = false;
  for (let i = 0; i < argv.length; i++) {
    if (argv[i] === "--file") file = argv[++i];
    else if (argv[i] === "--backup-dir") backupDir = argv[++i];
    else if (argv[i] === "--check") check = true;
    else if (argv[i] === "--write") write = true;
    else throw new SyncError(`unknown argument ${argv[i]}`);
  }
  if (!file || check === write) throw new SyncError("usage: sync.js --file <path> (--check | --write --backup-dir <dir>)");
  if (write && !backupDir) throw new SyncError("--write needs --backup-dir");
  return { file, mode: check ? "check" : "write", backupDir };
}

export function run(argv: string[], deps: Deps): { code: number; out: string[] } {
  const out: string[] = [];
  try {
    const args = parseArgs(argv);
    const before = statSync(args.file);
    const text = readFileSync(args.file, "utf8");
    let prs: Pr[];
    try {
      prs = JSON.parse(
        deps.gh(["pr", "list", "--repo", REPO, "--state", "all", "--limit", "50", "--json",
          "number,state,mergedAt,mergeable,headRefName,mergeCommit,statusCheckRollup"]),
      );
      const head: string = JSON.parse(deps.gh(["api", `repos/${REPO}/commits/main`])).sha ?? "";
      const said = /upstream `main` at commit `([0-9a-f]+)`/.exec(text)?.[1];
      if (said && head && !head.startsWith(said)) deps.err(`note: upstream main is now ${head.slice(0, 7)}, the file says ${said} (not changed by this tool)`);
    } catch (e) {
      throw new SyncError(`GitHub not reachable or answer not understood: ${(e as Error).message}`);
    }
    const p = plan(text, prs, deps.now());
    out.push(...p.diffs, ...p.verify);
    if (p.diffs.length === 0) return { code: 0, out };
    if (args.mode === "check") return { code: 1, out };

    deps.beforeWrite();
    const guard = () => {
      const now = statSync(args.file);
      if (now.size !== before.size || now.mtimeMs !== before.mtimeMs)
        throw new SyncError(`${args.file} changed since it was read (another writer?); nothing written`);
    };
    guard();
    mkdirSync(args.backupDir!, { recursive: true });
    const d = deps.now();
    const ts = `${d.getFullYear()}${pad(d.getMonth() + 1)}${pad(d.getDate())}-${pad(d.getHours())}${pad(d.getMinutes())}${pad(d.getSeconds())}`;
    copyFileSync(args.file, join(args.backupDir!, `ISSUES-${ts}.md`));
    const tmp = join(dirname(args.file), `.${basename(args.file)}.sync-${process.pid}.tmp`);
    try {
      writeFileSync(tmp, p.text, { mode: statSync(args.file).mode & 0o777 });
      guard();
      deps.rename(tmp, args.file);
    } catch (e) {
      try { unlinkSync(tmp); } catch {}
      throw e;
    }
    return { code: 0, out };
  } catch (e) {
    out.push(`error: ${(e as Error).message}`);
    return { code: 2, out };
  }
}

if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) {
  const r = run(process.argv.slice(2), realDeps());
  for (const l of r.out) process.stdout.write(l + "\n");
  process.exit(r.code);
}
