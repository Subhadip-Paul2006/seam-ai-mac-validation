//! No training or app-name signals. Synthetic held-out words only.
use seam_core::{
    tasks::{act, classify},
    Task, Word,
};
use std::time::Instant;
fn read(rows: &[&str], score: f32) -> Task {
    let mut words = vec![];
    for (r, row) in rows.iter().enumerate() {
        for (col, s) in row.split('|').enumerate() {
            if s.is_empty() {
                continue;
            }
            words.push(Word {
                text: s.into(),
                x: 10 + col as u32 * 200,
                y: r as u32 * 28 + 5,
                w: s.len() as u32 * 6,
                h: 16,
                confidence: score,
            })
        }
    }
    let start = Instant::now();
    let route = classify(&words, 1080, 700);
    println!("route only: {} microseconds", start.elapsed().as_micros());
    act(route).task
}
#[test]
fn table_warns_when_an_incompatible_row_truncates_the_preview() {
    let rows = ["SKU|Units|Total", "091|4|12.20", "214|2|-4.10"];
    let with_footer = [rows[0], rows[1], rows[2], "Page 1"];
    assert!(matches!(
        read(&with_footer, 0.97),
        Task::Table { cells, warning: false } if cells.len() == 3
    ));
    let with_unmatched_cells = [rows[0], rows[1], rows[2], "321|5|4.10|10"];
    assert!(matches!(
        read(&with_unmatched_cells, 0.97),
        Task::Table { cells, warning: true } if cells.len() == 3
    ));
}

#[test]
fn reply_does_not_borrow_an_unrelated_time_from_the_next_sentence() {
    assert!(matches!(
        read(&["Please send the report. Our office closes at 5 PM."], 0.97),
        Task::Reply { draft } if draft.contains("When do you need it?") && !draft.contains("5 PM")
    ));
    assert!(matches!(
        read(&["Could you send the report by 5 p.m.? We open at 9 AM."], 0.97),
        Task::Reply { draft } if draft.contains("5 p.m") && !draft.contains("9 AM")
    ));
}

fn inventory_with_right_edges(second_right: u32) -> Task {
    let rows = [
        vec![(20, "Invoice ID"), (515, "Reviewed date"), (1008, "Amount")],
        vec![(20, "00017"), (515, "2026-11-03"), (1410, "1,230.50")],
        vec![(20, "00308"), (second_right, "-42.75")],
        vec![(20, "00906"), (515, "2026-11-08"), (1445, "0.00")],
        vec![(20, "Notes: missing dates are intentional.")],
    ];
    let words = rows
        .iter()
        .enumerate()
        .flat_map(|(r, row)| {
            row.iter().map(move |&(x, text)| Word {
                text: text.into(),
                x,
                y: 20 + r as u32 * 42,
                w: match text {
                    "1,230.50" => 71,
                    "-42.75" => 53,
                    "0.00" => 36,
                    _ => text.len() as u32 * 10,
                },
                h: 15,
                confidence: 0.96,
            })
        })
        .collect::<Vec<_>>();
    act(classify(&words, 1500, 400)).task
}

#[test]
fn right_aligned_amounts_keep_headers_blanks_and_literal_values() {
    let Task::Table { cells, warning } = inventory_with_right_edges(1427) else {
        panic!("expected aligned inventory preview");
    };
    assert!(warning, "an inferred edge must be marked for review");
    assert_eq!(cells[0], ["Invoice ID", "Reviewed date", "Amount"]);
    assert_eq!(cells[1], ["00017", "2026-11-03", "1,230.50"]);
    assert_eq!(cells[2], ["00308", "", "-42.75"]);
    assert_eq!(cells[3], ["00906", "2026-11-08", "0.00"]);
    assert_eq!(cells.len(), 4, "the note is not table data");
    assert!(matches!(
        inventory_with_right_edges(1350),
        Task::Unknown { .. }
    ));
    assert_eq!(
        seam_core::tasks::tsv(&[vec![
            "-1,234.50".into(),
            "-1,2".into(),
            "-1+2".into(),
            " =SUM(A1)".into()
        ]]),
        "-1,234.50\t'-1,2\t'-1+2\t' =SUM(A1)"
    );
}

#[test]
fn heldout() {
    assert!(
        matches!(read(&["Browser tab: build help","user@host% git dif","git: 'dif' is not a git command."],0.94),Task::Terminal{command,..} if command=="git diff")
    );
    assert!(
        matches!(read(&["Invoices","SKU|Units|Total","091|4|12.20","214||-4.10","Page 1"],0.97),Task::Table{cells,..} if cells.len()==3)
    );
    assert!(
        matches!(read(&["Hi Mira","Are you available on Thursday at 11 AM?","> git statsu"],0.96),Task::Reply{draft} if draft.contains("Thursday at 11 AM"))
    );
    for input in [
        vec![],
        vec!["Overview of the plan."],
        vec![
            "Subject: example",
            "$ git brach",
            "git: 'brach' is not a git command.",
        ],
        vec!["Could we meet?", "Can you share the slides?"],
        vec!["On Monday, Jen wrote:", "Could you meet at 4 PM?"],
    ] {
        assert!(matches!(read(&input, 0.9), Task::Unknown { .. }));
    }
    assert!(matches!(
        read(&["SKU|Units|Total", "091|4|12.20", "214||-4.10"], 0.31),
        Task::Unknown { .. }
    ));
}

#[test]
fn chrome_and_toolbar_icons_do_not_hide_legible_reply_or_table() {
    let mut reply_words = vec![
        Word {
            text: ">".into(),
            x: 10,
            y: 10,
            w: 10,
            h: 14,
            confidence: 0.25,
        },
        Word {
            text: "|".into(),
            x: 40,
            y: 10,
            w: 4,
            h: 14,
            confidence: 0.2,
        },
    ];
    for i in 0..20 {
        reply_words.push(Word {
            text: "o".into(),
            x: 70 + i * 20,
            y: 10,
            w: 10,
            h: 14,
            confidence: 0.3,
        });
    }
    for (r, line) in [
        "Hi Lee,",
        "Could we meet on Tuesday at 3 PM?",
        "Thanks,",
        "Alex",
    ]
    .iter()
    .enumerate()
    {
        let mut x = 60;
        for tok in line.split_whitespace() {
            let w = tok.len() as u32 * 8;
            reply_words.push(Word {
                text: tok.into(),
                x,
                y: 80 + r as u32 * 30,
                w,
                h: 16,
                confidence: 0.96,
            });
            x += w + 8;
        }
    }
    assert!(matches!(
        act(classify(&reply_words, 1200, 700)).task,
        Task::Reply { draft } if draft.contains("Tuesday at 3 PM")
    ));

    let mut table_words = reply_words[..22].to_vec();
    for (r, row) in [
        ["Code", "Date", "Amount"],
        ["0042", "2026-02-24", "19.50"],
        ["0038", "", "-12.75"],
    ]
    .iter()
    .enumerate()
    {
        for (c, cell) in row.iter().enumerate() {
            if !cell.is_empty() {
                table_words.push(Word {
                    text: (*cell).into(),
                    x: 40 + c as u32 * 200,
                    y: 100 + r as u32 * 32,
                    w: cell.len() as u32 * 8,
                    h: 16,
                    confidence: 0.96,
                });
            }
        }
    }
    assert!(matches!(
        act(classify(&table_words, 1200, 700)).task,
        Task::Table { cells, .. } if cells.len() == 3
    ));
}
