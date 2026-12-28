//! A control-flow instruction must land where its originating side intended. Recompute skip counts,
//! relocate conflicting labels introduced by the source, and prove each static goto still lands there.
use std::collections::HashSet;

use super::{Instruction, Layouts, Lines, Pair, Result, Side};

type Positions = Vec<Option<usize>>;

impl Side {
    fn label(&self, from: usize) -> Option<usize> {
        let (_, label) = self.info[from].goto?;
        (from + 1..self.info.len()).find(|&index| self.info[index].label == Some(label))
    }

    fn skip(&self, from: usize) -> Result<usize> {
        self.info[from].skip.map(|(_, target)| target).ok_or("Skip_Target")
    }
}

impl Lines {
    pub(super) fn jumps(&self, layouts: Layouts, lines: &[Pair], instrs: &mut [Instruction]) -> Result<()> {
        let mut mine = vec![None; self.mine.info.len()];
        let mut other = vec![None; self.other.info.len()];
        for (at, line) in lines.iter().enumerate() {
            if let Some(index) = line.mine {
                mine[index] = Some(at);
            }
            if let Some(index) = line.other {
                other[index] = Some(at);
            }
        }
        for (at, &pair) in lines.iter().enumerate() {
            if let Some((arg, _)) = self.line(pair).1.skip {
                let target = self.skip_target(pair, &mine, &other, lines)?;
                let count = target.checked_sub(at + 1).ok_or("Skip_Target")?;
                arg.put(layouts, &mut instrs[at], count as i64).ok_or("Skip_Overflow")?;
            }
        }
        let mut destinations: Vec<_> = lines.iter().map(|&line| self.line(line).1.goto.map(|(_, id)| id)).collect();
        // A parameter supplies the destination at runtime. Relabeling cannot update those callers.
        if lines.iter().any(|&pair| self.line(pair).1.dynamic_goto) {
            let mut labels = HashSet::new();
            if lines.iter().filter_map(|&pair| self.line(pair).1.label).any(|id| !labels.insert(id)) {
                return Err("Label_Clash");
            }
        }
        self.relabel(layouts, lines, instrs, &mut destinations);
        for (at, &pair) in lines.iter().enumerate() {
            let Some(label) = destinations[at] else { continue };
            let actual = (at + 1..instrs.len()).find(|&i| instrs[i].bank == 1014 && instrs[i].id == label);
            if actual != self.expected(pair, &mine, &other)? {
                return Err("Label_Clash");
            }
        }
        Ok(())
    }

    /// If a line was removed, the first surviving line after it is the target.
    fn skip_target(&self, pair: Pair, mine: &Positions, other: &Positions, lines: &[Pair]) -> Result<usize> {
        let resolve = |side: &Side, index, positions: &Positions| -> Result<usize> {
            let target = side.skip(index)?;
            Ok(positions.iter().skip(target).flatten().next().copied().unwrap_or(lines.len()))
        };
        let (m, o) = match (pair.mine, pair.other) {
            (Some(m), Some(o)) => (m, o),
            (Some(m), _) => return resolve(&self.mine, m, mine),
            (_, Some(o)) => return resolve(&self.other, o, other),
            _ => return Err("Skip_Target"),
        };
        let left = resolve(&self.mine, m, mine)?;
        let right = resolve(&self.other, o, other)?;
        if left == right {
            return Ok(left);
        }
        let base = self.mine_to_base[m].filter(|&v| self.other_to_base[o] == Some(v)).ok_or("Skip_Target")?;
        let original = self.base.skip(base)?;
        let keeps = |side: &Side, index, to_base: &Positions| -> Result<bool> {
            let target = side.skip(index)?;
            Ok(match to_base.get(target) {
                Some(found) => *found == Some(original),
                None => original >= self.base.info.len(),
            })
        };
        match (keeps(&self.mine, m, &self.mine_to_base)?, keeps(&self.other, o, &self.other_to_base)?) {
            (true, false) => Ok(right),
            (false, true) => Ok(left),
            (false, false) => {
                let (lo, hi) = (left.min(right), left.max(right));
                if lines[lo..hi].iter().all(|line| line.mine.is_none() || line.other.is_none()) {
                    Ok(lo)
                } else {
                    Err("Skip_Target")
                }
            }
            _ => Err("Skip_Target"),
        }
    }

    /// Missing labels on an input side remain missing. A label lost in this merge is an error.
    fn expected(&self, pair: Pair, mine: &Positions, other: &Positions) -> Result<Option<usize>> {
        let landing = |side: &Side, index, positions: &Positions| {
            side.label(index).map(|target| positions[target].ok_or("Label_Clash")).transpose()
        };
        let (m, o) = match (pair.mine, pair.other) {
            (Some(m), Some(o)) => (m, o),
            (Some(m), _) => return landing(&self.mine, m, mine),
            (_, Some(o)) => return landing(&self.other, o, other),
            _ => return Err("Label_Clash"),
        };
        let left = landing(&self.mine, m, mine);
        let right = landing(&self.other, o, other);
        if left == right {
            return left;
        }
        let original = self.base.label(self.mine_to_base[m].ok_or("Label_Clash")?);
        let same_m = self.mine.label(m).and_then(|label| self.mine_to_base[label]) == original;
        let same_o = self.other.label(o).and_then(|label| self.other_to_base[label]) == original;
        match (same_m, same_o) {
            (true, false) => right,
            (false, true) => left,
            _ => Err("Label_Clash"),
        }
    }

    /// Choose the lowest unused label in the game's range, only when every incoming jump targeting
    /// this label is exclusive to the source.
    fn relabel(&self, layouts: Layouts, lines: &[Pair], instrs: &mut [Instruction], targets: &mut [Option<i32>]) {
        let mut mine: HashSet<_> = lines.iter().filter_map(|line| self.mine.info[line.mine?].label).collect();
        for (at, &pair) in lines.iter().enumerate() {
            let (None, Some(index)) = (pair.mine, pair.other) else { continue };
            let Some(label) = self.other.info[index].label.filter(|id| mine.contains(id)) else { continue };
            let gotos: Vec<_> = lines
                .iter()
                .enumerate()
                .filter_map(|(pos, &line)| {
                    let from = line.other?;
                    let (arg, target) = self.line(line).1.goto?;
                    (target == label && self.other.label(from) == Some(index)).then_some((pos, arg))
                })
                .collect();
            if gotos.iter().any(|&(pos, _)| lines[pos].mine.is_some()) {
                continue;
            }
            let used: HashSet<_> = instrs.iter().filter(|instr| instr.bank == 1014).map(|instr| instr.id).collect();
            let Some(free) = (0..=20).find(|id| !used.contains(id)) else { continue };
            if gotos.iter().any(|(_, arg)| arg.kind.from_int(free.into()).is_none()) {
                continue;
            }
            instrs[at].id = free;
            for (pos, arg) in gotos {
                if arg.put(layouts, &mut instrs[pos], free.into()).is_some() {
                    targets[pos] = Some(free);
                }
            }
            mine.insert(free);
        }
    }
}
