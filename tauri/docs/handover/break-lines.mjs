import { readFileSync, writeFileSync, appendFileSync } from "node:fs";
import { spawnSync } from "node:child_process";
// Breaks the lines of sb-gameread's readers one after another and writes down each change that no test notices.
// Run it in the tauri folder of a worktree of its own, as it rewrites the sources while it runs:
//   GROUP=hkx node break-lines.mjs <log file> havok/hkx/walk.rs havok/hkx/packfile.rs havok/hkx/tagfile.rs havok/hkx/mod.rs
// GROUP is the group in tests/readers.rs whose cases are compared. Without it nothing is compared. If you stop the
// script, take the file that it was at back from git.
if (!process.env.GROUP) throw new Error("Set GROUP, or nothing is compared");
const [root, log] = [process.cwd(), process.argv[2]];
const files = process.argv.slice(3).map((f) => `${root}/crates/sb-gameread/src/${f}`);
const rules = [
  [/ < (?=[^ ])/g, " <= "], [/ <= /g, " < "], [/ > (?=[^ ])/g, " >= "], [/ >= /g, " > "], [/ == /g, " != "], [/ != /g, " == "],
  [/ && /g, " || "], [/ \|\| /g, " && "], [/ \+ (?=[^ ])/g, " - "], [/\bif !/g, "if "], [/\.wrong\(/g, ".notice("], [/\.fatal\(/g, ".wrong("], [/\.notice\(/g, ".wrong("],
  [/\b0x([0-9A-F]+)\b/g, (m, h) => `0x${(parseInt(h, 16) + 4).toString(16).toUpperCase()}`], [/(?<=[ (\[.])(\d+)(?=[,;) .\]])/g, (m) => String(Number(m) + 1)],
  [/return Ok\((true|false)\)/g, (m, b) => `return Ok(${b === "true" ? "false" : "true"})`], [/\bcontinue;/g, "{}"], [/\bcontinue\b(?= [}])/g, "()"], [/\bbreak;/g, "{}"],
  [/(?<=^\s*)return (Ok\(\(\)\)|Ok\(None\)|Ok\(patched\)|Ok\(Vec::new\(\)\));/g, "if false { return $1; }"],
  [/self\.effort\.spend\(/g, "Effort::default().spend("], [/(?<!self\.)\beffort\.spend\(/g, "Effort::default().spend("],
  [/&= /g, "|= "], [/\.max\(/g, ".min("], [/\.min\(/g, ".max("], [/ \* /g, " + "], [/ % /g, " / "],
];
let done = 0, killed = 0;
for (const file of files) {
  const original = readFileSync(file, "utf8");
  const lines = original.split("\n");
  let end = lines.findIndex((l) => l.startsWith("#[cfg(test)]"));
  if (end < 0) end = lines.length;
  for (let i = 0; i < end; i++) {
    const code = lines[i].replace(/\/\/.*$/, "");
    if (!code.trim() || /^\s*(use|\/\/|#\[|pub mod|mod )/.test(lines[i]) || /^\s*"/.test(lines[i])) continue;
    for (const [find, put] of rules) {
      const hits = [...code.matchAll(find)].filter((m) => (code.slice(0, m.index).match(/(?<!\\)"/g) ?? []).length % 2 === 0);
      for (const hit of hits) {
        const text = typeof put === "string" ? put.replace("$1", hit[1] ?? "") : put(...hit);
        const changed = code.slice(0, hit.index) + text + code.slice(hit.index + hit[0].length);
        writeFileSync(file, [...lines.slice(0, i), changed, ...lines.slice(i + 1)].join("\n"));
        const run = spawnSync("timeout", ["60", "cargo", "test", "-p", "sb-gameread", "--locked", "--test", "readers"], {
          cwd: root, env: process.env, encoding: "utf8", maxBuffer: 1 << 28 });
        done++; if (done % 50 === 0) appendFileSync(log, `at ${done} ${file.slice(-12)}:${i + 1}\n`);
        const said = run.stdout + run.stderr;
        const what = run.status === 0 ? "SURVIVED" : /could not compile|error\[/.test(said) ? "nocompile" : run.status === 124 ? "timeout" : "killed";
        if (what === "killed") killed++;
        if (what === "SURVIVED" || what === "timeout") appendFileSync(log, `${what} ${file.slice(root.length + 28)}:${i + 1}: ${lines[i].trim()}  =>  ${changed.trim()}\n`);
      }
    }
  }
  writeFileSync(file, original);
}
appendFileSync(log, `done: ${done} changes, ${killed} noticed\n`);
