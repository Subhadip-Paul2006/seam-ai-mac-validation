//! Synthetic pixels only. Use --ignored with local assets and Tesseract installed.
use seam_core::{
    tasks::{act, classify, tsv},
    Cancel, Frame, Task,
};
use seam_ocr::{Error, Ocr};
use std::{fs, path::Path, time::Instant};

const ASSETS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../src-tauri/resources/ocr");
const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/ocr");

fn fixture(name: &str, scale: u32) -> Frame {
    let suffix = if scale == 1 { "" } else { "-2x" };
    let path = Path::new(FIXTURES).join(format!("{name}{suffix}.png"));
    let decoder =
        png::Decoder::new(fs::File::open(path).expect("Run fixtures/ocr/generate.py first"));
    let mut reader = decoder.read_info().unwrap();
    let mut data = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut data).unwrap();
    assert_eq!(info.color_type, png::ColorType::Rgb);
    let rgba = data[..info.buffer_size()]
        .chunks_exact(3)
        .flat_map(|p| [p[0], p[1], p[2], 255])
        .collect();
    Frame {
        width: info.width,
        height: info.height,
        rgba,
    }
}

#[test]
fn failed_asset_validation_never_calls_native_code() {
    let dir = std::env::temp_dir().join(format!("seam model test {}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    assert!(matches!(Ocr::load(&dir), Err(Error::Missing)));
    let f = dir.join("eng.traineddata");
    fs::write(&f, vec![0; 4_113_088]).unwrap();
    let corrupt = matches!(Ocr::load(&dir), Err(Error::Corrupt));
    fs::remove_file(f).unwrap();
    fs::remove_dir(dir).unwrap();
    assert!(corrupt);
}

#[test]
#[ignore = "Needs local fixtures, OCR model and Tesseract 5. No screen capture."]
fn offline_cpu() {
    let mut engine = Ocr::load(Path::new(ASSETS)).expect("Configure local OCR first");
    println!("model load: {:?}", engine.load_time);
    let cancel = Cancel::default();
    let mut first = true;
    for (name, keys) in [
        ("terminal-light", &["git", "statsu", "not", "command."][..]),
        ("terminal-dark", &["git", "brnach", "not", "command."][..]),
        ("email", &["meet", "Tuesday", "3", "PM?"][..]),
        ("email-alt", &["project", "update", "Friday?"][..]),
        (
            "table",
            &[
                "Code",
                "Date",
                "Amount",
                "0042",
                "2026-02-24",
                "19.50",
                "0038",
                "-12.75",
                "0157",
                "2026-03-14",
                "128.40",
            ][..],
        ),
        (
            "table-alt",
            &[
                "Date",
                "Code",
                "Price",
                "2026-08-27",
                "0025",
                "42.15",
                "2026-09-12",
                "0098",
                "2026-09-25",
                "0022",
                "-16.20",
            ][..],
        ),
    ] {
        for scale in [1, 2] {
            let input = fixture(name, scale);
            for _ in 0..2 {
                let start = Instant::now();
                let words = engine.recognize(&input, &cancel).unwrap();
                let phase = if first { "first" } else { "warm" };
                first = false;
                println!("{name}@{scale}x {phase}: {:?}", start.elapsed());
                for word in &words {
                    assert!(word.x + word.w <= input.width && word.y + word.h <= input.height);
                    assert!((0.0..=1.0).contains(&word.confidence));
                }
                let mut iter = words.iter();
                for &key in keys {
                    assert!(
                        iter.any(|word| word.text == key),
                        "{name}@{scale}x: missing or misordered {key}"
                    );
                }
                let review = act(classify(&words, input.width, input.height));
                match (name, review.task) {
                    ("terminal-light", Task::Terminal { command, .. }) => {
                        assert_eq!(command, "git status")
                    }
                    ("terminal-dark", Task::Terminal { command, .. }) => {
                        assert_eq!(command, "git branch")
                    }
                    ("email", Task::Reply { draft }) => {
                        assert!(draft.contains("Tuesday") && draft.contains("3 PM"));
                        assert!(!draft.contains("Friday"));
                    }
                    ("email-alt", Task::Reply { draft }) => {
                        assert!(draft.contains("project update") && draft.contains("Friday"));
                        assert!(!draft.contains("Tuesday"));
                    }
                    ("table" | "table-alt", Task::Table { cells, .. }) => {
                        let truth =
                            fs::read_to_string(Path::new(FIXTURES).join(format!("{name}.tsv")))
                                .unwrap();
                        assert_eq!(
                            tsv(&cells),
                            truth.replace("\r\n", "\n").trim_end_matches('\n')
                        );
                    }
                    _ => panic!("{name}@{scale}x: unexpected or missing action"),
                }
                if name.starts_with("table") {
                    let xs = if name == "table" {
                        [40, 230, 510]
                    } else {
                        [36, 318, 478]
                    };
                    let truth = fs::read_to_string(Path::new(FIXTURES).join(format!("{name}.tsv")))
                        .unwrap();
                    for (row, line) in truth.lines().enumerate() {
                        for (x, expected) in xs.iter().zip(line.split('\t')) {
                            let baseline = (56 + 56 * row as u32) * scale;
                            let found = words.iter().find(|w| {
                                w.x.abs_diff(x * scale) < 8 * scale
                                    && (w.y + w.h).abs_diff(baseline) < 8 * scale
                            });
                            assert_eq!(found.map(|w| w.text.as_str()).unwrap_or(""), expected);
                        }
                    }
                }
            }
        }
    }
    let blank = Frame {
        width: 500,
        height: 96,
        rgba: vec![255; 500 * 96 * 4],
    };
    assert!(engine.recognize(&blank, &cancel).unwrap().is_empty());
    cancel.cancel();
    assert!(matches!(
        engine.recognize(&blank, &cancel),
        Err(Error::Cancelled)
    ));

    // Drop a recognizer after its worker pool has processed real images,
    // then create another without unloading the process-wide native runtime.
    drop(engine);
    let mut reopened = Ocr::load(Path::new(ASSETS)).expect("Reopen local OCR");
    let words = reopened
        .recognize(&fixture("terminal-light", 1), &Cancel::default())
        .unwrap();
    assert!(words.iter().any(|word| word.text == "statsu"));
}

#[test]
#[ignore = "Needs local Tesseract and English assets"]
fn large_terminal_window() {
    let mut engine = Ocr::load(Path::new(ASSETS)).unwrap();
    let source = fixture("terminal-light", 1);
    let mut frame = Frame::new(1920, 1080, vec![255; 1920 * 1080 * 4]).unwrap();
    for (dst, src) in frame
        .rgba
        .chunks_exact_mut(1920 * 4)
        .zip(source.rgba.chunks_exact(source.width as usize * 4))
    {
        dst[..src.len()].copy_from_slice(src);
    }
    for _ in 0..6 {
        let start = Instant::now();
        let words = engine.recognize(&frame, &Cancel::default()).unwrap();
        println!("1920x1080 terminal: {:?}", start.elapsed());
        assert!(
            matches!(act(classify(&words, frame.width,frame.height)).task, Task::Terminal {command,..} if command=="git status")
        );
    }
}

#[test]
#[ignore = "Requires trusted local Tesseract; synthetic image only"]
fn windows_contact_form() {
    let mut engine = Ocr::load(Path::new(ASSETS)).expect("Configure local OCR first");
    let input = fixture("contact-form-windows", 1);
    let words = engine.recognize(&input, &Cancel::default()).unwrap();
    let task = act(classify(&words, input.width, input.height)).task;
    assert_eq!(
        task,
        Task::ContactForm {
            full_name: "Alex Demo".into(),
            email: "alex@example.com".into(),
            topic: "Account Support".into(),
        }
    );
}
