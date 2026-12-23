//! Upgrades over several versions: every version of the game between that of the project and the current one is made from the
//! current one, and the project goes through them one by one (`RegulationUpgradeChain.cs`).

use indexmap::IndexSet;
use sb_contract::{Result, TaskContext};
use sb_settings::Localization;

use super::apply::older_version;
use super::diff::RegulationDiff;
use super::loader::{Context, Params};
use super::merge::{merge, Conflict};

/// The versions that a diff is between.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Step {
    pub from: u64,
    pub to: u64,
}

/// Which of the steps lead from one version to another, the first one first. Of two that are the same the first one counts.
/// The error is the version that no step leads to.
pub fn find_chain(steps: &[Step], from: u64, to: u64) -> Result<Vec<usize>, u64> {
    let mut chain = Vec::new();
    let mut current = to;
    while current > from {
        // The shortest one, so that every version in between counts
        let candidates = steps.iter().enumerate().filter(|(_, step)| step.to == current);
        let candidates = candidates.filter(|(_, step)| (from..current).contains(&step.from));
        let (index, step) = candidates.rev().max_by_key(|(_, step)| step.from).ok_or(current)?;
        chain.push(index);
        current = step.from;
    }
    if current != from {
        return Err(current);
    }
    chain.reverse();
    Ok(chain)
}

/// The versions from that of the first diff to the newest, which is the last one.
pub fn all_versions(
    newest: Params,
    chain: &[RegulationDiff],
    context: &Context,
    cx: &TaskContext,
) -> Result<Vec<Params>> {
    let mut versions = vec![newest];
    for (done, diff) in chain.iter().rev().enumerate() {
        cx.progress(done, chain.len())?;
        versions.push(older_version(&versions[done], diff, context)?);
    }
    versions.reverse();
    Ok(versions)
}

/// Brings params through all steps. There is one more version than diffs.
pub fn upgrade(
    params: Params,
    chain: &[RegulationDiff],
    versions: &[Params],
    cx: &TaskContext,
) -> Result<(Params, Vec<Conflict>)> {
    let words = cx.shared().get::<Localization>();
    let mut current = params;
    let mut conflicts = Vec::new();
    for (done, (diff, pair)) in chain.iter().zip(versions.windows(2)).enumerate() {
        cx.progress(done, chain.len())?;
        let [older, newer] = pair else { continue };
        let of_step;
        (current, of_step) = merge(&current, older, newer, diff, &words)?;
        conflicts.extend(of_step);
    }
    Ok((current, conflicts))
}

/// Those of the project's params that don't go through the steps: they couldn't be read, or one of the versions doesn't have
/// them. `names` are all that are in its regulation.
pub fn lost<'a>(names: impl Iterator<Item = &'a str>, params: &Params, versions: &[Params]) -> IndexSet<&'a str> {
    let is_kept = |name: &str| params.contains_key(name) && versions.iter().all(|version| version.contains_key(name));
    names.filter(|name| !is_kept(name)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_chain_takes_the_smallest_steps_and_the_first_of_two() {
        let steps = [(1, 2), (2, 4), (1, 4), (4, 5), (4, 5), (7, 7), (9, 8), (0, 9)];
        let steps = steps.map(|(from, to)| Step { from, to });
        let find = |from, to| find_chain(&steps, from, to);
        assert_eq!(find(1, 5), Ok(vec![0, 1, 3]));
        assert_eq!(find(2, 5), Ok(vec![1, 3]));
        assert_eq!(find(5, 5), Ok(vec![]));
        // No step begins there, or ends there, or goes on from there
        assert_eq!(find(3, 5), Err(4));
        assert_eq!(find(1, 6), Err(6));
        assert_eq!(find(0, 5), Err(1));
        // A file can say that a version leads to itself or back
        assert_eq!(find(3, 7), Err(7));
        assert_eq!(find(3, 8), Err(8));
        assert_eq!(find(6, 5), Err(5));
    }
}
