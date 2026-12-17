use seam_core::{
    tasks::{act, classify, tsv},
    Task, Word,
};

// Word boxes from real Tesseract 5 OCR of two synthetic PDFs, rasterized with
// representative dark viewer chrome. No user data or live capture required.
fn check(boxes: &str, data_rows: usize) {
    let words: Vec<Word> = boxes
        .lines()
        .map(|line| {
            let mut v = line.splitn(6, '\t');
            let x = v.next().unwrap().parse().unwrap();
            let y = v.next().unwrap().parse().unwrap();
            let w = v.next().unwrap().parse().unwrap();
            let h = v.next().unwrap().parse().unwrap();
            let confidence = v.next().unwrap().parse::<f32>().unwrap() / 100.0;
            let text = v.next().unwrap().to_owned();
            Word {
                text,
                x,
                y,
                w,
                h,
                confidence,
            }
        })
        .collect();
    let expected = include_str!("../../../fixtures/demo/expected-table.tsv")
        .lines()
        .take(data_rows + 1)
        .map(|row| row.split('\t').map(str::to_owned).collect::<Vec<_>>())
        .collect::<Vec<_>>();
    let Task::Table {
        cells,
        warning: true,
    } = act(classify(&words, 1335, 854)).task
    else {
        panic!("expected table review with the intentionally blank amount flagged")
    };
    assert_eq!(cells, expected);
    assert_eq!(
        tsv(&cells),
        include_str!("../../../fixtures/demo/expected-table.tsv")
            .lines()
            .take(data_rows + 1)
            .collect::<Vec<_>>()
            .join("\n")
    );
}
#[test]
fn three_name_rows_and_header_round_trip() {
    check(include_str!("fixtures/table-3-ocr.tsv"), 3);
}
#[test]
fn ten_name_rows_and_header_round_trip() {
    check(include_str!("fixtures/table-10-ocr.tsv"), 10);
}
