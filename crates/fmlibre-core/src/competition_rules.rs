//! A competition's match rules: how many substitutes a team names and uses, in how many stoppages (see
//! `docs/recon/fm27-competition-rules.md`).
//!
//! A competition does not keep these numbers. A league's settings name a rule set by a byte, which its Rules screen
//! follows, and leagues with the same rules share one (the Premier League's, the Championship's and the Bundesliga's,
//! 9 named; League One's and League Two's, 7). Each fixture copies the rule set when it is scheduled, and the match's
//! squad selection follows the fixture's copy. So the editor gives a competition another's rules by writing that
//! competition's rule set into its league settings and into every fixture of it. Where a cup keeps its own rule set is
//! not known: a cup's rules change only in the fixtures it has already, and the rounds it schedules after a draw take
//! its own again. A new season's stages and fixtures most likely take the database's again too.
//!
//! The settings and the fixtures are found by their class, in one pass over the game's memory (see `prize_money.rs`).
//! A change is written over the bytes it found and read back, and its undo puts those back the same way.

use std::collections::{BTreeMap, HashMap};
use std::fmt;

use fmlibre_mem::is_user_pointer;
use serde::Serialize;

use crate::prize_money::Competition;
use crate::profile::{CompetitionLayout, CompetitionRulesLayout, PrizeMoneyLayout};
use crate::rtti;
use crate::session::Session;
use crate::transfer::{MoveError, Patch, Patches};

/// The most a league's settings hold where they name no rule set (0 or 1, in stages not in use).
const UNSET: u8 = 1;

/// What a competition's rules are, as its league settings and its fixtures name them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CompetitionRules {
    pub competition: Competition,
    /// The rule set its league settings name, the stages being played and those not started yet; the one most of
    /// them name when they differ. None for a cup, or a competition with no league stage.
    pub rule_set: Option<u8>,
    /// How many league settings name a rule set.
    pub settings: usize,
    /// Its fixtures by the rule set each was scheduled with, the commonest first.
    pub fixtures: Vec<RuleSetCount>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleSetCount {
    pub rule_set: u8,
    pub count: usize,
}

impl CompetitionRules {
    /// The rule set it plays by: its league settings', else the one most of its fixtures have.
    pub fn current(&self) -> Option<u8> {
        self.rule_set.or_else(|| self.fixtures.first().map(|count| count.rule_set))
    }
}

/// A competition given another rule set, or to be: the bytes written, which the undo writes back.
#[derive(Debug, Clone)]
pub struct RulesChange {
    pub competition: Competition,
    pub to: u8,
    /// How many league settings and fixtures it changes.
    pub settings: usize,
    pub fixtures: usize,
    patches: Vec<Patch>,
}

#[derive(Debug)]
pub enum RulesError {
    /// The layout does not place competitions' rules.
    NotInLayout,
    /// The game names no class of this name: another build may call it otherwise.
    NoClass {
        class: String,
    },
    /// No competition with this UID has league settings or fixtures.
    NoCompetition {
        uid: u32,
    },
    /// No competition plays by this rule set: the editor only gives one a rule set the game uses.
    UnknownRuleSet {
        rule_set: u8,
    },
    /// The competition plays by that rule set already, in its settings and every fixture.
    Nothing,
    /// A write did not land, or memory no longer holds what was read: the game has moved on.
    Write(MoveError),
    Memory(fmlibre_mem::Error),
}

impl fmt::Display for RulesError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RulesError::NotInLayout => f.write_str("the layout does not place competitions' rules"),
            RulesError::NoClass { class } => write!(f, "the game names no class {class}"),
            RulesError::NoCompetition { uid } => write!(f, "no competition with UID {uid} has settings or fixtures"),
            RulesError::UnknownRuleSet { rule_set } => write!(f, "no competition plays by rule set {rule_set:#04x}"),
            RulesError::Nothing => f.write_str("the competition plays by those rules already"),
            RulesError::Write(err) => err.fmt(f),
            RulesError::Memory(err) => err.fmt(f),
        }
    }
}

impl std::error::Error for RulesError {}

impl From<fmlibre_mem::Error> for RulesError {
    fn from(err: fmlibre_mem::Error) -> Self {
        RulesError::Memory(err)
    }
}

impl From<MoveError> for RulesError {
    fn from(err: MoveError) -> Self {
        RulesError::Write(err)
    }
}

/// Where each competition names its rule set: its league settings' bytes and its fixtures' bytes, by address.
#[derive(Default)]
struct Found {
    competition: Option<Competition>,
    settings: Vec<(u64, u8)>,
    fixtures: Vec<(u64, u8)>,
}

impl Session {
    /// Every competition with league settings or fixtures, and the rule sets they name. One pass over the game's
    /// memory, which takes a few seconds.
    pub fn competition_rules(&self) -> Result<Vec<CompetitionRules>, RulesError> {
        let mut rules: Vec<CompetitionRules> = self
            .find_rules()?
            .into_values()
            .filter_map(|found| {
                let competition = found.competition?;
                let mut fixtures: BTreeMap<u8, usize> = BTreeMap::new();
                for &(_, rule_set) in &found.fixtures {
                    *fixtures.entry(rule_set).or_default() += 1;
                }
                let mut fixtures: Vec<RuleSetCount> =
                    fixtures.into_iter().map(|(rule_set, count)| RuleSetCount { rule_set, count }).collect();
                fixtures.sort_by_key(|count| std::cmp::Reverse(count.count));
                Some(CompetitionRules {
                    competition,
                    rule_set: commonest(found.settings.iter().map(|&(_, rule_set)| rule_set)),
                    settings: found.settings.len(),
                    fixtures,
                })
            })
            .collect();
        rules.sort_by_cached_key(|rules| crate::fold(&rules.competition.name));
        Ok(rules)
    }

    /// Works out giving the competition `uid` the rule set `to`, in its league settings and every fixture of it, as
    /// they are now. `to` must be one a competition plays by. Nothing is written.
    pub fn plan_rules_change(&self, uid: u32, to: u8) -> Result<RulesChange, RulesError> {
        if to <= UNSET {
            return Err(RulesError::UnknownRuleSet { rule_set: to });
        }
        let found = self.find_rules()?;
        let in_use = found
            .values()
            .any(|found| found.settings.iter().chain(&found.fixtures).any(|&(_, rule_set)| rule_set == to));
        if !in_use {
            return Err(RulesError::UnknownRuleSet { rule_set: to });
        }
        let target = found
            .into_values()
            .find(|found| found.competition.as_ref().is_some_and(|competition| competition.uid == uid))
            .ok_or(RulesError::NoCompetition { uid })?;
        let mut patches = Patches::default();
        let (mut settings, mut fixtures) = (0, 0);
        for &(address, rule_set) in &target.settings {
            if rule_set != to {
                patches.push(address, [rule_set], [to]);
                settings += 1;
            }
        }
        for &(address, rule_set) in &target.fixtures {
            if rule_set != to {
                patches.push(address, [rule_set], [to]);
                fixtures += 1;
            }
        }
        if patches.0.is_empty() {
            return Err(RulesError::Nothing);
        }
        let competition = target.competition.ok_or(RulesError::NoCompetition { uid })?;
        Ok(RulesChange { competition, to, settings, fixtures, patches: patches.0 })
    }

    /// Works out keeping each competition of `kept` (UID, rule set) on its rule set, in one pass over the game's
    /// memory: its league settings and fixtures that name another, as a new round after a cup's draw or a new season's
    /// stages and fixtures do. The rule set need not be one a competition plays by now: it was when it was chosen. A
    /// competition with nothing to change, or none in the game, is left out. Nothing is written.
    pub fn plan_kept_rules(&self, kept: &[(u32, u8)]) -> Result<Vec<RulesChange>, RulesError> {
        let found = self.find_rules()?;
        let mut changes = Vec::new();
        for target in found.into_values() {
            let Some(competition) = target.competition else {
                continue;
            };
            let Some(&(_, to)) = kept.iter().find(|&&(uid, to)| uid == competition.uid && to > UNSET) else {
                continue;
            };
            let mut patches = Patches::default();
            let mut settings = 0;
            for &(address, rule_set) in target.settings.iter().filter(|&&(_, rule_set)| rule_set != to) {
                patches.push(address, [rule_set], [to]);
                settings += 1;
            }
            let mut fixtures = 0;
            for &(address, rule_set) in target.fixtures.iter().filter(|&&(_, rule_set)| rule_set != to) {
                patches.push(address, [rule_set], [to]);
                fixtures += 1;
            }
            if !patches.0.is_empty() {
                changes.push(RulesChange { competition, to, settings, fixtures, patches: patches.0 });
            }
        }
        Ok(changes)
    }

    /// Writes a planned change and returns it, for its undo. Every byte must still be what the plan read; when a write
    /// fails, the ones before it are put back. Refused while the game may not be edited (see
    /// [`Session::structure_lock`]).
    pub fn apply_rules_change(&self, plan: &RulesChange) -> Result<RulesChange, RulesError> {
        self.apply_patches(&plan.patches)?;
        Ok(plan.clone())
    }

    /// Puts back what a change found, provided memory still holds what it wrote.
    pub fn undo_rules_change(&self, done: &RulesChange) -> Result<(), RulesError> {
        self.undo_patches(&done.patches)?;
        Ok(())
    }

    fn rules_layouts(&self) -> Result<(&CompetitionRulesLayout, &PrizeMoneyLayout, &CompetitionLayout), RulesError> {
        match (&self.layout.competition_rules, &self.layout.prize_money, &self.layout.competition) {
            (Some(rules), Some(prize), Some(competition)) => Ok((rules, prize, competition)),
            _ => Err(RulesError::NotInLayout),
        }
    }

    /// The league settings that stages hold, and the fixtures, of every competition, by the competition's address.
    fn find_rules(&self) -> Result<HashMap<u64, Found>, RulesError> {
        let (rules, prize, competition_layout) = self.rules_layouts()?;
        let vtables = |class: &str| rtti::vtables(&self.process, &self.plugin, class);
        let (stage, future_stage, settings, fixture) =
            (vtables(&prize.stage), vtables(&prize.future_stage), vtables(&prize.settings), vtables(&rules.fixture));
        if settings.is_empty() {
            return Err(RulesError::NoClass { class: prize.settings.clone() });
        }
        if fixture.is_empty() {
            return Err(RulesError::NoClass { class: rules.fixture.clone() });
        }
        let all: Vec<u64> = [&stage, &future_stage, &settings, &fixture].into_iter().flatten().copied().collect();
        let objects = rtti::objects(&self.process, &self.plugin, &all)?;
        let of = |vtables: &[u64]| -> Vec<u64> {
            let mut found: Vec<u64> = vtables.iter().flat_map(|vtable| objects[vtable].iter().copied()).collect();
            found.sort_unstable();
            found.dedup();
            found
        };
        let is_settings = |address: u64| self.process.read_u64(address).is_ok_and(|vtable| settings.contains(&vtable));
        let mut found: HashMap<u64, Found> = HashMap::new();
        let read = |competition: u64| self.read_competition(competition, competition_layout);
        // The league settings each stage holds: a stage being played, and one not started yet (whose settings may be
        // a cup's, which name no rule set). Settings no stage holds are left as they are.
        let mut held: Vec<(u64, u64)> = Vec::new();
        for (stages, pointer) in [(of(&stage), prize.stage_settings), (of(&future_stage), prize.future_settings)] {
            for stage in stages {
                let (Ok(competition), Ok(address)) =
                    (self.process.read_u64(stage + prize.competition), self.process.read_u64(stage + pointer))
                else {
                    continue;
                };
                if is_user_pointer(competition) && is_settings(address) && !held.iter().any(|&(_, a)| a == address) {
                    held.push((competition, address));
                }
            }
        }
        for (competition, address) in held {
            let at = address + rules.league_rule_set;
            // A second settings of the Premier League's, and of League One's, held 1, which no fixture had: a stage
            // not in use. Such settings are left out, and never written.
            if let Ok(rule_set) = self.process.read_bytes(at, 1).map(|bytes| bytes[0])
                && rule_set > UNSET
            {
                found_for(&mut found, competition, read).settings.push((at, rule_set));
            }
        }
        for fixture in of(&fixture) {
            let Ok(name) = self.process.read_u64(fixture + rules.fixture_name) else {
                continue;
            };
            if !is_user_pointer(name) {
                continue;
            }
            let Ok(competition) = self.process.read_u64(name + rules.name_competition) else {
                continue;
            };
            if !is_user_pointer(competition) {
                continue;
            }
            let at = fixture + rules.fixture_rule_set;
            if let Ok(rule_set) = self.process.read_bytes(at, 1).map(|bytes| bytes[0]) {
                found_for(&mut found, competition, read).fixtures.push((at, rule_set));
            }
        }
        Ok(found)
    }
}

/// What `found` has of the competition at `competition`, read with `read` the first time.
fn found_for(
    found: &mut HashMap<u64, Found>,
    competition: u64,
    read: impl Fn(u64) -> Option<Competition>,
) -> &mut Found {
    found.entry(competition).or_insert_with(|| Found { competition: read(competition), ..Found::default() })
}

/// The value most of `values` hold, the lowest of those tied; none without values.
fn commonest(values: impl Iterator<Item = u8>) -> Option<u8> {
    let mut counts: BTreeMap<u8, usize> = BTreeMap::new();
    for value in values {
        *counts.entry(value).or_default() += 1;
    }
    let most = counts.values().copied().max()?;
    counts.into_iter().find(|&(_, count)| count == most).map(|(value, _)| value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_commonest_rule_set_is_taken() {
        assert_eq!(commonest([].into_iter()), None);
        assert_eq!(commonest([0x3a].into_iter()), Some(0x3a));
        assert_eq!(commonest([0x3a, 0x38, 0x3a].into_iter()), Some(0x3a));
        // A tie takes the lowest.
        assert_eq!(commonest([0x3d, 0x3a].into_iter()), Some(0x3a));
    }

    #[test]
    fn a_competition_plays_by_its_settings_else_by_most_of_its_fixtures() {
        let competition = Competition { uid: 1, name: "FA Cup".to_owned(), short_name: None };
        let fixtures = vec![RuleSetCount { rule_set: 0x3f, count: 62 }, RuleSetCount { rule_set: 0x38, count: 4 }];
        let cup = CompetitionRules { competition: competition.clone(), rule_set: None, settings: 0, fixtures };
        assert_eq!(cup.current(), Some(0x3f));
        let league = CompetitionRules { rule_set: Some(0x3d), settings: 1, ..cup.clone() };
        assert_eq!(league.current(), Some(0x3d));
        let none = CompetitionRules { competition, rule_set: None, settings: 0, fixtures: Vec::new() };
        assert_eq!(none.current(), None);
    }
}
