//! One picture of the label: upload, adjust, download and replace.

use etiqueue_core::PictureEdit;
use leptos::prelude::*;
use web_sys::{FormData, HtmlInputElement};

use crate::api::{MAX_UPLOAD, PictureUse, upload_picture};
use crate::page::Page;

const ACCEPT: &str = "image/png,image/jpeg,image/webp,image/gif,image/bmp";

/// Uploads the chosen file into `picture`. With `original`, it replaces the
/// picture with an edited copy and keeps the adjustments.
fn upload(
    page: Page,
    picture: RwSignal<Option<PictureUse>>,
    original: Option<i64>,
    event: leptos::ev::Event,
) {
    let input: HtmlInputElement = event_target(&event);
    let Some(file) = input.files().and_then(|files| files.get(0)) else {
        return;
    };
    // The server stops reading a large file, which the browser can't explain.
    if file.size() > MAX_UPLOAD as f64 {
        input.set_value("");
        page.error.set(Some("the file is larger than 10 MB".into()));
        return;
    }
    let form = FormData::new().and_then(|form| {
        if let Some(original) = original {
            form.append_with_str("original", &original.to_string())?;
        }
        form.append_with_blob("file", &file)?;
        Ok(form)
    });
    // So that choosing the same file again is noticed.
    input.set_value("");
    let Ok(form) = form else {
        page.error
            .set(Some("the browser could not read the file".into()));
        return;
    };
    page.act(async move {
        let (id, original) = upload_picture(form.into()).await?;
        let edit = picture.get_untracked().map(|p| p.edit).unwrap_or_default();
        picture.set(Some(PictureUse { id, original, edit }));
        Ok(())
    });
}

#[component]
pub fn PictureSlot(
    page: Page,
    title: &'static str,
    picture: RwSignal<Option<PictureUse>>,
) -> impl IntoView {
    // Rebuild only for another file, so sliders aren't replaced while dragged.
    let file = Memo::new(move |_| picture.with(|p| p.map(|p| (p.id, p.original))));

    view! {
        <fieldset>
            <legend>{title}</legend>
            {move || match file.get() {
                None => view! {
                    <input type="file" accept=ACCEPT aria-label=title
                        on:change=move |e| upload(page, picture, None, e)/>
                }.into_any(),
                Some((id, original)) => view! {
                    <Adjust page picture id original/>
                }.into_any(),
            }}
        </fieldset>
    }
}

#[component]
fn Adjust(
    page: Page,
    picture: RwSignal<Option<PictureUse>>,
    id: i64,
    original: i64,
) -> impl IntoView {
    let edit = move || picture.with(|p| p.map(|p| p.edit).unwrap_or_default());
    let change = move |apply: &dyn Fn(&mut PictureEdit)| {
        picture.update(|p| {
            if let Some(p) = p {
                apply(&mut p.edit);
            }
        });
    };
    let slider = move |name: &'static str,
                       min: i32,
                       max: i32,
                       get: fn(&PictureEdit) -> i32,
                       set: fn(&mut PictureEdit, i32)| {
        view! {
            <label>{name}
                <input type="range" min=min max=max
                    prop:value=move || get(&edit())
                    on:input=move |e| {
                        if let Ok(value) = event_target_value(&e).parse() {
                            change(&|edit| set(edit, value));
                        }
                    }/>
            </label>
        }
    };
    let source = format!("/pictures/{id}");

    view! {
        <img class="source" src=source.clone() alt="The uploaded picture"/>
        <p>
            <a href=source download="">"Download"</a>
            " to edit in another app, then upload the result:"
        </p>
        <input type="file" accept=ACCEPT aria-label="Upload an edited copy"
            on:change=move |e| upload(page, picture, Some(original), e)/>
        {(id != original).then(|| view! {
            <button type="button" on:click=move |_| picture.update(|p| {
                if let Some(p) = p {
                    p.id = original;
                }
            })>"Back to the original"</button>
        })}
        {slider("Trim left", 0, 90, |e| e.trim_left.into(), |e, v| e.trim_left = v as u8)}
        {slider("Trim right", 0, 90, |e| e.trim_right.into(), |e, v| e.trim_right = v as u8)}
        {slider("Trim top", 0, 90, |e| e.trim_top.into(), |e, v| e.trim_top = v as u8)}
        {slider("Trim bottom", 0, 90, |e| e.trim_bottom.into(), |e, v| e.trim_bottom = v as u8)}
        <button type="button" on:click=move |_| change(&|e| e.turns = (e.turns + 1) % 4)>
            "Turn right"
        </button>
        <label>
            <input type="checkbox" prop:checked=move || edit().invert
                on:change=move |e| {
                    let on = event_target_checked(&e);
                    change(&|edit| edit.invert = on);
                }/>
            " Invert"
        </label>
        {slider("Contrast", -100, 100, |e| e.contrast.into(), |e, v| e.contrast = v as i8)}
        <label>
            <input type="checkbox" prop:checked=move || edit().dither
                on:change=move |e| {
                    let on = event_target_checked(&e);
                    change(&|edit| edit.dither = on);
                }/>
            " Dither (for photos)"
        </label>
        <Show when=move || !edit().dither>
            {slider("Threshold", 1, 255, |e| e.threshold.into(), |e, v| e.threshold = v as u8)}
        </Show>
        <button type="button" on:click=move |_| change(&|e| *e = PictureEdit::default())>
            "Reset adjustments"
        </button>
        <button type="button" on:click=move |_| picture.set(None)>"Remove picture"</button>
    }
}
