use seam_core::{
    tasks::{act, classify},
    Task, Word,
};
fn task(lines: &[&str], conf: f32) -> Task {
    let words = lines
        .iter()
        .enumerate()
        .flat_map(|(i, line)| {
            let mut x = 20;
            line.split_whitespace().map(move |token| {
                let w = token.len() as u32 * 8;
                let word = Word {
                    text: token.into(),
                    x,
                    y: 20 + i as u32 * 32,
                    w,
                    h: 17,
                    confidence: conf,
                };
                x += w + 8;
                word
            })
        })
        .collect::<Vec<_>>();
    act(classify(&words, 1200, 750)).task
}
#[test]
fn accepts_only_labeled_high_confidence_fields() {
    let rows = [
        "Contact form data",
        "Full name: Alex Demo",
        "Email: alex@example.com",
        "Topic: Account Support",
        "Password: not-a-form-field",
    ];
    assert_eq!(
        task(&rows, 0.98),
        Task::ContactForm {
            full_name: "Alex Demo".into(),
            email: "alex@example.com".into(),
            topic: "Account Support".into()
        }
    );
    assert!(matches!(task(&rows, 0.42), Task::Unknown { .. }));
}
#[test]
fn rejects_missing_heading_duplicate_fields_and_invalid_email() {
    for rows in [
        &[
            "Full name: Alex Demo",
            "Email: alex@example.com",
            "Topic: Account Support",
        ][..],
        &[
            "Contact form data",
            "Email: alex",
            "Full name: Alex Demo",
            "Topic: Account Support",
        ][..],
        &[
            "Contact form data",
            "Full name: Alex Demo",
            "Email: alex@example.com",
            "Email: sam@example.com",
            "Topic: Account Support",
        ][..],
    ] {
        assert!(matches!(task(rows, 0.98), Task::Unknown { .. }));
    }
}
