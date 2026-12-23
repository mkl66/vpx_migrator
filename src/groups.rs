//! Which tables of the source belong together, to migrate them into one folder.
//!
//! The ROM name (cGameName) alone does not tell: many tables run with the ROM of another game (rethemed tables, EM
//! tables of the same construction). So tables belong together for sure when
//! - they have the same ROM, also over its alias and its base set, and their titles are related, or
//! - they have the same title, maker and year.
//!
//! Tables with only the same ROM, or only the same title and year, are a suggestion for the user.

use std::collections::HashMap;
use std::path::PathBuf;

/// What is known of a table
pub struct Table {
    /// The name of its file
    pub name: String,
    /// Its ROM over the alias, lower case; empty when there is none
    pub rom: String,
    /// The base set of the ROM, else the ROM itself
    pub base: String,
}

/// Tables that belong together
#[derive(Debug, PartialEq)]
pub struct Group {
    /// The places of the tables in the list, and whether they belong to the group for sure
    pub tables: Vec<(usize, bool)>,
}

impl Group {
    pub fn sure(&self) -> bool {
        self.tables.iter().any(|t| t.1)
    }
}

/// The parts of a name: "The Big Game [JP](Stern 1980) x" -> big game, stern, 1980
struct Name {
    title: Vec<String>,
    maker: String,
    year: Option<u16>,
    /// It has an addition in square brackets, or before or behind the maker and the year
    addition: bool,
}

fn parse(name: &str) -> Name {
    let lower = name.to_lowercase();
    let (title, rest) = lower.split_at(lower.find(['(', '[']).unwrap_or(lower.len()));
    let title = title.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty() && *w != "the").map(str::to_string).collect();
    let (maker, year) = crate::scan::maker_year(&lower).map(|(m, y)| (m, Some(y))).unwrap_or_default();
    let addition = rest.contains('[') || rest.matches('(').count() > 1 || !rest.trim().ends_with(')');
    Name { title, maker, year, addition }
}

/// The same title; or one starts with the other ("Centaur", "Centaur 2") and the makers do not differ
fn related(a: &Name, b: &Name) -> bool {
    if a.title.is_empty() || b.title.is_empty() {
        return false;
    }
    if a.title.concat() == b.title.concat() {
        return true;
    }
    let (short, long) = if a.title.len() < b.title.len() { (a, b) } else { (b, a) };
    long.title.starts_with(&short.title) && (a.maker == b.maker || a.maker.is_empty() || b.maker.is_empty())
}

/// Puts the places 0..n that are linked (also over others) together; only those with several places
fn join(n: usize, linked: impl Fn(usize, usize) -> bool) -> Vec<Vec<usize>> {
    let mut of: Vec<usize> = (0..n).collect();
    for i in 0..n {
        for j in 0..i {
            if of[i] != of[j] && linked(i, j) {
                let (from, to) = (of[i].max(of[j]), of[i].min(of[j]));
                of.iter_mut().filter(|g| **g == from).for_each(|g| *g = to);
            }
        }
    }
    let mut groups: Vec<Vec<usize>> = vec![Vec::new(); n];
    for (i, g) in of.into_iter().enumerate() {
        groups[g].push(i);
    }
    groups.retain(|g| g.len() > 1);
    groups
}

/// The groups of the tables: first those that are sure (with further tables that may belong to them), then the
/// suggestions. A table is only in one of them.
pub fn find(tables: &[Table]) -> Vec<Group> {
    let names: Vec<Name> = tables.iter().map(|t| parse(&t.name)).collect();
    let same_title = |i: usize, j: usize| !names[i].title.is_empty() && names[i].year.is_some() && names[i].year == names[j].year && names[i].title.concat() == names[j].title.concat();
    let same = |a: &str, b: &str| !a.is_empty() && a == b;
    let sure = join(tables.len(), |i, j| {
        same(&tables[i].base, &tables[j].base) && related(&names[i], &names[j]) || same_title(i, j) && names[i].maker == names[j].maker
    });
    let maybe = |i: usize, j: usize| same(&tables[i].rom, &tables[j].rom) || same_title(i, j);
    let mut taken = vec![false; tables.len()];
    sure.iter().flatten().for_each(|&i| taken[i] = true);
    let mut groups = Vec::new();
    for g in sure {
        let more: Vec<usize> = (0..tables.len()).filter(|&i| !taken[i] && g.iter().any(|&j| maybe(i, j))).collect();
        more.iter().for_each(|&i| taken[i] = true);
        groups.push(Group { tables: g.into_iter().map(|i| (i, true)).chain(more.into_iter().map(|i| (i, false))).collect() });
    }
    let rest: Vec<usize> = (0..tables.len()).filter(|&i| !taken[i]).collect();
    for g in join(rest.len(), |i, j| maybe(rest[i], rest[j])) {
        groups.push(Group { tables: g.into_iter().map(|i| (rest[i], false)).collect() });
    }
    groups
}

/// The table that gives the folder its name: without an addition, with the shortest title. Also whether that is
/// clear, or another one is just as good.
pub fn main_table(names: &[&str]) -> (usize, bool) {
    let rank: Vec<_> = names.iter().map(|n| parse(n)).map(|n| (n.year.is_none(), n.addition, n.title.len())).collect();
    let best = (0..names.len()).min_by_key(|&i| (rank[i], names[i].len())).unwrap_or(0);
    (best, rank.iter().filter(|r| Some(*r) == rank.get(best)).count() < 2)
}

/// What to do with a group: the folder it goes into (none: the new one of its main table), and the tables to
/// migrate, the main table first. 'placed' are the folders of the tables already migrated; these stay where they are.
pub fn migration(main: usize, ticked: &[bool], placed: &[Option<PathBuf>]) -> Option<(Option<PathBuf>, Vec<usize>)> {
    let folder = placed.get(main).cloned().flatten().or_else(|| placed.iter().flatten().next().cloned());
    let mut list: Vec<usize> = (0..ticked.len()).filter(|&i| ticked[i] && placed[i].is_none()).collect();
    if folder.is_none() {
        // one table alone is no group, and the folder has the name of its main table
        if list.len() < 2 || !list.contains(&main) {
            return None;
        }
        list.sort_by_key(|&i| i != main);
    }
    (!list.is_empty()).then_some((folder, list))
}

/// The ROM of a table as its script names it, and its base set, both over the alias
pub fn roms(rom: &str, aliases: &HashMap<String, String>) -> (String, String) {
    let mut rom = rom.trim().to_lowercase();
    for _ in 0..8 {
        match aliases.get(&rom).map(|r| r.to_lowercase()) {
            Some(r) if r != rom => rom = r,
            _ => break,
        }
    }
    let base = crate::romsets::root(&rom).to_string();
    (rom, base)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(list: &[(&str, &str)]) -> Vec<Vec<(String, bool)>> {
        let aliases = HashMap::from([("startrp2sc".to_string(), "startrp2".to_string()), ("oasis".to_string(), "seawitch".to_string())]);
        let tables: Vec<Table> = list
            .iter()
            .map(|(name, rom)| {
                let (rom, base) = roms(rom, &aliases);
                Table { name: name.to_string(), rom, base }
            })
            .collect();
        find(&tables).into_iter().map(|g| g.tables.into_iter().map(|(i, s)| (list[i].0.to_string(), s)).collect()).collect()
    }
    fn group(sure: &[&str], maybe: &[&str]) -> Vec<(String, bool)> {
        sure.iter().map(|n| (n.to_string(), true)).chain(maybe.iter().map(|n| (n.to_string(), false))).collect()
    }

    #[test]
    fn belong_together() {
        // variants of a table; another version of the ROM (aavengef has the base aavenger); an alias
        assert_eq!(found(&[("Pirates (Stern 2006)", "potc"), ("Pirates [Siggi] (Stern 2006)", "potc"), ("Other (Stern 2006)", "x")]), [group(&["Pirates (Stern 2006)", "Pirates [Siggi] (Stern 2006)"], &[])]);
        assert_eq!(found(&[("Avenger (Atari 1977)", "aavenger"), ("Avenger 2 (Atari 1979)", "aavengef")]), [group(&["Avenger (Atari 1977)", "Avenger 2 (Atari 1979)"], &[])]);
        assert_eq!(found(&[("Trip (Williams 1990)", "startrp2"), ("Trip SC (Williams 1990)", "StarTrp2SC")]), [group(&["Trip (Williams 1990)", "Trip SC (Williams 1990)"], &[])]);
        // no ROM: title, maker and year
        assert_eq!(found(&[("Sinbad (Gottlieb 1978)", ""), ("Sinbad (Gottlieb 1978) Gold", "sinbad"), ("Sinbad (Gottlieb 1990)", "")]), [group(&["Sinbad (Gottlieb 1978)", "Sinbad (Gottlieb 1978) Gold"], &[])]);
        // two tables without a ROM and without the same title are nothing
        assert!(found(&[("A (X 1970)", ""), ("B (X 1970)", "")]).is_empty());
    }

    #[test]
    fn suggestions() {
        // the same ROM, but another game: beside the sure ones, or a group of its own; the alias counts
        assert_eq!(
            found(&[("Seawitch (Stern 1980)", "seawitch"), ("Taxi Driver (Iceman 2024)", "seawitch"), ("Seawitch [JP] (Stern 1980)", "seawitch"), ("Oasis (Original 2023)", "Oasis")]),
            [group(&["Seawitch (Stern 1980)", "Seawitch [JP] (Stern 1980)"], &["Taxi Driver (Iceman 2024)", "Oasis (Original 2023)"])]
        );
        assert_eq!(found(&[("AC-DC Luci Premium (Stern 2013)", "acd_170h"), ("AC-DC Pro (Stern 2012)", "acd_170h")]), [group(&[], &["AC-DC Luci Premium (Stern 2013)", "AC-DC Pro (Stern 2012)"])]);
        // the same title and year of another maker; a longer title of another maker
        assert_eq!(found(&[("Arizona (LTD 1977)", "arizona"), ("Arizona [JP](LTD do Brasil 1977)", "arizonaEM")]), [group(&[], &["Arizona (LTD 1977)", "Arizona [JP](LTD do Brasil 1977)"])]);
        assert_eq!(found(&[("Godzilla (Sega 1998)", "godzilla"), ("Godzilla LE (Stern 2021)", "godzilla")]), [group(&[], &["Godzilla (Sega 1998)", "Godzilla LE (Stern 2021)"])]);
        // games of the same board are not even a suggestion: only the base is the same
        assert!(found(&[("Circus (Gottlieb 1980)", "circus"), ("Volcano (Gottlieb 1981)", "vlcno_ax")]).is_empty());
    }

    #[test]
    fn name_of_the_folder() {
        assert_eq!(main_table(&["Pirates [Siggi] (Stern 2006)", "Pirates (Stern 2006)"]), (1, true));
        assert_eq!(main_table(&["Centaur 2 (Bally 1983)", "Centaur (Bally 1981)"]), (1, true));
        assert_eq!(main_table(&["Conan (Rowamet 1983) Fire and Steel", "Conan (Rowamet 1983)"]), (1, true));
        assert_eq!(main_table(&["Flintstones Cartoon SE", "The Flintstones (Williams 1994)"]), (1, true));
        assert!(!main_table(&["Tron (Original 2018)", "Tron (Original 2023)"]).1);
    }

    #[test]
    fn what_to_migrate() {
        let f = |n: &str| Some(PathBuf::from(n));
        // new: the main table first; it has to be ticked, and not alone
        assert_eq!(migration(2, &[true, false, true], &[None, None, None]), Some((None, vec![2, 0])));
        assert_eq!(migration(1, &[true, false, true], &[None, None, None]), None);
        assert_eq!(migration(0, &[true, false, false], &[None, None, None]), None);
        // the others go to the one already migrated, and that one stays
        assert_eq!(migration(0, &[true, true, false], &[None, f("X"), None]), Some((f("X"), vec![0])));
        assert_eq!(migration(2, &[true, true, true], &[None, f("X"), f("Y")]), Some((f("Y"), vec![0])));
        assert_eq!(migration(0, &[true, true], &[f("X"), f("X")]), None);
    }
}
