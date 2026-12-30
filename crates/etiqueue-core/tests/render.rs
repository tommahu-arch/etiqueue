use etiqueue_core::{
    Bitmap, Error, Font, Label, MAX_STRIP_PX, Part, Separator, TapeList, TextStyle, build_strips,
};

fn font() -> Font {
    Font::from_data(include_bytes!("fonts/LiberationSans-Regular.ttf").to_vec()).unwrap()
}

fn text(text: &str) -> Part {
    Part::Text {
        text: text.into(),
        style: TextStyle::default(),
    }
}

/// The layout of `label-generate.sh --cable --no-logo`.
fn cable() -> Label {
    Label {
        parts: vec![text("Port 1"), Part::Space { px: 192 }, text("Port 1")],
    }
}

fn render(label: &Label) -> Result<Bitmap, Error> {
    let tapes = TapeList::built_in().unwrap();
    label.render(tapes.get("TZe-251").unwrap(), &mut font())
}

fn ink_rows(bitmap: &Bitmap) -> (u32, u32) {
    let inked: Vec<u32> = (0..bitmap.height())
        .filter(|&y| (0..bitmap.width()).any(|x| bitmap.get(x, y)))
        .collect();
    (inked[0], inked[inked.len() - 1])
}

/// Run with `UPDATE_REFERENCE=1` to store a changed rendering, then look at it.
#[test]
fn cable_label_matches_reference() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/reference/cable.png");
    let label = render(&cable()).unwrap();
    if std::env::var_os("UPDATE_REFERENCE").is_some() {
        std::fs::write(path, label.to_png().unwrap()).unwrap();
    }
    let reference = Bitmap::from_png(&std::fs::read(path).unwrap()).unwrap();
    assert!(label == reference, "rendering differs from {path}");
}

#[test]
fn text_is_120_px_high_and_centred() {
    let label = render(&Label {
        parts: vec![text("Jam 2026")],
    })
    .unwrap();
    assert_eq!(label.height(), 128);
    let (top, bottom) = ink_rows(&label);
    assert!((119..=120).contains(&(bottom - top + 1)), "{top}..{bottom}");
    assert!(top.abs_diff(127 - bottom) <= 1, "{top}..{bottom}");
}

#[test]
fn long_text_wraps_onto_more_lines() {
    let one = render(&Label {
        parts: vec![text("kitchen")],
    })
    .unwrap();
    let many = render(&Label {
        parts: vec![text("kitchen cupboard, second shelf from the top")],
    })
    .unwrap();
    // Wrapped text is scaled down to fit, so it stays shorter than one line.
    assert!(many.width() < one.width() * 4);
}

#[test]
fn unprintable_input_is_refused() {
    let label = |parts| Label { parts };
    assert!(matches!(render(&label(vec![])), Err(Error::Empty)));
    assert!(matches!(
        render(&label(vec![text("  ")])),
        Err(Error::Empty)
    ));
    assert!(matches!(
        render(&label(vec![text("\u{4e2d}")])),
        Err(Error::MissingGlyph(_))
    ));
    assert!(matches!(
        render(&label(vec![Part::Space { px: u32::MAX }])),
        Err(Error::TooLong(_))
    ));
}

#[test]
fn strips_split_only_between_labels() {
    let labels = vec![Bitmap::new(3000, 128); 3];
    let strips = build_strips(&labels, Separator::CutLine { margin: 4 }).unwrap();
    let widths: Vec<u32> = strips.iter().map(Bitmap::width).collect();
    assert_eq!(widths, [6009, 3000]);
    assert!(strips[0].get(3004, 0));
    assert!(!strips[0].get(3004, 4));

    assert!(matches!(
        build_strips(&[Bitmap::new(MAX_STRIP_PX + 1, 128)], Separator::Gap(0)),
        Err(Error::TooLong(_))
    ));
    assert!(matches!(
        build_strips(
            &[Bitmap::new(1, 128), Bitmap::new(1, 70)],
            Separator::Gap(0)
        ),
        Err(Error::HeightMismatch)
    ));
}
