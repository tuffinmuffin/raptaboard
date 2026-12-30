//! Tables of text: rows and named columns, from CSV text or an array of
//! structs, as the Table widget shows them.
//!
//! Written by Claude.

use super::structs::Shown;

/// Rows and named columns.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Table {
    /// The columns' names.
    pub columns: Vec<String>,
    /// The rows, each with a cell for every column.
    pub rows: Vec<Vec<String>>,
}

/// CSV text's lines, each as its cells: separated by commas, with `"` round
/// a cell that has a comma, a line break or a `"` (written twice) in it.
fn lines(text: &str) -> Vec<Vec<String>> {
    let mut lines = Vec::new();
    let mut line: Vec<String> = Vec::new();
    let mut cell = String::new();
    // Inside quotes, and whether this cell had any (it's kept as it is, not
    // trimmed).
    let (mut inside, mut quoted) = (false, false);
    let mut chars = text.trim_start_matches('\u{feff}').chars().peekable();
    let take = |cell: &mut String, quoted: &mut bool| {
        let text = std::mem::take(cell);
        if std::mem::take(quoted) {
            text
        } else {
            text.trim().to_owned()
        }
    };
    while let Some(c) = chars.next() {
        match c {
            '"' if inside && chars.peek() == Some(&'"') => {
                chars.next();
                cell.push('"');
            }
            '"' if inside => inside = false,
            _ if inside => cell.push(c),
            '"' if cell.trim().is_empty() => {
                cell.clear();
                (inside, quoted) = (true, true);
            }
            ',' => line.push(take(&mut cell, &mut quoted)),
            '\n' => {
                line.push(take(&mut cell, &mut quoted));
                lines.push(std::mem::take(&mut line));
            }
            // After a closing quote, spaces before the comma.
            c if quoted && c.is_whitespace() => {}
            _ => cell.push(c),
        }
    }
    line.push(take(&mut cell, &mut quoted));
    lines.push(line);
    // Blank lines, such as after the last one.
    lines.retain(|line| line.iter().any(|cell| !cell.is_empty()));
    lines
}

impl Table {
    /// The table in CSV `text`, whose first line names the columns. A row with
    /// too few cells gets empty ones, and one with too many adds columns with
    /// no name.
    ///
    /// ```
    /// use raptaboard::types::table::Table;
    /// let table = Table::from_csv("Module,Offset\nFront left,0.12\n\"Back, left\",-0.3");
    /// assert_eq!(table.columns, ["Module", "Offset"]);
    /// assert_eq!(table.rows[1], ["Back, left", "-0.3"]);
    /// ```
    pub fn from_csv(text: &str) -> Table {
        let mut lines = lines(text).into_iter();
        let mut columns = lines.next().unwrap_or_default();
        let mut rows: Vec<Vec<String>> = lines.collect();
        let widest = rows.iter().map(Vec::len).max().unwrap_or(0);
        columns.resize(widest.max(columns.len()), String::new());
        for row in &mut rows {
            row.resize(columns.len(), String::new());
        }
        Table { columns, rows }
    }

    /// The table of a decoded array of structs
    /// ([`structs::decode`](super::structs::decode)): a row for each, numbered
    /// from 0 as in robot code, and a column for each field (`tip.x` for one
    /// inside another).
    ///
    /// ```
    /// use raptaboard::types::{structs::Shown, table::Table};
    /// let speed = |v: &str| Shown::Node {
    ///     summary: "Wheel".into(),
    ///     children: vec![("speed".into(), Shown::Leaf(v.into()))],
    /// };
    /// let wheels = [("[0]".into(), speed("1.5")), ("[1]".into(), speed("2"))];
    /// let table = Table::from_structs(&wheels);
    /// assert_eq!(table.columns, ["#", "speed"]);
    /// assert_eq!(table.rows, [["0", "1.5"], ["1", "2"]]);
    /// ```
    pub fn from_structs(items: &[(String, Shown)]) -> Table {
        let mut table = Table::default();
        for (i, (_, item)) in items.iter().enumerate() {
            let mut cells = Vec::new();
            flatten("", item, &mut cells);
            // The same fields in every one: they're of one kind.
            let (mut names, mut row) = (vec!["#".to_owned()], vec![i.to_string()]);
            for (name, text) in cells {
                names.push(name);
                row.push(text);
            }
            if table.columns.is_empty() {
                table.columns = names;
            }
            table.rows.push(row);
        }
        table
    }

    /// Whether column `i` has only numbers (and empty cells), to line them up
    /// at the right.
    pub fn is_numbers(&self, i: usize) -> bool {
        let mut cells = self.rows.iter().map(|row| row[i].as_str());
        cells.clone().any(|cell| !cell.is_empty())
            && cells.all(|cell| cell.is_empty() || cell.parse::<f64>().is_ok())
    }
}

/// `shown`'s single values after `out`'s, each with its name from `path` on.
fn flatten(path: &str, shown: &Shown, out: &mut Vec<(String, String)>) {
    match shown {
        Shown::Leaf(text) => out.push((path.to_owned(), text.clone())),
        Shown::Node { children, .. } => {
            for (name, child) in children {
                let dot = !path.is_empty() && !name.starts_with('[');
                let path = format!("{path}{}{name}", if dot { "." } else { "" });
                flatten(&path, child, out);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    // Tests written by Claude.
    use super::*;

    #[test]
    fn quotes_line_breaks_and_spaces_are_read_as_spreadsheets_write_them() {
        let text =
            "\u{feff}Name, Note ,N\r\n\"a \"\"b\"\"\",\"two\nlines\" , 3\r\n\r\n\" x \",,\r\n";
        let table = Table::from_csv(text);
        assert_eq!(table.columns, ["Name", "Note", "N"]);
        assert_eq!(
            table.rows,
            [["a \"b\"", "two\nlines", "3"], [" x ", "", ""]]
        );
    }

    #[test]
    fn uneven_rows_and_broken_text_still_make_a_table() {
        let table = Table::from_csv("A,B\n1\n1,2,3");
        assert_eq!(table.columns, ["A", "B", ""]);
        assert_eq!(table.rows, [["1", "", ""], ["1", "2", "3"]]);
        assert_eq!(Table::from_csv(" \n\n"), Table::default());
        assert_eq!(
            Table::from_csv("A\n\"never closed").rows,
            [["never closed"]]
        );
        assert_eq!(Table::from_csv("5\" wheel,B").columns, ["5\" wheel", "B"]);
    }

    #[test]
    fn a_column_of_numbers_can_have_gaps_but_not_words() {
        let table = Table::from_csv("A,B,C\n1,x,\n,2,\n-2.5e3,3,");
        assert!(table.is_numbers(0));
        assert!(!table.is_numbers(1));
        assert!(!table.is_numbers(2), "nothing in it");
    }

    #[test]
    fn structs_inside_structs_are_columns_of_their_own() {
        let node = |children: Vec<(&str, Shown)>| Shown::Node {
            summary: String::new(),
            children: children.into_iter().map(|(n, s)| (n.into(), s)).collect(),
        };
        let leaf = |text: &str| Shown::Leaf(text.into());
        let list = node(vec![("[0]", leaf("7")), ("[1]", leaf("8"))]);
        let arm = node(vec![("tip", node(vec![("x", leaf("1"))])), ("list", list)]);
        let table = Table::from_structs(&[("[0]".into(), arm)]);
        assert_eq!(table.columns, ["#", "tip.x", "list[0]", "list[1]"]);
        assert_eq!(table.rows, [["0", "1", "7", "8"]]);
        assert_eq!(Table::from_structs(&[]), Table::default());
    }
}
