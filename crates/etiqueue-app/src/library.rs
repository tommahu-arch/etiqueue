//! Saved labels.

use leptos::prelude::*;

use crate::api::{TemplateView, delete_template};
use crate::editor::Draft;
use crate::page::Page;

#[component]
pub fn Library(page: Page, draft: Draft) -> impl IntoView {
    let search = RwSignal::new(String::new());
    let show_deleted = RwSignal::new(false);
    let found = move || {
        let wanted = search.get().to_lowercase();
        let deleted = show_deleted.get();
        page.library
            .get()
            .into_iter()
            .filter(|t| t.deleted == deleted)
            .filter(|t| {
                t.name.to_lowercase().contains(&wanted)
                    || t.design.text.to_lowercase().contains(&wanted)
            })
            .collect::<Vec<_>>()
    };

    view! {
        <h2>"Saved labels"</h2>
        <label>"Search "<input type="search" bind:value=search/></label>
        <label><input type="checkbox" bind:checked=show_deleted/>" Show deleted"</label>
        <ul>
            <For each=found key=|t| (t.id, t.version) let:template>
                <Saved page draft template/>
            </For>
        </ul>
    }
}

#[component]
fn Saved(page: Page, draft: Draft, template: TemplateView) -> impl IntoView {
    let (id, version) = (template.id, template.version);
    let summary = format!(
        "{}, {}, saved by {}",
        template.name, template.design.tape, template.saved_by
    );
    let image = template.image.clone();
    let alt = template.design.text.clone();
    let set_deleted = move |deleted: bool| {
        draft.forget(id);
        page.act(delete_template(id, version, deleted));
    };
    let controls = if template.deleted {
        view! { <button on:click=move |_| set_deleted(false)>"Restore"</button> }.into_any()
    } else {
        view! {
            <button on:click=move |_| {
                draft.load(template.clone());
                window().scroll_to_with_x_and_y(0.0, 0.0);
            }>"Use"</button>
            <button on:click=move |_| set_deleted(true)>"Delete"</button>
        }
        .into_any()
    };

    view! {
        <li>
            <img class="label" src=image alt=alt/>
            <span>{summary}</span>
            {controls}
        </li>
    }
}
