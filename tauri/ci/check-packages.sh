#!/bin/sh
# Checks docs/packages.tsv: every package once, known dependencies, no cycles, nothing waiting for a later wave, and only
# crates to the left in docs/crates.txt. Prints the longest chain and the packages most others wait for.
cd "$(dirname "$0")/../docs" || exit 1
awk '
function fail(text) { print "error: " text; errors++ }
function wave(w) { return w == "0b" ? 0.5 : w + 0 }
function visit(p,    n, list, i, best, d) {          # length of the longest chain that ends in p
  if (state[p] == 2) return depth[p]
  if (state[p] == 1) { fail("cycle through " p); return 0 }
  state[p] = 1; n = split(needs[p], list, " "); best = 0
  for (i = 1; i <= n; i++) if (list[i] in crate) { d = visit(list[i]); if (d > best) { best = d; from[p] = list[i] } }
  state[p] = 2; return depth[p] = best + 1
}
function mark(p, root,    n, list, i) {              # counts root for everything it waits for, directly or not
  n = split(needs[p], list, " ")
  for (i = 1; i <= n; i++) if (!((list[i], root) in seen)) { seen[list[i], root]; waiting[list[i]]++; mark(list[i], root) }
}
FNR == NR { for (i = 1; i <= NF; i++) place[$i] = ++count; next }
FNR == 1 { FS = "\t"; next }
{ split($0, f, "\t"); p = f[1]
  if (p in crate) fail(p " is listed twice")
  crate[p] = f[2]; when[p] = f[3]; needs[p] = f[4]; order[++total] = p
  if (f[2] != "ui" && !(f[2] in place)) fail(p ": unknown crate " f[2]) }
END {
  for (k = 1; k <= total; k++) { p = order[k]; n = split(needs[p], list, " ")
    for (i = 1; i <= n; i++) { d = list[i]
      if (!(d in crate)) { fail(p " needs unknown " d); continue }
      if (wave(when[d]) > wave(when[p])) fail(p " (wave " when[p] ") needs " d " (wave " when[d] ")")
      if (crate[p] != "ui" && crate[d] != "ui" && place[crate[d]] > place[crate[p]])
        fail(p " (" crate[p] ") needs " d " (" crate[d] ")") }
    if (visit(p) > longest) { longest = depth[p]; last = p }
    mark(p, p) }
  print total " packages, longest chain " longest ":"
  for (p = last; p != ""; p = from[p]) chain = p (chain ? " > " chain : "")
  print chain
  for (k = 1; k <= total; k++) if (waiting[order[k]] >= 40) print waiting[order[k]], order[k] | "sort -rn"
  close("sort -rn")
  exit errors > 0
}' crates.txt packages.tsv
