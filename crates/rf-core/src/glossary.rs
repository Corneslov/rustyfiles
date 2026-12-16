//! A glossary: the terms of a project and their translations, read from a table.
//!
//! WHY (the translator's layer): a glossary is a file like any other, but it is read as a table of
//! terms — the word in the source language, the word in the target one, a note about it and its
//! state. The rows are what a translator works on, and the file is the one the whole team shares.
//!
//! The file is read as CSV or TSV (the separator is told by the file itself). The columns are found
//! by their names in the header row; a file without a header is read as source, target, notes and
//! state, in that order.

use std::collections::HashMap;

/// The states a term can be in.
pub const STATES: [&str; 8] = ["Draft", "In progress", "In review", "Needs review", "Needs update", "Approved", "Archived", "Deprecated"];

/// One term of the glossary.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Term {
    /// The term in the source language.
    pub source: String,
    /// The term in the target language.
    pub target: String,
    /// A note about it (its context, an example).
    pub note: String,
    /// The state of the term.
    pub status: String,
    /// The row of the file it was read from (the first data row is 1).
    pub row: usize,
}

/// A glossary read from a table.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Glossary {
    /// The terms, in the order of the file.
    pub terms: Vec<Term>,
    /// The names of the columns of the file, in its order.
    pub columns: Vec<String>,
}

/// What is wrong with a glossary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problem {
    /// A term without a word in the source language.
    EmptySource { row: usize },
    /// A term without a word in the target language.
    NoTarget { row: usize },
    /// The same word twice: the second row is the one that repeats.
    Duplicate { row: usize, first: usize },
    /// A state that is not one of the known ones.
    UnknownState { row: usize, state: String },
}

impl Problem {
    /// The row of the file the problem is on.
    pub fn row(&self) -> usize {
        match self {
            Problem::EmptySource { row } | Problem::NoTarget { row } | Problem::Duplicate { row, .. } | Problem::UnknownState { row, .. } => *row,
        }
    }
}

/// The names a column may have, in the languages the app knows.
fn is_source(name: &str) -> bool {
    let n = name.trim().to_lowercase();
    matches!(n.as_str(), "source" | "source term" | "term" | "english" | "en" | "source language" | "исходник" | "оригинал" | "термин")
}

fn is_target(name: &str) -> bool {
    let n = name.trim().to_lowercase();
    matches!(n.as_str(), "target" | "target term" | "translation" | "translated" | "russian" | "ru" | "target language" | "перевод" | "переводчик")
}

fn is_note(name: &str) -> bool {
    let n = name.trim().to_lowercase();
    matches!(n.as_str(), "note" | "notes" | "comment" | "context" | "пример" | "примечание" | "описание")
}

fn is_status(name: &str) -> bool {
    let n = name.trim().to_lowercase();
    matches!(n.as_str(), "status" | "state" | "статус" | "состояние")
}

impl Glossary {
    /// Reads a glossary from the text of a table (CSV or TSV).
    pub fn read(text: &str) -> Glossary {
        let text = text.trim_start_matches('\u{feff}');
        let rows = split_rows(text);
        let mut g = Glossary::default();
        if rows.is_empty() {
            return g;
        }
        // the header row, if the first row names the columns
        let header = rows[0].iter().map(|c| c.trim().to_string()).collect::<Vec<_>>();
        let (mut src, mut tgt, mut note, mut status) = (None, None, None, None);
        let mut has_header = false;
        for (i, name) in header.iter().enumerate() {
            if is_source(name) && src.is_none() {
                src = Some(i);
            } else if is_target(name) && tgt.is_none() {
                tgt = Some(i);
            } else if is_note(name) && note.is_none() {
                note = Some(i);
            } else if is_status(name) && status.is_none() {
                status = Some(i);
            } else {
                has_header = false;
                continue;
            }
            has_header = true;
        }
        let (src, tgt, note, status, first) = if has_header && src.is_some() && tgt.is_some() {
            g.columns = header;
            (src.unwrap(), tgt.unwrap(), note, status, 1)
        } else {
            // no header: source, target, notes, state
            (0, 1, Some(2), Some(3), 0)
        };
        for (i, row) in rows.iter().enumerate().skip(first) {
            let cell = |at: Option<usize>| -> String {
                at.and_then(|c| row.get(c)).map(|c| c.trim().to_string()).unwrap_or_default()
            };
            let source = cell(Some(src));
            let target = cell(Some(tgt));
            if source.is_empty() && target.is_empty() && cell(note).is_empty() {
                continue; // an empty line
            }
            g.terms.push(Term {
                source,
                target,
                note: cell(note),
                status: cell(status),
                row: i + 1,
            });
        }
        g
    }

    /// The table as CSV (the export).
    pub fn to_csv(&self) -> String {
        let mut out = String::new();
        out.push_str("source,target,note,status\n");
        for t in &self.terms {
            out.push_str(&quote(&t.source));
            out.push(',');
            out.push_str(&quote(&t.target));
            out.push(',');
            out.push_str(&quote(&t.note));
            out.push(',');
            out.push_str(&quote(&t.status));
            out.push('\n');
        }
        out
    }

    /// What is wrong with it: a term without a word, the same word twice, a state that is not one
    /// of the known ones.
    pub fn validate(&self) -> Vec<Problem> {
        let mut out = Vec::new();
        let mut seen: HashMap<String, usize> = HashMap::new();
        for t in &self.terms {
            if t.source.trim().is_empty() {
                out.push(Problem::EmptySource { row: t.row });
            }
            if t.target.trim().is_empty() {
                out.push(Problem::NoTarget { row: t.row });
            }
            let key = t.source.trim().to_lowercase();
            if !key.is_empty() {
                match seen.get(&key) {
                    Some(first) => out.push(Problem::Duplicate { row: t.row, first: *first }),
                    None => {
                        seen.insert(key, t.row);
                    }
                }
            }
            let state = t.status.trim();
            if !state.is_empty() && !STATES.iter().any(|s| s.eq_ignore_ascii_case(state)) {
                out.push(Problem::UnknownState { row: t.row, state: state.to_string() });
            }
        }
        out
    }

    /// The terms whose source word is this one.
    pub fn term_of(&self, source: &str) -> Option<&Term> {
        let key = source.trim().to_lowercase();
        self.terms.iter().find(|t| t.source.trim().to_lowercase() == key)
    }
}

/// Splits a table into rows: the separator is the one that appears most outside the quotes.
fn split_rows(text: &str) -> Vec<Vec<String>> {
    let sep = sniff(text);
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if quoted {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    field.push('"');
                } else {
                    quoted = false;
                }
            } else {
                field.push(c);
            }
            continue;
        }
        match c {
            '"' => quoted = true,
            '\r' => {}
            '\n' => {
                row.push(std::mem::take(&mut field));
                rows.push(std::mem::take(&mut row));
            }
            c if c == sep => {
                row.push(std::mem::take(&mut field));
            }
            _ => field.push(c),
        }
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    rows
}

/// The separator of the table: the tab when the text has tabs, else the comma, else the semicolon.
fn sniff(text: &str) -> char {
    let first = text.lines().find(|l| !l.trim().is_empty()).unwrap_or("");
    let mut commas = 0;
    let mut semicolons = 0;
    let mut tabs = 0;
    let mut quoted = false;
    for c in first.chars() {
        match c {
            '"' => quoted = !quoted,
            ',' if !quoted => commas += 1,
            ';' if !quoted => semicolons += 1,
            '\t' if !quoted => tabs += 1,
            _ => {}
        }
    }
    if tabs > commas && tabs > semicolons {
        '\t'
    } else if semicolons > commas {
        ';'
    } else {
        ','
    }
}

/// A field of a CSV, with the quotes and the doubled ones.
fn quote(s: &str) -> String {
    if s.contains(',') || s.contains('"') || s.contains('\n') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_glossary_is_read_from_its_table() {
        let csv = "source,target,note,status\naccount,учётная запись,\"a financial account\",Approved\nsign in,войти,verb,In review\n";
        let g = Glossary::read(csv);
        assert_eq!(g.terms.len(), 2);
        assert_eq!(g.terms[0].source, "account");
        assert_eq!(g.terms[0].target, "учётная запись");
        assert_eq!(g.terms[0].note, "a financial account");
        assert_eq!(g.terms[0].status, "Approved");
        assert_eq!(g.terms[0].row, 2, "the first data row is the second of the file");
        assert_eq!(g.terms[1].status, "In review");
        assert_eq!(g.columns, ["source", "target", "note", "status"]);
    }

    #[test]
    fn the_columns_are_found_by_their_names_in_any_language() {
        let csv = "English,Russian,Notes,Status\naccount,счёт,ok,Approved\n";
        let g = Glossary::read(csv);
        assert_eq!(g.terms[0].source, "account");
        assert_eq!(g.terms[0].target, "счёт");
        assert_eq!(g.terms[0].note, "ok");
        assert_eq!(g.terms[0].status, "Approved");
    }

    #[test]
    fn a_file_without_a_header_is_read_in_the_usual_order() {
        let g = Glossary::read("account,счёт,ok,Approved\n");
        assert_eq!(g.terms[0].source, "account");
        assert_eq!(g.terms[0].target, "счёт");
        assert_eq!(g.terms[0].note, "ok");
        assert_eq!(g.terms[0].status, "Approved");
    }

    #[test]
    fn a_table_of_tabs_and_quoted_separators_is_read() {
        let g = Glossary::read("source\ttarget\tnote\nsign in\tвойти\t\"a, b\"\n");
        assert_eq!(g.terms[0].source, "sign in");
        assert_eq!(g.terms[0].target, "войти");
        assert_eq!(g.terms[0].note, "a, b");
        let g = Glossary::read("source,target\n\"a, b\",c\n");
        assert_eq!(g.terms[0].source, "a, b");
        assert_eq!(g.terms[0].target, "c");
    }

    #[test]
    fn the_problems_of_a_glossary_are_named() {
        let csv = "source,target,status\naccount,,Approved\n,счёт,Approved\nsign in,войти,Wontfix\nsign in,вход,Approved\n";
        let g = Glossary::read(csv);
        let problems = g.validate();
        assert!(problems.iter().any(|p| matches!(p, Problem::NoTarget { row: 2 })), "{problems:?}");
        assert!(problems.iter().any(|p| matches!(p, Problem::EmptySource { row: 3 })), "{problems:?}");
        assert!(problems.iter().any(|p| matches!(p, Problem::UnknownState { row: 4, .. })), "{problems:?}");
        assert!(problems.iter().any(|p| matches!(p, Problem::Duplicate { row: 5, first: 4 })), "{problems:?}");
    }

    #[test]
    fn the_export_is_a_table_again() {
        let g = Glossary::read("source,target,note,status\naccount,счёт,\"a, b\",Approved\n");
        let back = Glossary::read(&g.to_csv());
        assert_eq!(back.terms, g.terms);
    }
}
