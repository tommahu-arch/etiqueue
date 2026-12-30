//! Renders a text label to a PNG, like `label-generate.sh --no-logo`:
//! `cargo run -p etiqueue-core --example render -- FONT TEXT OUT.png [--cable]`

use etiqueue_core::{Font, Label, Part, TapeList, TextStyle, px_to_mm};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [font, text, out, flags @ ..] = args.as_slice() else {
        return Err("usage: render FONT TEXT OUT.png [--cable]".into());
    };
    let text = Part::Text {
        text: text.clone(),
        style: TextStyle::default(),
    };
    let mut parts = vec![text.clone()];
    if flags.iter().any(|f| f == "--cable") {
        parts.extend([Part::Space { px: 192 }, text]);
    }
    let tapes = TapeList::built_in()?;
    let tape = tapes.tapes.first().ok_or("the tape list is empty")?;
    let label = Label { parts }.render(tape, &mut Font::from_data(std::fs::read(font)?)?)?;
    std::fs::write(out, label.to_png()?)?;
    println!(
        "{}x{} px, {:.1} mm",
        label.width(),
        label.height(),
        px_to_mm(label.width())
    );
    Ok(())
}
