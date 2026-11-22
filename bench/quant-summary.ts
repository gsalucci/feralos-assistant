// Summary of a quantization sweep: bench/box-sweep.sh runs in <raw dir> (one run file per model
// and level), written as Markdown with per-model tables, paired comparisons against the model's own
// Q8_0 and one combined table. Needs the release build of evalrun.
//   node bench/quant-summary.ts <raw dir> <models dir> <report out dir> > summary-body.md
// Run files: <raw dir>/<model file base>-on.jsonl. Report texts are written to <report out dir>.
import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, statSync, writeFileSync } from "node:fs";

const [raw, modelsDir, reportDir] = process.argv.slice(2);
if (!raw || !modelsDir || !reportDir) throw new Error("usage: quant-summary.ts <raw dir> <models dir> <report dir>");
const evalrun = `${process.env.CARGO_TARGET_DIR ?? "target"}/release/evalrun`;
mkdirSync(reportDir, { recursive: true });

// [display name, file prefix including its separator]; granite files are named <prefix><level>.gguf.
const models: [string, string][] = [
  ["Qwen3.5-2B", "Qwen3.5-2B-"],
  ["Qwen3-1.7B", "Qwen3-1.7B-"],
  ["Granite 4.0-1B", "granite-4.0-1b-"],
  ["Granite 4.0-H-1B", "granite-4.0-h-1b-"],
  ["Hammer 2.1 1.5B", "Hammer2.1-1.5b."],
];
// Level label as in the file name, with the bit width it stands for; listed from the most bits down.
const levels = ["Q8_0", "Q6_K", "Q5_K_M", "Q4_K_M", "IQ4_XS", "Q3_K_M", "UD-IQ2_M", "Q2_K"];

const run = (args: string[]) => execFileSync(evalrun, args, { encoding: "utf8" });
const mcnemar = (a: number, b: number) => {
  const n = a + b, k = Math.min(a, b);
  let term = 0.5 ** n, tail = 0;
  for (let i = 0; i <= k; i++) { tail += term; term *= (n - i) / (i + 1); }
  return Math.min(1, 2 * tail);
};
// Smallest net difference (gained minus lost) that shows (p < 0.05) when `d` cases differ at all.
const needed = (d: number) => {
  for (let net = d % 2; net <= d; net += 2) if (mcnemar((d + net) / 2, (d - net) / 2) < 0.05) return net;
  return null;
};
const cell = (t: string, label: string) => {
  const m = t.match(new RegExp(`^  ${label}: ([\\d.]+) \\((\\d+) of (\\d+)\\), interval ([-\\d.]+) to ([-\\d.]+)`, "m"));
  return m ? { acc: m[1], k: +m[2], n: +m[3], lo: m[4], hi: m[5] } : null;
};
const fmt = (c: ReturnType<typeof cell>) => (c ? `${c.acc} (${c.k}/${c.n})` : "");
const verdicts = (t: string) => {
  const block = t.split("verdicts (summed over the runs)\n")[1]?.split("cases whose")[0] ?? "";
  return [...block.matchAll(/^  (\w+): (\d+)/gm)].map((m) => `${m[1]} ${m[2]}`).join(", ");
};
// A request that failed or timed out leaves an empty answer; counted on both steps.
const emptyAnswers = (file: string) => {
  let n = 0;
  for (const line of readFileSync(file, "utf8").split("\n").slice(1)) {
    if (!line.trim()) continue;
    const r = JSON.parse(line);
    if (r.step1.answer === "" || (r.step2 && r.step2.answer === "")) n++;
  }
  return n;
};

const out: string[] = [];
const combined: string[] = [];
for (const [name, prefix] of models) {
  const rows: { level: string; base: string; mib: number; text: string }[] = [];
  for (const level of levels) {
    const base = `${prefix}${level}`;
    const file = `${raw}/${base}-on.jsonl`;
    if (!existsSync(file)) continue;
    const text = run(["report", file]);
    writeFileSync(`${reportDir}/${base}-on.report.txt`, text);
    const gguf = `${modelsDir}/${base}.gguf`;
    const mib = existsSync(gguf) ? Math.round(statSync(gguf).size / 1048576) : NaN;
    rows.push({ level, base, mib, text });
  }
  if (!rows.length) continue;
  out.push(`## ${name}\n`);
  out.push("| level | size MiB | overall | interval | act | none | ambiguous | verdicts | empty answers |");
  out.push("|---|---|---|---|---|---|---|---|---|");
  for (const r of rows) {
    const o = cell(r.text, "overall");
    out.push(`| ${r.level} | ${r.mib} | ${fmt(o)} | ${o?.lo} to ${o?.hi} | ${fmt(cell(r.text, "act"))} | ${fmt(cell(r.text, "none"))} | ${fmt(cell(r.text, "ambiguous"))} | ${verdicts(r.text)} | ${emptyAnswers(`${raw}/${r.base}-on.jsonl`)} |`);
    combined.push(`| ${name} | ${r.level} | ${r.mib} | ${fmt(o)} | ${fmt(cell(r.text, "act"))} | ${fmt(cell(r.text, "none"))} | ${fmt(cell(r.text, "ambiguous"))} |`);
  }
  const ref = rows.find((r) => r.level === "Q8_0");
  if (!ref) { out.push("\nNo Q8_0 run: no paired comparison.\n"); continue; }
  out.push(`\nPaired against this model's own Q8_0 on the same ${cell(ref.text, "overall")?.n} cases (gained: the level passes and Q8_0 fails; lost: the reverse; McNemar's exact p over the differing cases; "shows at" is the net difference in cases that the number of differing cases would need for p below 0.05).\n`);
  out.push("| level | gained | lost | net | differing | p | shows at |");
  out.push("|---|---|---|---|---|---|---|");
  const safe: { level: string; mib: number }[] = [];
  for (const r of rows) {
    if (r === ref) continue;
    const m = run(["pair", `${raw}/${ref.base}-on.jsonl`, `${raw}/${r.base}-on.jsonl`]).match(/gained (\d+) lost (\d+) .* p ([\d.]+)/);
    if (!m) throw new Error(`bad pair output for ${r.base}`);
    const [gained, lost, p] = [+m[1], +m[2], +m[3]];
    const d = gained + lost, n = needed(d);
    if (p >= 0.05) safe.push({ level: r.level, mib: r.mib });
    out.push(`| ${r.level} | ${gained} | ${lost} | ${gained - lost} | ${d} | ${p.toFixed(4)} | ${n === null ? "never" : `${n} cases`} |`);
  }
  safe.sort((a, b) => a.mib - b.mib);
  out.push(`\nSmallest file whose difference from Q8_0 is not distinguishable (p >= 0.05): ${safe[0] ? `${safe[0].level} (${safe[0].mib} MiB)` : "none"}.\n`);
}
console.log("## Combined\n");
console.log("| model | level | size MiB | overall | act | none | ambiguous |");
console.log("|---|---|---|---|---|---|---|");
console.log(combined.join("\n") + "\n");
console.log(out.join("\n"));
