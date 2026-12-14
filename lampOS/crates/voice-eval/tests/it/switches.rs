//! `docs/switches.md`'s counts, worked out from its rows (the first builder,
//! #705, 18 October 07:28). The page keeps no count by hand, so two pull
//! requests that each add a switch never touch the same line; each row says
//! how it is counted, and this fails on a row that doesn't.
//!
//! To see the counts: `cargo test -p lamp-voice-eval --test it switches:: -- --nocapture`.

const PAGE: &str = include_str!("../../../../docs/switches.md");

/// The page's four tables, by the start of their headings, and the counts'
/// name for each.
const TABLES: [(&str, &str); 4] = [
    ("## The voice: hearing", "Voice: hearing, turns, ring"),
    (
        "## The voice: tasks",
        "Voice: tasks, memory, schedule, skills, looks",
    ),
    ("## The voice's own flags", "Voice: its own flags"),
    ("## The other parts", "Other parts"),
];

/// What a row's **Counted as** may say, and what each counts as.
const COUNTED: [(&str, &str); 5] = [
    ("on", "On already, or right at its default"),
    ("now", "Proposed to turn on now"),
    ("until", "Off until its named lamp check"),
    ("off", "Stays off (diagnostic, turned down, or not needed)"),
    ("setting", "A setting, not a behaviour"),
];

struct Row<'a> {
    name: &'a str,
    table: usize,
    counted: usize,
}

fn cells(line: &str) -> Vec<&str> {
    line.trim()
        .trim_start_matches('|')
        .trim_end_matches('|')
        .split('|')
        .map(str::trim)
        .collect()
}

/// Every switch row of the four tables, each with its table and how it is
/// counted. Panics, naming the line, on a row whose cells don't match its
/// header or whose **Counted as** isn't one of [`COUNTED`].
fn rows(page: &str) -> Vec<Row<'_>> {
    let mut rows = Vec::new();
    let mut table = None;
    let mut header: Option<Vec<&str>> = None;
    let mut seen = [false; 4];
    for (number, line) in page
        .lines()
        .enumerate()
        .map(|(index, line)| (index + 1, line))
    {
        let line = line.trim();
        if line.starts_with("## ") {
            table = TABLES
                .iter()
                .position(|(heading, _)| line.starts_with(heading));
            header = None;
            continue;
        }
        // Markdown permits leading spaces and omitting the outer pipes.
        if !line.contains('|') {
            continue;
        }
        let line_cells = cells(line);
        let Some(table) = table else {
            let last = line_cells.last().unwrap();
            assert!(
                *last != "Counted as" && !COUNTED.iter().any(|(word, _)| word == last),
                "switches.md:{number}: counted row outside the register"
            );
            continue;
        };
        let Some(header) = header.as_ref() else {
            assert_eq!(
                line_cells.last(),
                Some(&"Counted as"),
                "switches.md:{number}: the table's last column is Counted as"
            );
            header = Some(line_cells);
            seen[table] = true;
            continue;
        };
        if line_cells
            .iter()
            .all(|cell| cell.len() >= 3 && cell.bytes().all(|byte| byte == b'-'))
        {
            continue;
        }
        assert_eq!(
            line_cells.len(),
            header.len(),
            "switches.md:{number}: {} has {} cells, its table {}",
            line_cells[0],
            line_cells.len(),
            header.len()
        );
        let said = line_cells[line_cells.len() - 1];
        let counted = COUNTED
            .iter()
            .position(|(word, _)| *word == said)
            .unwrap_or_else(|| {
                panic!(
                    "switches.md:{number}: {} is counted as {said:?}, not one of {:?}",
                    line_cells[0],
                    COUNTED.map(|(word, _)| word)
                )
            });
        rows.push(Row {
            name: line_cells[0],
            table,
            counted,
        });
    }
    for (index, (heading, _)) in TABLES.iter().enumerate() {
        assert!(seen[index], "switches.md: no table under {heading:?}");
    }
    rows
}

#[test]
fn every_switch_says_how_it_is_counted() {
    let rows = rows(PAGE);
    for (index, (heading, _)) in TABLES.iter().enumerate() {
        assert!(
            rows.iter().any(|row| row.table == index),
            "switches.md: the table under {heading:?} has no switches"
        );
    }
}

#[test]
fn the_counts_by_table_and_in_all() {
    let rows = rows(PAGE);
    let count = |table: Option<usize>, counted: usize| {
        rows.iter()
            .filter(|row| row.counted == counted && table.is_none_or(|table| row.table == table))
            .count()
    };
    println!("{} switches:\n", rows.len());
    let names: Vec<&str> = TABLES.iter().map(|(_, name)| *name).collect();
    println!("| | {} | All |", names.join(" | "));
    println!("|---|{}---|", "---|".repeat(TABLES.len()));
    for (counted, (_, meaning)) in COUNTED.iter().enumerate() {
        let by_table: Vec<String> = (0..TABLES.len())
            .map(|table| count(Some(table), counted).to_string())
            .collect();
        println!(
            "| {meaning} | {} | **{}** |",
            by_table.join(" | "),
            count(None, counted)
        );
    }
    let total: usize = (0..COUNTED.len()).map(|counted| count(None, counted)).sum();
    assert_eq!(total, rows.len());
}

fn waiting(page: &str) -> Vec<&str> {
    rows(page)
        .into_iter()
        .filter(|row| COUNTED[row.counted].0 == "until")
        .map(|row| row.name)
        .collect()
}

// Match each first cell once. A removal cannot pay for a new name or a duplicate.
fn added_waiting<'a>(mut base: Vec<&str>, proposed: &[&'a str]) -> Vec<&'a str> {
    let mut added = Vec::new();
    for &name in proposed {
        if let Some(index) = base.iter().position(|&old| old == name) {
            base.swap_remove(index);
        } else {
            added.push(name);
        }
    }
    added
}

#[test]
fn waiting_rows_can_only_disappear() {
    // Train 1512. CI also lowers the ceiling on every merge.
    let proposed = waiting(PAGE);
    assert!(
        proposed.len() <= 185,
        "{} waiting rows exceed the initial ceiling of 185",
        proposed.len()
    );
    if let Some(path) = std::env::var_os("LAMPOS_SWITCHES_BASE") {
        let page = std::fs::read_to_string(path).expect("read base switches.md");
        let base = waiting(&page);
        let ceiling = base.len();
        let added = added_waiting(base, &proposed);
        assert!(
            added.is_empty(),
            "waiting rows must only decrease (base {ceiling}, proposed {}), new or renamed: {added:?}",
            proposed.len()
        );
    }
}

#[test]
fn waiting_comparison_rejects_replacements_duplicates_and_reopening_zero() {
    assert!(added_waiting(vec!["a", "b"], &["b", "a"]).is_empty());
    assert!(added_waiting(vec!["a", "b"], &["b"]).is_empty());
    assert_eq!(added_waiting(vec!["a", "b"], &["a", "c"]), ["c"]);
    assert_eq!(added_waiting(vec!["a", "b"], &["a", "a"]), ["a"]);
    assert!(added_waiting(vec![], &[]).is_empty());
    assert_eq!(added_waiting(vec![], &["a"]), ["a"]);
}

#[test]
fn waiting_counts_markdown_rows_with_or_without_outer_pipes() {
    // Independent of the live register, including when it reaches zero.
    let base = TABLES
        .map(|(heading, _)| format!("{heading}\n| Switch | Counted as |\n   |---|---|\n| A | on |"))
        .join("\n");
    for extra in [
        " | LAMP_EXTRA_WAIT_TEST | until |",
        "   | LAMP_EXTRA_WAIT_TEST | until |",
        "LAMP_EXTRA_WAIT_TEST | until",
    ] {
        let page = format!("{base}\n{extra}");
        assert_eq!(
            added_waiting(waiting(&base), &waiting(&page)),
            ["LAMP_EXTRA_WAIT_TEST"]
        );
    }
}

#[test]
#[should_panic(expected = "outside the register")]
fn waiting_rejects_another_table() {
    waiting(&format!(
        "{PAGE}\n ## Other\nSwitch | Counted as\n---|---\nX | until"
    ));
}

#[test]
#[should_panic(expected = "outside the register")]
fn waiting_rejects_a_stray_row() {
    waiting(&format!("{PAGE}\n## Other\n  | X | until |"));
}
