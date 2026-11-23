// Tables of docs/designs/baseline-result.md from the run files of results/final/test.
//   node bench/final-tables.ts <run dir> <cases file> <models dir>
// Prints markdown. Intervals come from `evalrun report` (Wilson); the exact McNemar test is computed here.
import { readFileSync, readdirSync, statSync } from "node:fs";
import { execFileSync } from "node:child_process";

const [dir, casesFile, modelsDir] = process.argv.slice(2);
const evalrun = "target/release/evalrun";

type Rec = { id: string; kind: string; module?: string; verdict: string; step1: { answer: string }; step2?: { answer: string } };
const load = (f: string): Rec[] =>
  readFileSync(f, "utf8").trim().split("\n").slice(1).map((l) => JSON.parse(l));

const cases = new Map<string, any>();
for (const l of readFileSync(casesFile, "utf8").trim().split("\n")) {
  const c = JSON.parse(l);
  cases.set(c.id, c);
}
const isModuleAsk = (id: string) => cases.get(id).expect.some((e: any) => "ask_module" in e);

function exactP(b: number, c: number): number {
  const n = b + c;
  if (n === 0) return 1;
  const k = Math.min(b, c);
  let tail = 0;
  // binomial(n, 0.5) tail with logs for stability
  const lf = (x: number) => { let s = 0; for (let i = 2; i <= x; i++) s += Math.log(i); return s; };
  for (let i = 0; i <= k; i++) tail += Math.exp(lf(n) - lf(i) - lf(n - i) - n * Math.log(2));
  return Math.min(1, 2 * tail);
}

const mib = (m: string) => Math.round(statSync(`${modelsDir}/${m}.gguf`).size / 1048576);
const fmt = (p: number) => (p < 0.0001 ? "< 0.0001" : p.toFixed(4));

const dev: Record<string, string> = {
  "Qwen3-1.7B-IQ4_XS": "248/388 (63.9%), exact final configuration",
  "Qwen3-0.6B-IQ4_XS": "211/388 (54.4%), same rule, threshold 5.0",
  "Hammer2.1-1.5b.IQ4_XS": "206/340 (60.6%), no module ask, threshold 5.0",
  "xLAM-2-1B-fc-r-Q4_K_M": "200/340 (58.8%), older router, no module ask",
  "granite-4.0-h-1b-IQ4_XS": "198/340 (58.2%), older router, no module ask",
  "granite-4.0-1b-IQ4_XS": "193/340 (56.8%), older router, no module ask",
  "Qwen3.5-2B-IQ4_XS": "194/340 (57.1%), older router, no module ask",
  "Qwen3.5-0.8B-Q4_K_M": "173/340 (50.9%), older router, no module ask",
};

const names = Object.keys(dev);
const rep = (strategy: string, m: string) =>
  execFileSync(evalrun, ["report", `${dir}/${m}-${strategy}.jsonl`]).toString();
const line = (txt: string, key: string) => {
  const m = txt.match(new RegExp(`^  ${key}: ([0-9.]+) \\((\\d+) of (\\d+)\\), interval ([0-9.]+) to ([0-9.]+)`, "m"))!;
  return { p: +m[1], k: +m[2], n: +m[3], lo: +m[4], hi: +m[5] };
};
const cell = (x: { k: number; n: number; lo: number; hi: number }) => `${x.k}/${x.n} (${(100 * x.k / x.n).toFixed(1)}%; ${x.lo.toFixed(3)} to ${x.hi.toFixed(3)})`;

console.log("### Main table (strategy `routed`, 596 held-out cases)\n");
console.log("| model | MiB | overall (passes; Wilson 95%) | act (370) | none (100) | ambiguous (126) | of it: module asks (24) | of it: parameter asks (102) | verdicts | development figure |");
console.log("|---|---|---|---|---|---|---|---|---|---|");
const rows: Record<string, Rec[]> = {};
for (const m of names) {
  const f = `${dir}/${m}-routed.jsonl`;
  try { statSync(f); } catch { continue; }
  rows[m] = load(f);
  const t = rep("routed", m);
  const ma = rows[m].filter((r) => r.kind === "ambiguous" && isModuleAsk(r.id));
  const pa = rows[m].filter((r) => r.kind === "ambiguous" && !isModuleAsk(r.id));
  const ok = (a: Rec[]) => a.filter((r) => r.verdict === "pass").length;
  const v: Record<string, number> = {};
  for (const r of rows[m]) v[r.verdict] = (v[r.verdict] ?? 0) + 1;
  const vs = Object.entries(v).sort((a, b) => b[1] - a[1]).map(([k, n]) => `${k} ${n}`).join(", ");
  console.log(`| ${m} | ${mib(m)} | ${cell(line(t, "overall"))} | ${cell(line(t, "act"))} | ${cell(line(t, "none"))} | ${cell(line(t, "ambiguous"))} | ${ok(ma)}/${ma.length} | ${ok(pa)}/${pa.length} | ${vs} | ${dev[m]} |`);
}

const pair = (a: Rec[], b: Rec[]) => {
  const bm = new Map(b.map((r) => [r.id, r]));
  let g = 0, l = 0;
  for (const r of a) {
    const o = bm.get(r.id)!;
    const ap = r.verdict === "pass", bp = o.verdict === "pass";
    if (ap && !bp) g++;
    if (!ap && bp) l++;
  }
  return { g, l, p: exactP(g, l) };
};

console.log("\n### Routed against plain two_step\n");
console.log("| model | two_step passes | routed passes | gained by routed | lost by routed | McNemar exact p | two_step act / none / ambiguous | routed act / none / ambiguous |");
console.log("|---|---|---|---|---|---|---|---|");
for (const m of ["Qwen3-1.7B-IQ4_XS", "Qwen3-0.6B-IQ4_XS"]) {
  const f = `${dir}/${m}-on.jsonl`;
  try { statSync(f); } catch { continue; }
  const plain = load(f);
  const pr = pair(rows[m], plain);
  const k = (a: Rec[], kind: string) => `${a.filter((r) => r.kind === kind && r.verdict === "pass").length}`;
  const kk = (a: Rec[]) => `${k(a, "act")} / ${k(a, "none")} / ${k(a, "ambiguous")}`;
  const n = (a: Rec[]) => a.filter((r) => r.verdict === "pass").length;
  console.log(`| ${m} | ${n(plain)} | ${n(rows[m])} | ${pr.g} | ${pr.l} | ${fmt(pr.p)} | ${kk(plain)} | ${kk(rows[m])} |`);
}

const best = Object.keys(rows).sort((a, b) => rows[b].filter((r) => r.verdict === "pass").length - rows[a].filter((r) => r.verdict === "pass").length)[0];
console.log(`\n### Best model (${best}) against each other model, routed\n`);
console.log("| other model | other passes | best passes | cases the best gains | cases the best loses | McNemar exact p |");
console.log("|---|---|---|---|---|---|");
for (const m of Object.keys(rows)) {
  if (m === best) continue;
  const pr = pair(rows[best], rows[m]);
  console.log(`| ${m} | ${rows[m].filter((r) => r.verdict === "pass").length} | ${rows[best].filter((r) => r.verdict === "pass").length} | ${pr.g} | ${pr.l} | ${fmt(pr.p)} |`);
}

console.log(`\n### Accuracy per module, ${best} (information only)\n`);
console.log("```");
console.log(rep("routed", best).split("\n").filter((l) => /^  [a-z_]+: [0-9.]+ \(/.test(l) && !/^  (overall|act|ambiguous|none|floor)/.test(l)).join("\n"));
console.log("```");

// Error classes of the best model: by (kind, verdict), largest first, five examples each, fixed spread.
const groups = new Map<string, Rec[]>();
for (const r of rows[best]) {
  if (r.verdict === "pass") continue;
  const key = `${r.kind} / ${r.verdict}`;
  groups.set(key, [...(groups.get(key) ?? []), r]);
}
const show = (e: any) => JSON.stringify(e.module ? { module: e.module, ...(e.action ? { action: e.action } : {}), ...(e.ask ? { ask: e.ask } : {}), ...(e.ask_module ? { ask_module: e.ask_module } : {}) } : e);
console.log(`\n### Error classes of ${best}\n`);
for (const [key, rs] of [...groups.entries()].sort((a, b) => b[1].length - a[1].length)) {
  console.log(`\n#### ${key}: ${rs.length} cases\n`);
  const step = Math.max(1, Math.floor(rs.length / 5));
  for (let i = 0, shown = 0; i < rs.length && shown < 5; i += step, shown++) {
    const r = rs[i], c = cases.get(r.id);
    const got = r.step2 && r.step2.answer ? `${r.step1.answer} then ${r.step2.answer}` : r.step1.answer;
    console.log(`- \`${r.id}\`: "${c.request}"; expected ${JSON.stringify(c.expect.map(show)).slice(0, 220)}; got ${got.slice(0, 220)}`);
  }
}
