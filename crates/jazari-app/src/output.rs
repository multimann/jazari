//! The Output panel's log: traces, player messages, the import report and
//! compiler and publish diagnostics, each with an optional location.
//!
//! Entries that say the same thing at different places (an import warning
//! repeated for every layer it concerns) carry the same *summary*, and the
//! panel can show them as one group row with a count ([`rows`]).

use std::collections::{HashMap, VecDeque};

use crate::doc::DocLocation;

/// Most entries kept; the oldest go first.
pub const MAX_ENTRIES: usize = 20_000;

/// How serious an entry is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Level {
    /// `trace()` output of the movie.
    Trace,
    /// Information.
    Info,
    /// Something was approximated or skipped.
    Warning,
    /// Something failed.
    Error,
}

/// Where an entry comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Source {
    /// The application itself.
    App,
    /// The XFL reader's import report.
    Import,
    /// The AS2 compiler and the publisher.
    Publish,
    /// The translator of an ActionScript 3 document's frame scripts.
    As3,
    /// The stage view's player.
    Stage,
    /// The Test Movie player.
    TestMovie,
}

/// One line of the Output panel.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    /// Severity.
    pub level: Level,
    /// Origin.
    pub source: Source,
    /// The message.
    pub text: String,
    /// What clicking it selects.
    pub location: Option<DocLocation>,
    /// How many times in a row the same entry arrived.
    pub repeats: u32,
    /// The message without its location. Entries with the same level,
    /// source and summary can be shown as one group.
    pub summary: Option<String>,
}

impl Entry {
    /// A new entry without a location.
    pub fn new(level: Level, source: Source, text: impl Into<String>) -> Self {
        Self {
            level,
            source,
            text: text.into(),
            location: None,
            repeats: 1,
            summary: None,
        }
    }

    /// The same entry pointing at `location`.
    pub fn at(mut self, location: Option<DocLocation>) -> Self {
        self.location = location;
        self
    }

    /// The same entry with `summary`, its message without the location.
    pub fn grouped(mut self, summary: impl Into<String>) -> Self {
        self.summary = Some(summary.into());
        self
    }
}

/// Which entries the panel shows, and how.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Filter {
    /// Show entries with the same summary as one group row.
    pub grouped: bool,
    /// Movie traces.
    pub traces: bool,
    /// Information.
    pub info: bool,
    /// Warnings.
    pub warnings: bool,
    /// Errors.
    pub errors: bool,
}

impl Default for Filter {
    fn default() -> Self {
        Self {
            grouped: true,
            traces: true,
            info: true,
            warnings: true,
            errors: true,
        }
    }
}

impl Filter {
    /// Whether an entry passes.
    pub fn accepts(&self, e: &Entry) -> bool {
        match e.level {
            Level::Trace => self.traces,
            Level::Info => self.info,
            Level::Warning => self.warnings,
            Level::Error => self.errors,
        }
    }
}

/// The log.
#[derive(Debug, Default)]
pub struct OutputLog {
    entries: VecDeque<Entry>,
}

impl OutputLog {
    /// Adds an entry. An entry equal to the last one (same level, source,
    /// text and location) only increases its repeat count, so a message
    /// sent every frame does not flood the panel.
    pub fn push(&mut self, entry: Entry) {
        if let Some(last) = self.entries.back_mut()
            && last.level == entry.level
            && last.source == entry.source
            && last.text == entry.text
            && last.location == entry.location
        {
            last.repeats = last.repeats.saturating_add(1);
            return;
        }
        if self.entries.len() >= MAX_ENTRIES {
            self.entries.pop_front();
        }
        self.entries.push_back(entry);
    }

    /// Puts `entry` in the place of the newest entry from `source` that
    /// `matches`, so a message that changes (the translator's summary after
    /// a build) keeps one row. Returns whether there was such an entry.
    pub fn replace(
        &mut self,
        source: Source,
        matches: impl Fn(&Entry) -> bool,
        entry: Entry,
    ) -> bool {
        let found = self
            .entries
            .iter_mut()
            .rev()
            .find(|e| e.source == source && matches(e));
        match found {
            Some(old) => {
                *old = entry;
                true
            }
            None => false,
        }
    }

    /// Removes everything.
    pub fn clear(&mut self) {
        self.entries.clear();
    }

    /// Number of entries.
    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether the log is empty.
    #[cfg(test)]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Entry `i` (0 = oldest).
    pub fn get(&self, i: usize) -> Option<&Entry> {
        self.entries.get(i)
    }

    /// All entries, oldest first.
    pub fn iter(&self) -> impl Iterator<Item = &Entry> {
        self.entries.iter()
    }

    /// How many entries of `level` there are (repeats counted once).
    pub fn count(&self, level: Level) -> usize {
        self.entries.iter().filter(|e| e.level == level).count()
    }

    /// The newest entry from `source` that `matches`, so a panel can point
    /// at it ([`Workspace::output_focus`]).
    ///
    /// [`Workspace::output_focus`]: crate::workspace::Workspace::output_focus
    pub fn find(&self, source: Source, matches: impl Fn(&Entry) -> bool) -> Option<&Entry> {
        self.entries
            .iter()
            .rev()
            .find(|e| e.source == source && matches(e))
    }
}

/// The row of `rows` that shows the entry whose text is `focus`: the entry
/// itself, or its group when the group is collapsed.
pub fn focused_row(log: &OutputLog, rows: &[Row], focus: &str) -> Option<usize> {
    let is_focus = |i: usize| log.get(i).is_some_and(|e| e.text == focus);
    rows.iter().position(|row| match row {
        Row::Entry(i) | Row::Member(i) => is_focus(*i),
        Row::Group(members) => {
            members.iter().any(|&i| is_focus(i))
                && !rows
                    .iter()
                    .any(|r| matches!(r, Row::Member(m) if is_focus(*m)))
        }
    })
}

/// One row of the Output panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Row {
    /// An entry on its own: its index in the log.
    Entry(usize),
    /// Entries with the same level, source and summary, shown once: their
    /// indices, oldest first (at least two).
    Group(Vec<usize>),
    /// An entry listed under its expanded group.
    Member(usize),
}

/// The rows for the log entries at `visible` (indices, oldest first). With
/// `grouped`, entries that share level, source and summary become one
/// [`Row::Group`] where the first of them is, followed by its members when
/// `expanded` says so for the group's first entry.
pub fn rows(
    log: &OutputLog,
    visible: &[usize],
    grouped: bool,
    expanded: impl Fn(&Entry) -> bool,
) -> Vec<Row> {
    if !grouped {
        return visible.iter().map(|&i| Row::Entry(i)).collect();
    }
    let mut groups: Vec<Vec<usize>> = Vec::new();
    let mut slot_of: HashMap<(Level, Source, &str), usize> = HashMap::new();
    // Per visible entry: its group's slot, if it has a summary.
    let mut slots = Vec::with_capacity(visible.len());
    for &i in visible {
        let slot = log.get(i).and_then(|e| {
            let summary = e.summary.as_deref()?;
            let slot = *slot_of
                .entry((e.level, e.source, summary))
                .or_insert_with(|| {
                    groups.push(Vec::new());
                    groups.len() - 1
                });
            groups[slot].push(i);
            Some(slot)
        });
        slots.push(slot);
    }
    let mut out = Vec::with_capacity(visible.len());
    for (&i, slot) in visible.iter().zip(slots) {
        let Some(slot) = slot else {
            out.push(Row::Entry(i));
            continue;
        };
        let members = &groups[slot];
        if members.first() != Some(&i) {
            continue;
        }
        if members.len() == 1 {
            out.push(Row::Entry(i));
            continue;
        }
        out.push(Row::Group(members.clone()));
        if log.get(i).is_some_and(&expanded) {
            out.extend(members.iter().map(|&m| Row::Member(m)));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeated_entries_are_folded() {
        let mut log = OutputLog::default();
        for _ in 0..3 {
            log.push(Entry::new(Level::Warning, Source::Stage, "same"));
        }
        log.push(Entry::new(Level::Warning, Source::TestMovie, "same"));
        assert_eq!(log.len(), 2);
        assert_eq!(log.get(0).map(|e| e.repeats), Some(3));
        log.clear();
        assert!(log.is_empty());
    }

    #[test]
    fn the_log_is_bounded() {
        let mut log = OutputLog::default();
        for i in 0..MAX_ENTRIES + 5 {
            log.push(Entry::new(Level::Trace, Source::TestMovie, i.to_string()));
        }
        assert_eq!(log.len(), MAX_ENTRIES);
        assert_eq!(log.get(0).map(|e| e.text.as_str()), Some("5"));
    }

    #[test]
    fn entries_with_the_same_summary_are_grouped() {
        let mut log = OutputLog::default();
        let warn = |text: &str, summary: &str| {
            Entry::new(Level::Warning, Source::Import, text).grouped(summary)
        };
        log.push(warn("a: guide ignored", "guide ignored")); // 0
        log.push(Entry::new(Level::Info, Source::App, "opened")); // 1
        log.push(warn("b: guide ignored", "guide ignored")); // 2
        log.push(warn("c: stale file", "stale file")); // 3
        log.push(warn("d: guide ignored", "guide ignored")); // 4
        log.push(
            Entry::new(Level::Error, Source::Publish, "e: guide ignored").grouped("guide ignored"),
        ); // 5
        let all: Vec<usize> = (0..log.len()).collect();
        assert_eq!(
            rows(&log, &all, true, |_| false),
            [
                Row::Group(vec![0, 2, 4]),
                Row::Entry(1),
                Row::Entry(3),
                Row::Entry(5)
            ]
        );
        assert_eq!(
            rows(&log, &all, true, |e| e.summary.as_deref()
                == Some("guide ignored")),
            [
                Row::Group(vec![0, 2, 4]),
                Row::Member(0),
                Row::Member(2),
                Row::Member(4),
                Row::Entry(1),
                Row::Entry(3),
                Row::Entry(5)
            ]
        );
        assert_eq!(
            rows(&log, &[2, 3], true, |_| false),
            [Row::Entry(2), Row::Entry(3)]
        );
        assert_eq!(
            rows(&log, &[0, 1], false, |_| true),
            [Row::Entry(0), Row::Entry(1)]
        );
    }

    #[test]
    fn the_focused_entry_is_found_alone_in_its_group_or_as_a_member() {
        let mut log = OutputLog::default();
        let err = |text: &str| Entry::new(Level::Error, Source::As3, text).grouped("tier 2");
        log.push(err("a: tier 2")); // 0
        log.push(Entry::new(Level::Info, Source::As3, "summary")); // 1
        log.push(err("b: tier 2")); // 2
        let all: Vec<usize> = (0..log.len()).collect();
        let collapsed = rows(&log, &all, true, |_| false);
        assert_eq!(focused_row(&log, &collapsed, "summary"), Some(1));
        assert_eq!(focused_row(&log, &collapsed, "b: tier 2"), Some(0));
        let expanded = rows(&log, &all, true, |_| true);
        assert_eq!(focused_row(&log, &expanded, "b: tier 2"), Some(2));
        assert_eq!(focused_row(&log, &expanded, "nothing"), None);
        assert_eq!(
            log.find(Source::As3, |e| e.text.starts_with('a'))
                .map(|e| e.text.as_str()),
            Some("a: tier 2")
        );
        assert!(log.find(Source::Publish, |_| true).is_none());
    }

    #[test]
    fn an_entry_is_replaced_in_place() {
        let mut log = OutputLog::default();
        log.push(Entry::new(Level::Info, Source::As3, "summary: 2 of 2")); // 0
        log.push(Entry::new(Level::Warning, Source::As3, "a warning")); // 1
        log.push(Entry::new(Level::Info, Source::Publish, "summary: 2 of 2")); // 2
        let new = Entry::new(Level::Error, Source::As3, "summary: 1 of 2");
        assert!(log.replace(Source::As3, |e| e.text.starts_with("summary"), new.clone()));
        assert_eq!(log.len(), 3);
        assert_eq!(log.get(0), Some(&new));
        assert_eq!(
            log.get(2).map(|e| e.text.as_str()),
            Some("summary: 2 of 2"),
            "another source keeps its entry"
        );
        assert!(!log.replace(Source::App, |_| true, new));
        assert_eq!(log.len(), 3);
    }

    #[test]
    fn filter() {
        let f = Filter {
            traces: false,
            ..Filter::default()
        };
        assert!(!f.accepts(&Entry::new(Level::Trace, Source::TestMovie, "t")));
        assert!(f.accepts(&Entry::new(Level::Error, Source::Publish, "e")));
    }
}
