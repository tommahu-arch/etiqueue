//! The page: the printer, the editor, the queue and the library.

use leptos::prelude::*;
use leptos::task::spawn_local;

use crate::api::{
    EntryState, EntryView, Plan, Separation, plan_print, print_queue, remove_label, requeue_label,
    set_copies, shift_label,
};
use crate::editor::{Draft, Editor};
use crate::library::Library;
use crate::page::{Page, message};

#[component]
pub fn QueuePage() -> impl IntoView {
    let page = Page::new();
    let draft = Draft::new();
    page.watch();

    view! {
        <h1>"Etiqueue"</h1>
        {move || page.queue.with(|q| match q {
            None => view! { <p>"Loading…"</p> }.into_any(),
            Some(q) => view! {
                {q.test_mode.then(|| view! {
                    <p class="warning">"Test mode: printing saves PNG files and uses no tape."</p>
                })}
                <p class:warning=!q.printer.ready>{q.printer.message.clone()}</p>
                {q.notice.clone().map(|n| view! { <p>{n}</p> })}
            }.into_any(),
        })}
        <p class="warning" role="alert">{move || page.error.get()}</p>
        <Editor page draft/>
        <Confirmation page/>
        <Entries page/>
        <Library page draft/>
    }
}

#[component]
fn Entries(page: Page) -> impl IntoView {
    let separation = RwSignal::new(Separation::CutLine);
    let review = move |tape: String| {
        page.busy.set(true);
        spawn_local(async move {
            match plan_print(tape, separation.get_untracked()).await {
                Ok(plan) => {
                    page.error.set(None);
                    page.plan.set(Some(plan));
                }
                Err(e) => page.error.set(Some(message(e))),
            }
            page.busy.set(false);
        });
    };
    // Redraw only when the entries change, so typing isn't interrupted.
    let groups = Memo::new(move |_| {
        let mut groups: Vec<(String, Vec<EntryView>)> = Vec::new();
        page.queue.with(|q| {
            for entry in q.iter().flat_map(|q| &q.entries) {
                match groups.iter_mut().find(|(tape, _)| *tape == entry.tape) {
                    Some((_, list)) => list.push(entry.clone()),
                    None => groups.push((entry.tape.clone(), vec![entry.clone()])),
                }
            }
        });
        Groups(groups)
    });

    view! {
        <h2>"Queue"</h2>
        <label>"Between labels"
            <select on:change=move |e| {
                separation.set(if event_target_value(&e) == "gap" { Separation::Gap } else { Separation::CutLine });
                page.plan.set(None);
            }>
                <option value="line">"Dashed line to cut along"</option>
                <option value="gap">"Blank gap"</option>
            </select>
        </label>
        {move || {
            let groups = groups.get().0;
            if groups.is_empty() {
                return view! { <p>"The queue is empty."</p> }.into_any();
            }
            groups.into_iter().map(|(tape, entries)| {
                let name = tape.clone();
                view! {
                    <h3>{tape}</h3>
                    <ul>
                        {entries.into_iter().map(|entry| view! { <Entry page entry/> }).collect_view()}
                    </ul>
                    <button disabled=move || page.busy.get() on:click=move |_| review(name.clone())>
                        "Review strip"
                    </button>
                }
            }).collect_view().into_any()
        }}
    }
}

/// Entries grouped by tape, compared by what can change.
#[derive(Clone)]
struct Groups(Vec<(String, Vec<EntryView>)>);

impl PartialEq for Groups {
    fn eq(&self, other: &Self) -> bool {
        let summary = |g: &Self| {
            g.0.iter()
                .flat_map(|(_, list)| list)
                .map(|e| (e.id, e.copies, e.state))
                .collect::<Vec<_>>()
        };
        summary(self) == summary(other)
    }
}

#[component]
fn Entry(page: Page, entry: EntryView) -> impl IntoView {
    let id = entry.id;
    let summary = format!("{:.0} mm, added by {}", entry.length_mm, entry.added_by);
    let controls = match entry.state {
        EntryState::Printing => view! { <span>"Printing…"</span> }.into_any(),
        EntryState::Interrupted => view! {
            <span class="warning">"Interrupted: check what was printed."</span>
            <button on:click=move |_| page.act(requeue_label(id))>"Queue again"</button>
            <button on:click=move |_| page.act(remove_label(id))>"Remove"</button>
        }
        .into_any(),
        EntryState::Waiting => view! {
            <label>"Copies"
                <input type="number" min="1" max="50" value=entry.copies
                    on:change=move |e| {
                        if let Ok(copies) = event_target_value(&e).parse() {
                            page.act(set_copies(id, copies));
                        }
                    }/>
            </label>
            <button on:click=move |_| page.act(shift_label(id, true))>"Up"</button>
            <button on:click=move |_| page.act(shift_label(id, false))>"Down"</button>
            <button on:click=move |_| page.act(remove_label(id))>"Remove"</button>
        }
        .into_any(),
    };

    view! {
        <li>
            <img class="label" src=entry.image alt=entry.text/>
            <span>{summary}</span>
            {controls}
        </li>
    }
}

#[component]
fn Confirmation(page: Page) -> impl IntoView {
    let print = move |plan: Plan| {
        page.plan.set(None);
        page.act(print_queue(plan.tape, plan.separation, plan.items));
    };
    move || {
        page.plan.get().map(|plan| {
            let count: u32 = plan.items.iter().map(|i| i.copies).sum();
            let confirmed = plan.clone();
            view! {
                <section class="confirmation">
                    <h2>"Print on " {plan.tape.clone()} "?"</h2>
                    {plan.strips.iter().map(|s| view! {
                        <div class="strip"><img class="label" src=s.image.clone() alt="Strip preview"/></div>
                        <p>{format!("{:.0} mm", s.length_mm)}</p>
                    }).collect_view()}
                    <ul>{plan.rows.iter().map(|r| view! { <li>{r.clone()}</li> }).collect_view()}</ul>
                    <p>{format!(
                        "{:.0} mm of tape, of which about {:.0} mm is blank lead.",
                        plan.total_mm, plan.lead_mm
                    )}</p>
                    {plan.warnings.iter().map(|w| view! { <p class="warning">{w.clone()}</p> }).collect_view()}
                    {plan.blocked.clone().map(|why| view! { <p class="warning">{why}</p> })}
                    <button disabled=plan.blocked.is_some() on:click=move |_| print(confirmed.clone())>
                        {format!("Print {count} label{}", if count == 1 { "" } else { "s" })}
                    </button>
                    <button on:click=move |_| page.plan.set(None)>"Cancel"</button>
                </section>
            }
        })
    }
}
