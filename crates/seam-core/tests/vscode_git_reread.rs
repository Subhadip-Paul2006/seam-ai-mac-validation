use seam_core::{
    tasks::{act, classify, vscode_git_reread},
    Task, Word,
};
fn w(x: u32, y: u32, width: u32, h: u32, confidence: f32, text: &str) -> Word {
    Word {
        x,
        y,
        w: width,
        h,
        confidence,
        text: text.into(),
    }
}
fn original() -> Vec<Word> {
    let mut v = vec![
        w(107, 352, 9, 10, 0.27, "@"),
        w(125, 352, 18, 10, 0.93, "PS"),
        w(154, 350, 349, 14, 0.68, r"D:\Synthetic\Project>"),
        w(514, 352, 29, 13, 0.93, "git"),
        w(555, 352, 59, 10, 0.92, "statsu"),
        w(625, 354, 67, 8, 0.22, "--short"),
    ];
    for (i, token) in ["git:", "'statsu'", "is", "not", "a", "git", "command."]
        .iter()
        .enumerate()
    {
        v.push(w(125 + i as u32 * 80, 372, 30, 12, 0.92, token));
    }
    v.extend([
        w(105, 448, 38, 18, 0.12, "Qs"),
        w(154, 450, 349, 14, 0.41, r"D:\Synthetic\Project>"),
        w(513, 447, 10, 20, 0.92, "[]"),
    ]);
    v
}
fn reread(flag: &str) -> Vec<Word> {
    vec![
        w(11, 10, 58, 23, 0.94, "git"),
        w(90, 11, 118, 20, 0.93, "statsu"),
        w(235, 10, 134, 22, 0.80, flag),
    ]
}
fn fresh() -> Vec<Word> {
    vec![
        w(4, 12, 37, 20, 0.93, "PS"),
        w(63, 8, 698, 28, 0.62, r"D:\Synthetic\Project>"),
        w(780, 1, 20, 42, 0.89, "[]"),
    ]
}
fn task(words: &[Word]) -> Task {
    act(classify(words, 1643, 992)).task
}
#[test]
fn geometry_gates_reread_and_preserves_flag() {
    let captured = original();
    assert!(matches!(task(&captured), Task::Unknown { .. }));
    let plan = vscode_git_reread(&captured, 1643, 992, true).unwrap();
    assert!(plan.bounds[0] > captured[0].x && plan.bounds[2] < 750);
    let fixed = plan
        .reconcile(&captured, &reread("--short"), &fresh())
        .unwrap();
    assert!(matches!(task(&fixed),Task::Terminal{command,..} if command=="git status --short"));
    assert!(plan
        .reconcile(&captured, &reread("--long"), &fresh())
        .is_none());
    let mut uncertain = reread("--short");
    uncertain.last_mut().unwrap().confidence = 0.59;
    assert!(plan.reconcile(&captured, &uncertain, &fresh()).is_none());
}
#[test]
fn rejects_quoted_mismatch_and_newer_command() {
    let mut quoted = original();
    quoted[0].text = ">".into();
    let mut wide = original();
    wide[0].w = 35;
    let mut wrong = original();
    wrong[7].text = "'sttaus'".into();
    let mut stale = original();
    stale.pop();
    stale.extend([
        w(513, 452, 30, 11, 0.93, "git"),
        w(553, 452, 30, 11, 0.93, "log"),
    ]);
    let mut decorated = stale.clone();
    let n = decorated.len() - 4;
    decorated[n].text = "PS".into();
    decorated.push(w(91, 452, 8, 10, 0.90, "@"));
    let mut no_fresh = original();
    no_fresh.truncate(no_fresh.len() - 3);
    for words in [quoted, wide, wrong, stale, decorated, no_fresh] {
        assert!(vscode_git_reread(&words, 1643, 992, true).is_none());
    }
}
#[test]
fn keeps_competing_evidence_in_the_full_frame() {
    let mut words = original();
    for (row, values) in [
        ["Name", "Code", "Amount"],
        ["Alex", "0025", "42.15"],
        ["Ari", "0098", "10.00"],
    ]
    .iter()
    .enumerate()
    {
        for (col, value) in values.iter().enumerate() {
            words.push(w(
                170 + 300 * col as u32,
                620 + 30 * row as u32,
                43,
                15,
                0.99,
                value,
            ));
        }
    }
    let plan = vscode_git_reread(&words, 1643, 992, true).unwrap();
    let fixed = plan
        .reconcile(&words, &reread("--short"), &fresh())
        .unwrap();
    assert_eq!(
        act(classify(&fixed, 1643, 992)).evidence,
        "Multiple possible tasks"
    );
}

#[test]
fn repairs_exact_editor_toolbar_without_ignoring_real_quote_lines() {
    let mut captured = original();
    for (i, name) in ["Problems", "Output", "Terminal", "Ports"]
        .iter()
        .enumerate()
    {
        captured.push(w(10 + 72 * i as u32, 271, 54, 12, 0.9, name));
    }
    captured.extend([
        w(80, 308, 8, 10, 0.75, ">"),
        w(111, 308, 6, 10, 0.7, "\\"),
        w(124, 308, 52, 10, 0.98, "Terminal"),
    ]);
    let plan = vscode_git_reread(&captured, 1643, 992, true).unwrap();
    let fixed = plan
        .reconcile(&captured, &reread("--short"), &fresh())
        .unwrap();
    assert!(
        matches!(task(&fixed), Task::Terminal { command, .. } if command == "git status --short")
    );

    // The unrelated quote remains intact and refuses a correction.
    captured.extend([
        w(120, 329, 8, 10, 0.95, ">"),
        w(135, 329, 90, 11, 0.96, "quoted"),
    ]);
    let plan = vscode_git_reread(&captured, 1643, 992, true).unwrap();
    let fixed = plan
        .reconcile(&captured, &reread("--short"), &fresh())
        .unwrap();
    assert!(matches!(task(&fixed), Task::Unknown { .. }));
}

#[test]
fn merged_lightbulb_needs_fresh_pixel_proof_and_vscode_owner() {
    let mut captured = original();
    let n = captured.len();
    captured[n - 3].text = "QPS".into();
    captured[n - 1].text = "fj".into();
    captured.push(w(18, 441, 11, 19, 0.21, "a"));
    assert!(vscode_git_reread(&captured, 1643, 992, false).is_none());
    let plan = vscode_git_reread(&captured, 1643, 992, true).unwrap();
    assert!(plan
        .reconcile(&captured, &reread("--short"), &fresh())
        .is_some());
    let mut not_a_caret = fresh();
    not_a_caret.last_mut().unwrap().text = "fj".into();
    assert!(plan
        .reconcile(&captured, &reread("--short"), &not_a_caret)
        .is_none());
    let mut newer = fresh();
    newer.pop();
    newer.extend([
        w(780, 9, 58, 20, 0.92, "git"),
        w(849, 9, 58, 20, 0.93, "log"),
    ]);
    assert!(plan
        .reconcile(&captured, &reread("--short"), &newer)
        .is_none());
}

#[test]
fn separated_tabs_and_pixel_verified_single_cursor_remain_bounded() {
    let mut captured = original();
    captured.last_mut().unwrap().text = "fj".into();
    for (x, y, h, label) in [
        (10, 271, 10, "Problems"),
        (82, 267, 12, "Output"),
        (154, 271, 10, "'Terminal"),
        (226, 267, 12, "--Ports"),
    ] {
        captured.push(w(x, y, 50, h, 0.89, label));
    }
    captured.extend([
        w(80, 308, 8, 10, 0.75, ">"),
        w(111, 308, 6, 10, 0.70, "\\"),
        w(124, 308, 52, 10, 0.98, "Terminal"),
    ]);
    let plan = vscode_git_reread(&captured, 1643, 992, true).unwrap();
    let mut reread_fresh = fresh();
    reread_fresh.last_mut().unwrap().text = "Jj".into();
    assert!(plan
        .reconcile(&captured, &reread("--short"), &reread_fresh)
        .is_none());
    let fixed = plan
        .reconcile_with_verified_cursor(&captured, &reread("--short"), &reread_fresh, true)
        .unwrap();
    assert!(
        matches!(task(&fixed), Task::Terminal { command, .. } if command == "git status --short")
    );
    reread_fresh.push(w(850, 12, 30, 20, 0.91, "git"));
    assert!(plan
        .reconcile_with_verified_cursor(&captured, &reread("--short"), &reread_fresh, true)
        .is_none());
    assert!(vscode_git_reread(&captured, 1643, 992, false).is_none());
}
