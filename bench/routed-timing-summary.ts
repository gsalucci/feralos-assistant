// Table of bench/routed-timing.sh results: one line per model with the unlimited figures (three
// repeats: median of the medians, spread, worst, load before the runs) and the two container limits.
//   node bench/routed-timing-summary.ts results/raw/timing/timing.tsv > timing.md
import { readFileSync } from "node:fs";

const rows = readFileSync(process.argv[2]!, "utf8").trim().split("\n").map((l) => l.split("\t"));
const by = new Map<string, string[][]>();
for (const r of rows) {
  const k = `${r[0]}\t${r[1]}`;
  by.set(k, [...(by.get(k) ?? []), r]);
}
const num = (x: string) => (x === "-" ? NaN : +x);
const med = (v: number[]) => [...v].sort((a, b) => a - b)[Math.floor(v.length / 2)]!;
const models = [...new Set(rows.map((r) => r[0]!))];
console.log("| model file | median s per request (3 repeats; spread) | worst s | prompt tok/s | generation tok/s | peak MiB | first request s | load to ready s | prepare-slots s | state MiB | load before / after (one minute) | quiet | 1200m limit | 800m limit |");
console.log("|---|---|---|---|---|---|---|---|---|---|---|---|---|---|");
const limit = (m: string, l: string) => {
  const r = by.get(`${m}\t${l}`)?.[0];
  if (!r) return "not run";
  if (r[18] === "stalled") return "alive at the limit but no result after 15 minutes (swapless thrashing); stopped";
  if (r[18] !== "yes") return "died";
  return `survives, peak ${r[13]} MiB, median ${(+r[7]!).toFixed(2)} s, worst ${(+r[8]!).toFixed(2)} s`;
};
for (const m of models) {
  const u = by.get(`${m}\tnone`) ?? [];
  if (u.length === 0 || u[0]![18] !== "yes") { console.log(`| ${m} | failed | | | | | | | | | | | ${limit(m, "1200m")} | ${limit(m, "800m")} |`); continue; }
  const meds = u.map((r) => num(r[7]!));
  const f = (i: number) => med(u.map((r) => num(r[i]!)));
  const loads = u.flatMap((r) => [num(r[3]!), num(r[4]!)]);
  console.log(`| ${m} | ${med(meds).toFixed(2)} (${Math.min(...meds).toFixed(2)} to ${Math.max(...meds).toFixed(2)}) | ${Math.max(...u.map((r) => num(r[8]!))).toFixed(2)} | ${f(9)} | ${f(10)} | ${u[0]![13]} | ${(+u[0]![14]!).toFixed(2)} | ${(+u[0]![15]!).toFixed(1)} | ${(+u[0]![16]!).toFixed(0)} | ${u[0]![17]} | ${Math.min(...u.map((r) => num(r[3]!))).toFixed(2)} to ${Math.max(...u.map((r) => num(r[3]!))).toFixed(2)} / up to ${Math.max(...loads).toFixed(2)} | ${[...new Set(u.map((r) => r[19]))].join(",")} | ${limit(m, "1200m")} | ${limit(m, "800m")} |`);
}
