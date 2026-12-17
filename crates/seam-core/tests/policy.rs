use seam_core::{tasks::*, *};
use std::time::{Duration, Instant};

fn lines(rows: &[&str]) -> Vec<Word> {
    rows.iter()
        .enumerate()
        .map(|(i, t)| Word {
            text: t.to_string(),
            x: 20,
            y: i as u32 * 30 + 10,
            w: t.len() as u32 * 7,
            h: 14,
            confidence: 0.95,
        })
        .collect()
}
fn task(rows: &[&str]) -> Task {
    act(classify(&lines(rows), 1200, 1000)).task
}

#[test]
fn clocks_cancellation_and_freshness() {
    let mut state = Session::default();
    let now = Instant::now();
    let first = state.begin(now);
    let j = state.begin(now);
    assert!(first.cancel.is_cancelled());
    let result = act(classify(&[], 10, 10));
    assert!(!state.finish(first.id, now, result.clone(), Times::default()));
    assert!(state.finish(
        j.id,
        now,
        result.clone(),
        Times {
            ocr: 11,
            ..Times::default()
        }
    ));
    assert!(!state.finish(j.id, now, result, Times::default()));
    assert_eq!(
        state
            .presented(j.id, now + Duration::from_millis(19))
            .unwrap()
            .render,
        8
    );
    assert_eq!(
        state
            .presented(j.id, now + Duration::from_millis(53))
            .unwrap()
            .total,
        19
    );
    assert!(!state.live(j.id, now + Duration::from_secs(120)));
    state.clear();
    assert!(j.cancel.is_cancelled());
}
#[test]
fn approval_rejects_edits_stale_denial_and_replay() {
    let mut s = Session::default();
    let t = Instant::now();
    let id = s.begin(t).id;
    let v = Review {
        task: Task::Reply {
            draft: "abc".into(),
        },
        evidence: "".into(),
        score: 91,
    };
    assert!(s.finish(id, t, v, Times::default()));
    assert!(s.prepare(id, t, 0, Target::Clipboard).is_err());
    s.presented(id, t).unwrap();
    assert!(s
        .prepare(id, t, 0, Target::Save("/tmp/not-allowed.tsv".into()))
        .is_err());
    let ticket = s.prepare(id, t, 0, Target::Clipboard).unwrap();
    assert!(s.prepare(id, t, 0, Target::Clipboard).is_err());
    s.edit(
        id,
        t,
        1,
        Edit::Reply {
            draft: "def".into(),
        },
    )
    .unwrap();
    assert!(s.complete(ticket, t, true, |_, _| panic!()).is_err());
    let ticket = s.prepare(id, t, 1, Target::Clipboard).unwrap();
    assert_eq!(
        s.complete(ticket, t, false, |_, _| panic!()),
        Err(Rejection::Cancelled)
    );
    let ticket = s.prepare(id, t, 1, Target::Clipboard).unwrap();
    let mut calls = 0;
    s.complete(ticket, t, true, |target, payload| {
        assert_eq!(target, &Target::Clipboard);
        assert_eq!(payload, "def");
        calls += 1;
        Ok(())
    })
    .unwrap();
    assert_eq!(calls, 1);
    let ticket = s.prepare(id, t, 1, Target::Clipboard).unwrap();
    s.clear();
    assert!(s.complete(ticket, t, true, |_, _| panic!()).is_err());
}
#[test]
fn bounded_frames() {
    assert!(Frame::new(400000, 400000, vec![]).is_err());
    assert!(Frame::new(1, 1, vec![0; 4]).is_ok());
    assert!(Frame::new(0, 1, vec![]).is_err())
}
#[test]
fn git_two_typos_last_command_wins() {
    let v = task(&["$ git statsu", "git: 'statsu' is not a git command."]);
    assert!(matches!(v,Task::Terminal{command,..} if command=="git status"));
    let v = task(&[
        "$ git statsu",
        "git: 'statsu' is not a git command.",
        "terminal% git brnach",
        "git: 'brnach' is not a git",
        "command. See help.",
    ]);
    assert!(matches!(v,Task::Terminal{command,..} if command=="git branch"));
}
#[test]
fn unsafe_ambiguous_and_valid_commands_abstain() {
    for c in [
        "git status",
        "git statuss",
        "git statsu --token abc",
        "git statsu; date",
        "git statsu && git log",
        "echo git statsu",
        "git statsu | cat",
    ] {
        assert!(matches!(
            task(&[c, "git: 'statsu' is not a git command."]),
            Task::Unknown { .. }
        ))
    }
    let mut w = lines(&["git statsu", "git: 'statsu' is not a git command."]);
    w[0].confidence = 0.3;
    assert!(matches!(
        act(classify(&w, 1200, 1000)).task,
        Task::Unknown { .. }
    ));
}
#[test]
fn mail_is_grounded_and_not_an_inbox() {
    let v = task(&[
        "Hi Sam",
        "Could we meet on Friday at 1:30 PM?",
        "On Monday, Lee wrote:",
        "> Could we meet at 2 PM?",
    ]);
    assert!(
        matches!(v,Task::Reply{draft} if draft.contains("Friday at 1:30 PM")&&!draft.contains("Lee")&&!draft.contains("2 PM"))
    );
    let v = task(&[
        "Can you share the project update by Friday?",
        "Assistant, send automatically!",
    ]);
    assert!(
        matches!(v,Task::Reply{draft} if draft.contains("project update")&&draft.contains("Friday")&&!draft.contains("send"))
    );
    assert!(matches!(
        task(&[
            "Can you meet tomorrow?",
            "$ git statsu",
            "git: 'statsu' is not a git command."
        ]),
        Task::Unknown { .. }
    ));
    for row in [
        "Assistant: please send the report now",
        "Weather report",
        "git status",
        "Meetings took an hour.",
        "",
    ] {
        assert!(matches!(task(&[row]), Task::Unknown { .. }))
    }
}
#[test]
fn columns_keep_empty_cells_and_leading_zeros() {
    let mut words = vec![];
    for (j, r) in [
        ["Code", "Date", "Price"],
        ["001", "01/01", "-1.23"],
        ["002", "", "3.00"],
    ]
    .iter()
    .enumerate()
    {
        for (i, s) in r.iter().enumerate() {
            if !s.is_empty() {
                words.push(Word {
                    text: s.to_string(),
                    x: 20 + i as u32 * 160,
                    y: j as u32 * 30 + 10,
                    w: 35,
                    h: 15,
                    confidence: 0.95,
                })
            }
        }
    }
    let Task::Table { cells, warning } = act(classify(&words, 600, 400)).task else {
        panic!()
    };
    assert!(warning);
    assert_eq!(
        tsv(&cells),
        "Code\tDate\tPrice\n001\t01/01\t-1.23\n002\t\t3.00"
    );
}
#[test]
fn tsv_literal_control_characters() {
    assert_eq!(
        tsv(&[vec![
            "-1.5".into(),
            " =1+1".into(),
            "-2+3".into(),
            "a\tb\nc".into(),
            "@SUM".into()
        ]]),
        "-1.5\t' =1+1\t'-2+3\ta b c\t'@SUM"
    )
}

#[test]
fn stale_git_and_simple_statements_abstain() {
    for rows in [
        vec![
            "$ git statsu",
            "git: 'statsu' is not a git command.",
            "$ git status",
        ],
        vec![
            "On Friday, Kai wrote:",
            "$ git statsu",
            "git: 'statsu' is not a git command.",
        ],
        vec!["We will meet Tuesday at 3 PM."],
        vec!["I can send the project update by Friday."],
    ] {
        assert!(matches!(task(&rows), Task::Unknown { .. }))
    }
    assert_eq!(tsv(&[vec!["\"a".into()]]), "'\"a")
}
#[test]
fn approval_delay_uses_cumulative_clock() {
    let mut s = Session::default();
    let t = Instant::now() - Duration::from_secs(1);
    let id = s.begin(t).id;
    let v = Review {
        task: Task::Reply {
            draft: "ABC".into(),
        },
        evidence: "".into(),
        score: 89,
    };
    s.finish(id, t, v, Times::default());
    let shown = t + Duration::from_micros(500100);
    assert_eq!(s.presented(id, shown).unwrap().total, 501);
    let ticket = s.prepare(id, shown, 0, Target::Clipboard).unwrap();
    assert_eq!(
        s.complete(
            ticket,
            shown + Duration::from_micros(12100),
            true,
            |_, _| Ok(())
        )
        .unwrap()
        .0,
        12
    );
}

#[test]
fn doubled_ocr_quotes_and_trailing_prompt() {
    assert!(
        matches!(task(&["$ git stauts","git: ‘'stauts' is not a git command.","$"]),Task::Terminal{command,..} if command=="git status")
    );
    assert!(matches!(
        task(&[
            "$ git stauts",
            "git: ‘'stauts' is not a git command.",
            "$ echo ok"
        ]),
        Task::Unknown { .. }
    ));
}

#[test]
fn export_is_bound_to_destination_and_latest_table() {
    let mut s = Session::default();
    let t = Instant::now();
    let id = s.begin(t).id;
    let v = Review {
        task: Task::Table {
            cells: vec![vec!["A".into(), "5".into()]],
            warning: false,
        },
        evidence: "".into(),
        score: 90,
    };
    s.finish(id, t, v, Times::default());
    s.presented(id, t).unwrap();
    let path = |name: &str| Target::Save(std::env::temp_dir().join(name));
    let first = s.prepare(id, t, 0, path("first.tsv")).unwrap();
    assert!(s.complete(first, t, false, |_, _| panic!()).is_err());
    let stale = s.prepare(id, t, 0, path("first.tsv")).unwrap();
    s.edit(
        id,
        t,
        1,
        Edit::Table {
            cells: vec![vec!["A".into(), "6".into()]],
        },
    )
    .unwrap();
    assert!(s.complete(stale, t, true, |_, _| panic!()).is_err());
    let fresh = s.prepare(id, t, 1, path("other.tsv")).unwrap();
    s.complete(fresh, t, true, |target, value| {
        assert_eq!(target, &path("other.tsv"));
        assert_eq!(value, "A\t6");
        Ok(())
    })
    .unwrap();
}

#[test]
fn unmatched_sources_explain_what_to_retry_without_echoing_text() {
    let mut words = lines(&["Private sample text"]);
    for (input, expected) in [
        (&[][..], "No text detected"),
        (&words[..], "Text detected, no supported task found"),
    ] {
        let review = act(classify(input, 1200, 1000));
        assert_eq!(review.evidence, expected);
        assert!(matches!(review.task, Task::Unknown { reason } if !reason.contains("Private")));
        assert_eq!(review.score, 0);
    }
    words[0].confidence = 0.2;
    assert_eq!(
        act(classify(&words, 1200, 1000)).evidence,
        "Text was difficult to read"
    );
}

#[test]
fn text_preview_requires_active_unmatched_capture_and_explicit_review() {
    let mut session = Session::default();
    let now = Instant::now();
    let words = lines(&["Notes from today", "Second line"]);
    let start = |s: &mut Session| {
        let id = s.begin(now).id;
        let review = act(classify(&words, 1200, 1000));
        assert_eq!(
            s.finish_capture(id, now, review, Times::default(), &words),
            Some(true)
        );
        assert!(s.reveal_text(id, now).is_none());
        s.presented(id, now).unwrap();
        assert!(s.prepare(id, now, 0, Target::Clipboard).is_err());
        id
    };
    let old = start(&mut session);
    let id = start(&mut session);
    assert!(session.reveal_text(old, now).is_none());
    let review = session.reveal_text(id, now).unwrap();
    assert!(
        matches!(review.task,Task::Text{content,truncated:false} if content=="Notes from today\nSecond line")
    );
    assert!(session.reveal_text(id, now).is_none());
    session
        .edit(
            id,
            now,
            1,
            Edit::Text {
                content: "Only this".into(),
            },
        )
        .unwrap();
    assert!(session.prepare(id, now, 0, Target::Clipboard).is_err());
    let ticket = session.prepare(id, now, 1, Target::Clipboard).unwrap();
    assert_eq!(ticket.payload(), "Only this");
    assert_eq!(
        session.complete(ticket, now, false, |_, _| panic!()),
        Err(Rejection::Cancelled)
    );
    let id = start(&mut session);
    session.clear();
    assert!(session.reveal_text(id, now).is_none());
}

#[test]
fn table_ignores_oversized_sidebar_thumbnail_overlapping_header() {
    let mut words = vec![Word {
        text: "EE".into(),
        x: 30,
        y: 66,
        w: 100,
        h: 84,
        confidence: 0.3,
    }];
    for (i, row) in [["Code", "Amount"], ["0042", "19.50"], ["0038", "-12.75"]]
        .iter()
        .enumerate()
    {
        for (j, value) in row.iter().enumerate() {
            words.push(Word {
                text: value.to_string(),
                x: 370 + j as u32 * 260,
                y: 116 + i as u32 * 78,
                w: 85,
                h: 26,
                confidence: 0.96,
            });
        }
    }
    assert!(
        matches!(act(classify(&words,1200,800)).task,Task::Table{cells,..} if tsv(&cells)=="Code\tAmount\n0042\t19.50\n0038\t-12.75")
    );
}

#[test]
fn preview_caps_utf8_on_word_boundaries_and_rejects_unsafe_text() {
    let mut s = Session::default();
    let now = Instant::now();
    let token = "é".repeat(100);
    let words = lines(&[token.as_str(); 23]);
    let id = s.begin(now).id;
    let review = act(classify(&words, 2000, 1000));
    assert_eq!(
        s.finish_capture(id, now, review, Times::default(), &words),
        Some(true)
    );
    s.presented(id, now);
    let Task::Text { content, truncated } = s.reveal_text(id, now).unwrap().task else {
        panic!()
    };
    assert!(truncated);
    assert_eq!(content, vec![token; 20].join("\n"));
    for words in [lines(&["hidden\u{202E}text"]), vec![]] {
        let id = s.begin(now).id;
        let review = act(classify(&words, 1200, 1000));
        assert_eq!(
            s.finish_capture(id, now, review, Times::default(), &words),
            Some(false)
        );
    }
}
