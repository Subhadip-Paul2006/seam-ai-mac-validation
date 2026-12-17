use seam_core::{
    tasks::{act, classify},
    Task, Word,
};

fn route(rows: &[&str]) -> Task {
    let words = rows
        .iter()
        .enumerate()
        .flat_map(|(row, line)| {
            let mut x = 20;
            line.split_whitespace().map(move |text| {
                let w = text.chars().count() as u32 * 8;
                let word = Word {
                    text: text.into(),
                    x,
                    y: 20 + row as u32 * 28,
                    w,
                    h: 15,
                    confidence: 0.96,
                };
                x += w + 7;
                word
            })
        })
        .collect::<Vec<_>>();
    act(classify(&words, 1200, 720)).task
}

#[test]
fn split_diagnostic_colon_preserves_matching_and_recency() {
    for (bad, corrected) in [
        ("statsu", "status"),
        ("sattus", "status"),
        ("remtoe", "remote"),
    ] {
        let prompt = format!("PS C:\\Demo Workspace> git {bad}");
        let diagnostic = format!("git : '{bad}' is not a git command. See 'git --help'.");
        assert!(matches!(
            route(&[&prompt, &diagnostic, r"PS C:\Demo Workspace>"]),
            Task::Terminal { command, .. } if command == format!("git {corrected}")
        ));
        for trailing in [r"PS C:\Demo Workspace> git version", "$ git log"] {
            assert!(matches!(
                route(&[&prompt, &diagnostic, trailing]),
                Task::Unknown { .. }
            ));
        }
    }
    for incompatible in ["$ git remote -v", "$ git haed", "$ git statsu && echo ok"] {
        assert!(matches!(
            route(&[incompatible, "git : 'statsu' is not a git command."]),
            Task::Unknown { .. }
        ));
    }
    assert!(matches!(
        route(&["$ git statsu", "git : 'statsu' is not"]),
        Task::Unknown { .. }
    ));
}

const ERROR: &str = "git: 'brahch' is not a git command.";
const PS: &str = r"PS C:\work> git brahch";
const SPLIT: &str = "sam@desk % git versoin";
const VERSION_ERROR: &str = "git: 'versoin' is not a git command.";

#[test]
fn windows_powershell_drive_prompts() {
    for prompt in [
        PS,
        r"PS D:\Release Work (2026)> git brahch",
        r"PS D:\পরীক্ষা> git brahch",
    ] {
        assert!(matches!(
            route(&[prompt, ERROR, r"PS C:\work>"]),
            Task::Terminal { command, .. } if command == "git branch"
        ));
    }
}

#[test]
fn ocr_powershell_marker_casing_preserves_pairing_and_fresh_prompt() {
    for marker in ["Ps", "ps", "pS"] {
        let command = format!(r"{marker} D:\Synthetic> git statsu");
        let prompt = format!(r"{marker} D:\Synthetic>");
        assert!(
            matches!(route(&["$ git remote -v", "origin example.invalid (fetch)", &command, "git: 'statsu' is not a git command. See 'git --help'.", &prompt]), Task::Terminal { command, .. } if command == "git status")
        );
        assert!(matches!(
            route(&[&command, "git: 'remtoe' is not a git command.", &prompt]),
            Task::Unknown { .. }
        ));
        let later = format!(r"{marker} D:\Synthetic> git remote -v");
        assert!(matches!(
            route(&[&command, "git: 'statsu' is not a git command.", &later]),
            Task::Unknown { .. }
        ));
    }
}

#[test]
fn separated_shell_markers() {
    for prompt in [SPLIT, "sam@desk $ git versoin"] {
        assert!(matches!(
            route(&[prompt, VERSION_ERROR, "sam@desk $"]),
            Task::Terminal { command, .. } if command == "git version"
        ));
    }
}

#[test]
fn quoted_or_embedded_prompt_still_abstains() {
    for rows in [
        vec![r"> PS C:\work> git brahch", ERROR],
        vec!["Subject: Screenshot of the test console", PS, ERROR],
        vec!["On Monday, Jo wrote:", PS, ERROR],
        vec![r"Instructions: PS C:\work> git brahch", ERROR],
        vec![r"Terminal PS C:\work> git brahch", ERROR],
        vec![r"PS \\server\shared> git brahch", ERROR],
        vec![r"PS C:\work & hello> git brahch", ERROR],
        vec![r#"PS C:\a"b> git brahch"#, ERROR],
        vec!["narrator > git brahch", ERROR],
        vec!["cat > git brahch", ERROR],
        vec!["not a prompt sam@desk % git versoin", VERSION_ERROR],
    ] {
        assert!(
            matches!(route(&rows), Task::Unknown { .. }),
            "unexpected route on {rows:?}"
        );
    }
}

#[test]
fn authority_remains_a_matching_diagnostic_and_one_safe_git_subcommand() {
    for rows in [
        vec![PS, "git: 'statsu' is not a git command."],
        vec![PS, "fatal: not a git repository."],
        vec![
            r"PS C:\work> git branch",
            "git: 'branch' is not a git command.",
        ],
        vec![r"PS C:\work> git brahch --all", ERROR],
        vec![r"PS C:\work> git brahch && echo done", ERROR],
        vec![r"PS C:\work> git brahch; echo done", ERROR],
        vec![r"PS C:\work> git brahch | echo done", ERROR],
        vec![r"PS C:\work> git brahch > results.txt", ERROR],
        vec![r"PS C:\work> git brahch < results.txt", ERROR],
        vec![r"PS C:\work> $ git brahch", ERROR],
        vec![r"PS C:\work> git pus", "git: 'pus' is not a git command."],
        vec!["sam@desk % git versoin --help", VERSION_ERROR],
        vec!["sam@desk % git versoin ; echo done", VERSION_ERROR],
        vec!["sam@desk % git versoin # comment", VERSION_ERROR],
        vec!["sam@desk % git versoin >/dev/null", VERSION_ERROR],
    ] {
        assert!(
            matches!(route(&rows), Task::Unknown { .. }),
            "unexpected route on {rows:?}"
        );
    }
}

#[test]
fn newer_prompted_commands_win_over_a_matching_older_error() {
    for later in [
        r"PS C:\work> git status",
        r"PS C:\work> git status --short",
        r"PS C:\work> Get-Date",
        "sam@desk % git status",
        "sam@desk % git status --short",
        "sam@desk % echo ready",
    ] {
        let rows = ["$ git brahch", ERROR, later];
        assert!(
            matches!(route(&rows), Task::Unknown { .. }),
            "unexpected route on {rows:?}"
        );
    }
}

#[test]
fn ordinary_terminal_examples_are_unchanged() {
    for prompt in ["git brahch", "$ git brahch", "root@desk:/tmp# git brahch"] {
        assert!(matches!(
            route(&[prompt, ERROR, "$"]),
            Task::Terminal { command, .. } if command == "git branch"
        ));
    }
}

#[test]
fn readable_git_pair_survives_unreadable_window_chrome() {
    let mut words = Vec::new();
    for (row, line) in [
        r"PS D:\Synthetic> git statsu",
        "git: 'statsu' is not a git command. See 'git --help'.",
        r"PS D:\Synthetic>",
    ]
    .iter()
    .enumerate()
    {
        let mut x = 20;
        for text in line.split_whitespace() {
            let w = text.len() as u32 * 8;
            words.push(Word {
                text: text.into(),
                x,
                y: 100 + row as u32 * 28,
                w,
                h: 15,
                confidence: 0.95,
            });
            x += w + 7;
        }
    }
    for i in 0..50 {
        words.push(Word {
            text: "icon".into(),
            x: 20 + i * 20,
            y: 20,
            w: 12,
            h: 12,
            confidence: 0.1,
        });
    }
    assert!(
        matches!(act(classify(&words, 1400, 720)).task, Task::Terminal { command, .. } if command == "git status")
    );
}

#[test]
fn latest_matching_pair_after_unrelated_git_check() {
    for bad in ["statsu", "sattus", "remtoe"] {
        let command = format!("$ git {bad}");
        let diagnostic = format!("git: '{bad}' is not a git command. See 'git --help'.");
        let expected = if bad == "remtoe" {
            "git remote"
        } else {
            "git status"
        };
        for prompt in ["$", r"PS D:\Synthetic>"] {
            assert!(
                matches!(route(&["$ git remote -v", "origin example.invalid (fetch)", &command, &diagnostic, prompt]), Task::Terminal { command, .. } if command == expected)
            );
        }
    }
}

#[test]
fn absent_mismatched_stale_and_incomplete_diagnostics_abstain() {
    for rows in [
        vec!["$ git statsu", "$"],
        vec![
            "$ git remote -v",
            "git: 'statsu' is not a git command.",
            "$",
        ],
        vec!["$ git haed", "git: 'statsu' is not a git command.", "$"],
        vec!["$ git statsu", "git: 'statsu' is not a git", "$"],
        vec![
            "$ git statsu",
            "git: 'statsu' is not a git command.",
            "$ git status",
        ],
        vec!["$ git statsu", "git: 'remtoe' is not a git command.", "$"],
    ] {
        assert!(matches!(route(&rows), Task::Unknown { .. }), "{rows:?}");
    }
}

#[test]
fn unrelated_footer_is_not_part_of_git_diagnostic_confidence() {
    let mut words = Vec::new();
    for (row, line) in ["$ git statsu", "git: 'statsu' is not a git command.", "$"]
        .iter()
        .enumerate()
    {
        let mut x = 20;
        for text in line.split_whitespace() {
            let w = text.len() as u32 * 8;
            words.push(Word {
                text: text.into(),
                x,
                y: 100 + row as u32 * 28,
                w,
                h: 15,
                confidence: 0.95,
            });
            x += w + 7;
        }
    }
    for i in 0..50 {
        words.push(Word {
            text: "icon".into(),
            x: 20 + i * 20,
            y: 600,
            w: 12,
            h: 12,
            confidence: 0.1,
        });
    }
    assert!(
        matches!(act(classify(&words, 1400, 720)).task, Task::Terminal { command, .. } if command == "git status")
    );
}

#[test]
fn acceptance_git_command_family_matrix() {
    // Synthetic diagnostics only: these strings are never passed to a shell.
    for (typo, expected) in [
        ("statsu", Some("git status")),
        ("lgo", Some("git log")),
        ("dif", Some("git diff")),
        ("dffi", None), // Two edits: outside the documented matcher.
        ("shwo", Some("git show")),
        ("brahch", Some("git branch")),
        ("remtoe", Some("git remote")),
        ("ftech", None),
        ("plul", None),
        ("psuh", None),
        ("ad", None),
        ("comimt", None),
        ("swtich", None),
        ("chekcout", None),
        ("megre", None),
        ("reabse", None),
        ("stahs", None),
        ("tga", None),
        ("reste", None),
        ("claen", None),
    ] {
        let prompt = format!(r"PS D:\Synthetic> git {typo}");
        let diagnostic = format!("git: '{typo}' is not a git command. See 'git --help'.");
        match (
            route(&[&prompt, &diagnostic, r"PS D:\Synthetic>"]),
            expected,
        ) {
            (Task::Terminal { command, .. }, Some(expected)) => {
                assert_eq!(command, expected, "{typo}");
            }
            (Task::Unknown { .. }, None) => {}
            _ => panic!("unexpected routing for synthetic Git typo: {typo}"),
        }
    }
}

#[test]
fn linux_prompt_with_directory_and_branch() {
    for prompt in [
        "➜ seam git:(main) ✗",
        "❯ ~/Projects/seam",
        "sam@fedora:~/seam $",
    ] {
        let command = format!("{prompt} git brahch");
        assert!(
            matches!(route(&[&command, ERROR, prompt]),Task::Terminal{command,..} if command=="git branch")
        );
        let newer = format!("{prompt} git log");
        assert!(matches!(
            route(&[&command, ERROR, &newer]),
            Task::Unknown { .. }
        ));
        assert!(matches!(
            route(&[&format!("{command} && echo bad"), ERROR]),
            Task::Unknown { .. }
        ));
    }
}

#[test]
fn ocr_arrow_requires_matching_empty_branch_prompt() {
    let command = "> seam git:(main) X git statsu";
    let diagnostic = "git: ‘'statsu' is not a git command. See 'git --help'.";
    let fresh = "> seam git:(main) xX";
    assert!(
        matches!(route(&[command,diagnostic,fresh]),Task::Terminal{command,..} if command=="git status")
    );
    for lines in [
        vec![command, diagnostic],
        vec![command, diagnostic, "> seam git:(other) X"],
        vec!["Subject: copied console", command, diagnostic, fresh],
        vec![command, diagnostic, fresh, "> seam git:(main) X git log"],
    ] {
        assert!(matches!(route(&lines), Task::Unknown { .. }));
    }
}
