use etiqueue_core::{Bitmap, Error, Font, TapeList, flag_gap_px, wrap_label, wrap_length_px};

fn wrap(text: &str, diameter_mm: f32) -> Result<Bitmap, Error> {
    let tapes = TapeList::built_in().unwrap();
    let data = include_bytes!("fonts/LiberationSans-Regular.ttf").to_vec();
    let mut font = Font::from_data(data).unwrap();
    wrap_label(&mut font, text, 28, diameter_mm, &tapes.tapes[0])
}

#[test]
fn lengths_follow_the_diameter() {
    // pi x 6 mm + 5 mm overlap = 23.8 mm.
    assert_eq!(wrap_length_px(6.0), 169);
    // The 192 px gap of `label-generate.sh` suits an 8.6 mm cable.
    assert_eq!(flag_gap_px(8.62), 192);
}

#[test]
fn wrap_repeats_turned_text_around_the_cable() {
    let label = wrap("Router", 6.0).unwrap();
    assert_eq!((label.width(), label.height()), (169, 128));
    // Separate lines of text along the tape, each running across it.
    let inked: Vec<bool> = (0..label.width())
        .map(|x| (0..label.height()).any(|y| label.get(x, y)))
        .collect();
    let lines = inked.windows(2).filter(|w| !w[0] && w[1]).count() + usize::from(inked[0]);
    assert!(lines >= 3, "{lines}");
}

#[test]
fn long_wrap_text_shrinks_then_is_refused() {
    assert!(wrap("Living room\nswitch port", 6.0).is_ok());
    assert!(matches!(
        wrap("Living room switch port 12", 6.0),
        Err(Error::TooLongToWrap)
    ));
    assert!(matches!(
        wrap(&"long text ".repeat(6), 6.0),
        Err(Error::TooLongToWrap)
    ));
}
