// Accuracy table of the `routed` runs: one run file per model (bench/box-sweep.sh with STRATEGY=routed).
//   node bench/routed-summary.ts <raw dir> <variant: routed|routed-v3> <models dir>... > table.md
// Needs the release build of evalrun. Plain two_step run files for the paired comparison are read from
// results/gates2/<key>/base.jsonl (Q4_K_M files of four models; the other models have none kept).
import { execFileSync } from "node:child_process";
import { existsSync, readdirSync, statSync } from "node:fs";

const [raw, variant, ...modelDirs] = process.argv.slice(2);
if (!raw || !variant || modelDirs.length === 0) throw new Error("usage: routed-summary.ts <raw dir> <variant> <models dir>...");
const evalrun = "target/release/evalrun";
const plain: Record<string, string> = {
  "Hammer2.1-1.5b": "ham", "granite-4.0-h-1b": "gran", "Qwen3.5-0.8B": "q08", "Qwen3.5-2B": "q2b",
};
const run = (a: string[]) => execFileSync(evalrun, a, { encoding: "utf8" });
const mcnemar = (a: number, b: number) => {
  const n = a + b, k = Math.min(a, b);
  let term = 0.5 ** n, tail = 0;
  for (let i = 0; i <= k; i++) { tail += term; term *= (n - i) / (i + 1); }
  return Math.min(1, 2 * tail);
};
const cell = (t: string, label: string) => {
  const m = t.match(new RegExp(`^  ${label}: ([\\d.]+) \\((\\d+) of (\\d+)\\), interval ([-\\d.]+) to ([-\\d.]+)`, "m"));
  return m ? `${m[2]}/${m[3]} (${(+m[1]).toFixed(3)}; ${m[4]} to ${m[5]})` : "-";
};
const size = (f: string) => {
  for (const d of modelDirs) if (existsSync(`${d}/${f}.gguf`)) return Math.round(statSync(`${d}/${f}.gguf`).size / 1048576);
  return 0;
};
const files = readdirSync(raw).filter((f) => f.endsWith(`-${variant}.jsonl`)).sort();
console.log("| model file | MiB | overall (passes; interval) | act | none | ambiguous | verdicts | vs plain two_step (gained / lost) |\n|---|---|---|---|---|---|---|---|");
for (const f of files) {
  const base = f.slice(0, -`-${variant}.jsonl`.length);
  const rep = run(["report", `${raw}/${f}`]);
  const verdicts = [...rep.matchAll(/^  (pass|invalid|wrong_\w+): (\d+)$/gm)].map((m) => `${m[1]} ${m[2]}`).join(", ");
  const key = Object.keys(plain).find((k) => base.startsWith(k));
  let pair = "none kept";
  if (key) {
    const ref = `results/gates2/${plain[key]}/base.jsonl`;
    // `evalrun pair` refuses runs of two strategies; `gates pairs` pairs the verdicts of the same cases.
    const p = run(["gates", "pairs", ref, `${raw}/${f}`]).match(/^all \| \d+ \| (\d+) \| (\d+) \| (\d+) \| (\d+)/m);
    if (p) pair = `${p[3]} / ${p[4]} (plain ${p[1]}, routed ${p[2]}; p ${mcnemar(+p[3], +p[4]).toFixed(4)})`;
  }
  console.log(`| ${base} | ${size(base)} | ${cell(rep, "overall")} | ${cell(rep, "act")} | ${cell(rep, "none")} | ${cell(rep, "ambiguous")} | ${verdicts} | ${pair} |`);
}
