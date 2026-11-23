// The one table of docs/designs/routed-strategy.md: per model file size, accuracy of strategy
// `routed` (overall and per kind), the gain over the same file's plain two_step result on the 340
// cases, seconds per request, peak memory, disk for the states and the two container limits.
//   node bench/routed-table.ts <raw routed dir> <timing.tsv> <models dir>... > table.md
// Plain figures: results/dev-quant/<file>-on.report.txt (IQ4_XS files) and the passes of
// results/gates2/<key>/base.jsonl (Q4_K_M files of the four models measured there).
import { execFileSync } from "node:child_process";
import { existsSync, readFileSync, statSync } from "node:fs";

const [raw, timingFile, ...modelDirs] = process.argv.slice(2);
if (!raw || !timingFile || modelDirs.length === 0) throw new Error("usage: routed-table.ts <raw dir> <timing.tsv> <models dir>...");
const evalrun = "target/release/evalrun";
const report = (f: string) => execFileSync(evalrun, ["report", f], { encoding: "utf8" });
const passes = (t: string, label: string) => {
  const m = t.match(new RegExp(`^  ${label}: ([\\d.]+) \\((\\d+) of (\\d+)\\)`, "m"));
  return m ? +m[2]! : NaN;
};
const gates2: Record<string, string> = { "Hammer2.1-1.5b": "ham", "granite-4.0-h-1b": "gran", "Qwen3.5-0.8B": "q08", "Qwen3.5-2B": "q2b" };
const timing = readFileSync(timingFile, "utf8").trim().split("\n").map((l) => l.split("\t"));
const med = (v: number[]) => [...v].sort((a, b) => a - b)[Math.floor(v.length / 2)]!;
const MiB = (n: number) => Math.round(n / 1048576);

const all = ["Hammer2.1-1.5b.IQ4_XS", "granite-4.0-h-1b-IQ4_XS", "granite-4.0-1b-IQ4_XS", "Qwen3.5-2B-IQ4_XS", "Qwen3-1.7B-IQ4_XS", "Qwen3.5-0.8B-Q4_K_M", "LFM3-1.7B-Q4_K_M", "xLAM-2-1B-fc-r-Q4_K_M", "functiongemma-270m-it-Q4_K_M", "Qwen3-0.6B-IQ4_XS", "granite-4.0-h-350m-Q4_K_M", "granite-4.0-350m-Q4_K_M", "LFM2.5-350M-Q4_K_M"];
console.log("| model file | MiB | overall | act (140) | none (100) | ambiguous (100) | plain two_step overall | gain | median s per request | peak MiB | state files MiB | 1200m limit | 800m limit |\n|---|---|---|---|---|---|---|---|---|---|---|---|---|");
const rows = all.map((m) => {
  const rep = report(`${raw}/${m}-routed.jsonl`);
  const size = modelDirs.map((d) => `${d}/${m}.gguf`).find(existsSync);
  const k = passes(rep, "overall");
  let plain = NaN;
  const q = `results/dev-quant/${m}-on.report.txt`;
  if (existsSync(q)) plain = passes(readFileSync(q, "utf8"), "overall");
  else {
    const key = Object.keys(gates2).find((p) => m.startsWith(p));
    if (key) plain = passes(report(`results/gates2/${gates2[key]}/base.jsonl`), "overall");
  }
  const u = timing.filter((r) => r[0] === `${m}.gguf` && r[1] === "none");
  const lim = (l: string) => {
    const r = timing.find((x) => x[0] === `${m}.gguf` && x[1] === l);
    if (!r) return "not run";
    if (r[18] === "stalled") return "stalls";
    return r[18] === "yes" ? `survives (${r[13]} MiB, ${(+r[7]!).toFixed(2)} s)` : "dies";
  };
  const speed = u.length ? med(u.map((r) => +r[7]!)).toFixed(2) : "-";
  return { m, k, plain, line: `| ${m} | ${size ? MiB(statSync(size).size) : "-"} | ${k}/340 (${(k / 3.4).toFixed(1)}%) | ${passes(rep, "act")} | ${passes(rep, "none")} | ${passes(rep, "ambiguous")} | ${Number.isNaN(plain) ? "none kept" : plain} | ${Number.isNaN(plain) ? "-" : `+${k - plain}`} | ${speed} | ${u[0]?.[13] ?? "-"} | ${u[0]?.[17] ?? "-"} | ${lim("1200m")} | ${lim("800m")} |` };
});
for (const r of rows.sort((a, b) => b.k - a.k)) console.log(r.line);
