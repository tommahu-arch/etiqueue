//! The label editor, with a preview from the server's renderer.

use std::collections::BTreeMap;
use std::time::Duration;

use etiqueue_core::Layout;
use leptos::prelude::*;
use leptos::task::spawn_local;

use crate::api::{
    Access, Design, NewLabel, PictureUse, Series, StripView, TemplateChange, TemplateView,
    add_label, add_label_series, preview_label, save_template,
};
use crate::page::{Page, message};
use crate::picture::PictureSlot;

/// Wait until typing pauses before drawing the preview.
const PREVIEW_DELAY: Duration = Duration::from_millis(250);
/// The text height of `label-generate.sh`.
const DEFAULT_HEIGHT: u32 = 120;
/// About 4 mm, which fits several times around a thin cable.
const WRAP_HEIGHT: u32 = 28;
/// Typical cables, as starting values.
const ETHERNET: Layout = Layout::Wrap { diameter_mm: 6.0 };
const POWER_CORD: Layout = Layout::Flag { diameter_mm: 8.0 };

/// Only called from event handlers, so it runs in the browser.
fn new_key() -> String {
    format!("{}-{}", js_sys::Date::now(), js_sys::Math::random())
}

/// The label being edited.
#[derive(Clone, Copy)]
pub struct Draft {
    text: RwSignal<String>,
    /// Empty means the default tape.
    tape: RwSignal<String>,
    layout: RwSignal<Layout>,
    height: RwSignal<u32>,
    /// What to put into each `{field}` of the text.
    values: RwSignal<BTreeMap<String, String>>,
    name: RwSignal<String>,
    /// The saved label this was copied from: id and version.
    source: RwSignal<Option<(i64, u32)>>,
    before: RwSignal<Option<PictureUse>>,
    after: RwSignal<Option<PictureUse>>,
}

impl Draft {
    pub fn new() -> Self {
        Self {
            text: RwSignal::new(String::new()),
            tape: RwSignal::new(String::new()),
            layout: RwSignal::new(Layout::Plain),
            height: RwSignal::new(DEFAULT_HEIGHT),
            values: RwSignal::new(BTreeMap::new()),
            name: RwSignal::new(String::new()),
            source: RwSignal::new(None),
            before: RwSignal::new(None),
            after: RwSignal::new(None),
        }
    }

    /// Changes the kind of label, with a text height that suits it.
    fn arrange(self, layout: Layout) {
        let wrap = |l: Layout| matches!(l, Layout::Wrap { .. });
        if wrap(layout) != wrap(self.layout.get_untracked()) {
            self.height.set(if wrap(layout) {
                WRAP_HEIGHT
            } else {
                DEFAULT_HEIGHT
            });
        }
        // Wrap-around labels take text only.
        if wrap(layout) {
            self.before.set(None);
            self.after.set(None);
        }
        self.layout.set(layout);
    }

    /// Copies a saved label into the editor.
    pub fn load(self, template: TemplateView) {
        self.text.set(template.design.text);
        self.tape.set(template.design.tape);
        self.layout.set(template.design.layout);
        self.height.set(template.design.height_px);
        self.before.set(template.design.before);
        self.after.set(template.design.after);
        self.values.set(BTreeMap::new());
        self.name.set(template.name);
        self.source.set(Some((template.id, template.version)));
    }

    /// Forgets the saved label, if it is the one being edited.
    pub fn forget(self, id: i64) {
        if self.source.get_untracked().is_some_and(|s| s.0 == id) {
            self.source.set(None);
        }
    }

    /// The design with its text as written, fields and all.
    fn design(self, page: Page) -> Design {
        let mut tape = self.tape.get();
        if tape.is_empty() {
            tape = page.queue.with(|q| {
                q.as_ref()
                    .and_then(|q| q.tapes.first())
                    .map(|t| t.name.clone())
                    .unwrap_or_default()
            });
        }
        Design {
            tape,
            text: self.text.get(),
            layout: self.layout.get(),
            height_px: self.height.get(),
            before: self.before.get(),
            after: self.after.get(),
        }
    }

    /// The design as it will be printed, with the fields filled in.
    fn filled(self, page: Page) -> Design {
        let mut design = self.design(page);
        self.values.with(|values| {
            design.text = etiqueue_core::fill(&design.text, |name| {
                values
                    .get(name)
                    .map(String::as_str)
                    .filter(|v| !v.is_empty())
            });
        });
        design
    }
}

#[component]
pub fn Editor(page: Page, draft: Draft) -> impl IntoView {
    let copies = RwSignal::new(1u32);
    // Kept until the label is added, so sending twice adds it once.
    let key = RwSignal::new(None::<String>);
    // These only change when the tape list does, not on every refresh.
    let tapes = Memo::new(move |_| {
        page.queue
            .with(|q| q.as_ref().map(|q| q.tapes.clone()).unwrap_or_default())
    });
    let design = Memo::new(move |_| draft.filled(page));
    let fields = Memo::new(move |_| draft.text.with(|t| etiqueue_core::fields(t)));
    let max_height = move || {
        let tape = design.with(|d| d.tape.clone());
        tapes.with(|t| {
            t.iter()
                .find(|t| t.name == tape)
                .map_or(DEFAULT_HEIGHT, |t| t.printable_px)
        })
    };

    let preview = RwSignal::new(None::<Result<StripView, String>>);
    let latest = StoredValue::new(0u32);
    let timer = StoredValue::new(None::<TimeoutHandle>);
    Effect::new(move || {
        let design = design.get();
        key.set(None);
        if let Some(timer) = timer.get_value() {
            timer.clear();
        }
        latest.update_value(|n| *n += 1);
        let number = latest.get_value();
        let empty =
            design.text.trim().is_empty() && design.before.is_none() && design.after.is_none();
        if empty || design.tape.is_empty() {
            preview.set(None);
            return;
        }
        let draw = move || {
            spawn_local(async move {
                let drawn = preview_label(design).await.map_err(message);
                // An older answer may arrive after a newer one.
                if latest.try_get_value() == Some(number) {
                    preview.set(Some(drawn));
                }
            });
        };
        timer.set_value(set_timeout_with_handle(draw, PREVIEW_DELAY).ok());
    });

    let submit = move |event: leptos::ev::SubmitEvent| {
        event.prevent_default();
        let this_key = key.get().unwrap_or_else(new_key);
        key.set(Some(this_key.clone()));
        let label = NewLabel {
            key: this_key,
            design: draft.filled(page),
            added_by: page.user.get(),
            copies: copies.get(),
        };
        page.act(async move {
            add_label(label).await?;
            key.set(None);
            // A template stays, ready for the next values.
            if draft
                .text
                .with_untracked(|t| etiqueue_core::fields(t).is_empty())
            {
                draft.text.set(String::new());
                draft.name.set(String::new());
                draft.source.set(None);
                draft.before.set(None);
                draft.after.set(None);
            } else {
                draft.values.set(BTreeMap::new());
            }
            Ok(())
        });
    };

    let series_field = RwSignal::new(String::new());
    let series_input = RwSignal::new(String::new());
    let series_values = Memo::new(move |_| series_input.with(|i| etiqueue_core::series_values(i)));
    let chosen_field = move || {
        let chosen = series_field.get();
        fields.with(|f| {
            if f.contains(&chosen) {
                chosen
            } else {
                f.last().cloned().unwrap_or_default()
            }
        })
    };
    let add_series = move |_| {
        let Ok(values) = series_values.get() else {
            return;
        };
        let this_key = key.get().unwrap_or_else(new_key);
        key.set(Some(this_key.clone()));
        let field = chosen_field();
        // The series fills its own field; the others come from their boxes.
        let mut design = draft.design(page);
        draft.values.with(|typed| {
            design.text = etiqueue_core::fill(&design.text, |name| {
                typed
                    .get(name)
                    .map(String::as_str)
                    .filter(|v| !v.is_empty() && name != field)
            });
        });
        let series = Series {
            label: NewLabel {
                key: this_key,
                design,
                added_by: page.user.get(),
                copies: copies.get(),
            },
            field,
            values,
        };
        page.act(async move {
            add_label_series(series).await?;
            key.set(None);
            series_input.set(String::new());
            Ok(())
        });
    };

    let save = move |replaces: Option<(i64, u32)>| {
        let template = TemplateChange {
            replaces,
            name: draft.name.get(),
            design: draft.design(page),
            saved_by: page.user.get(),
        };
        page.act(async move {
            let saved = save_template(template).await?;
            draft.source.set(Some(saved));
            Ok(())
        });
    };

    // Without sign-in, people type their name.
    let open = use_context::<Access>() == Some(Access::Open);

    view! {
        <h2>"Label"</h2>
        <form on:submit=submit>
            <div class="preview">
            {move || preview.get().map(|drawn| match drawn {
                Ok(label) => view! {
                    <div class="strip"><img class="label" src=label.image alt="Preview"/></div>
                    <p>{format!(
                        "{:.0} mm long. Printed on its own it uses about {:.0} mm.",
                        label.length_mm, label.length_mm + 25.0
                    )}</p>
                }.into_any(),
                Err(e) => view! { <p class="warning">{e}</p> }.into_any(),
            })}
            </div>
            <div>
                "Start from: "
                <button type="button" on:click=move |_| draft.arrange(ETHERNET)>"Ethernet cable"</button>
                <button type="button" on:click=move |_| draft.arrange(POWER_CORD)>"Power cord"</button>
                <button type="button" on:click=move |_| draft.arrange(Layout::Plain)>"Notebook or jar"</button>
            </div>
            <label>"Kind "
                <select prop:value=move || match draft.layout.get() {
                        Layout::Plain => "plain",
                        Layout::Wrap { .. } => "wrap",
                        Layout::Flag { .. } => "flag",
                    }
                    on:change=move |e| draft.arrange(match event_target_value(&e).as_str() {
                        "wrap" => ETHERNET,
                        "flag" => POWER_CORD,
                        _ => Layout::Plain,
                    })>
                    <option value="plain">"Plain"</option>
                    <option value="wrap">"Wrap around a thin cable"</option>
                    <option value="flag">"Flag on a thick cable"</option>
                </select>
            </label>
            <Show when=move || draft.layout.get() != Layout::Plain>
                <label>"Cable diameter (mm) "
                    <input type="number" min="2" max="30" step="0.5"
                        prop:value=move || draft.layout.get().diameter_mm().unwrap_or_default()
                        on:change=move |e| {
                            if let Ok(diameter_mm) = event_target_value(&e).parse() {
                                draft.layout.update(|l| match l {
                                    Layout::Wrap { diameter_mm: d } | Layout::Flag { diameter_mm: d } => {
                                        *d = diameter_mm
                                    }
                                    Layout::Plain => {}
                                });
                            }
                        }/>
                </label>
                <p class="hint">"Flexible tape (TZe-FX) stays on cables better than laminated tape."</p>
            </Show>
            <label>"Text"
                <textarea rows="2" bind:value=draft.text></textarea>
            </label>
            <p class="hint">"Write {port} or {room} for a field to fill in each time."</p>
            <For each=move || fields.get() key=|f| f.clone() let:field>
                {
                    let (read, write) = (field.clone(), field.clone());
                    view! {
                        <label>{field.clone()}
                            <input type="text"
                                prop:value=move || draft.values.with(|v| v.get(&read).cloned().unwrap_or_default())
                                on:input=move |e| draft.values.update(|v| {
                                    v.insert(write.clone(), event_target_value(&e));
                                })/>
                        </label>
                    }
                }
            </For>
            <Show when=move || !matches!(draft.layout.get(), Layout::Wrap { .. })>
                <PictureSlot page title="Picture before the text" picture=draft.before/>
                <PictureSlot page title="Picture after the text" picture=draft.after/>
            </Show>
            <label>"Tape"
                <select prop:value=move || design.with(|d| d.tape.clone())
                    on:change=move |e| draft.tape.set(event_target_value(&e))>
                    <For each=move || tapes.get() key=|t| t.name.clone() let:t>
                        <option value=t.name.clone()>{t.name.clone()}</option>
                    </For>
                </select>
            </label>
            <label>"Text height"
                <input type="range" min="16" max=max_height
                    prop:value=move || draft.height.get().min(max_height())
                    on:input=move |e| {
                        if let Ok(height) = event_target_value(&e).parse() {
                            draft.height.set(height);
                        }
                    }/>
                {move || format!(
                    " {:.1} mm",
                    etiqueue_core::px_to_mm(draft.height.get().min(max_height()))
                )}
            </label>
            // Signed-in users are recorded by their account.
            <Show when=move || open>
                <label>"Your name"<input type="text" maxlength="40" bind:value=page.user/></label>
            </Show>
            <label>"Copies"
                <input type="number" min="1" max="50"
                    prop:value=move || copies.get()
                    on:input=move |e| copies.set(event_target_value(&e).parse().unwrap_or(1))/>
            </label>
            <button type="submit" disabled=move || page.busy.get()>"Add to queue"</button>
            <Show when=move || fields.with(|f| !f.is_empty())>
                <fieldset>
                    <legend>"Series: one label for each value"</legend>
                    <label>"Field "
                        <select prop:value=chosen_field
                            on:change=move |e| series_field.set(event_target_value(&e))>
                            <For each=move || fields.get() key=|f| f.clone() let:f>
                                <option value=f.clone()>{f.clone()}</option>
                            </For>
                        </select>
                    </label>
                    <label>"Values, one per line, or a range like 1-24"
                        <textarea rows="3" bind:value=series_input></textarea>
                    </label>
                    {move || match series_values.get() {
                        Err(e) => view! { <p class="warning">{e}</p> }.into_any(),
                        Ok(values) => view! {
                            <button type="button" disabled=move || page.busy.get() || values.is_empty()
                                on:click=add_series>
                                {format!("Add {} to queue", values.len())}
                            </button>
                        }.into_any(),
                    }}
                </fieldset>
            </Show>
            <fieldset>
                <legend>"Save for later"</legend>
                <label>"Name"<input type="text" maxlength="60" bind:value=draft.name/></label>
                {move || draft.source.get().map(|source| view! {
                    <button type="button" disabled=move || page.busy.get()
                        on:click=move |_| save(Some(source))>"Save changes"</button>
                })}
                <button type="button" disabled=move || page.busy.get() on:click=move |_| save(None)>
                    "Save as new"
                </button>
            </fieldset>
        </form>
    }
}
