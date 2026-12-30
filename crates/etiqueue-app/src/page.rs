//! What the parts of the page share.

use std::time::Duration;

use leptos::prelude::*;
use leptos::task::spawn_local;

use crate::api::{Plan, QueueView, TemplateView, get_library, get_queue};

/// How often to look for other people's changes.
const QUEUE_REFRESH: Duration = Duration::from_secs(3);
const LIBRARY_REFRESH: Duration = Duration::from_secs(15);

pub fn message(error: ServerFnError) -> String {
    match error {
        ServerFnError::ServerError(text) => text,
        other => other.to_string(),
    }
}

#[derive(Clone, Copy)]
pub struct Page {
    pub queue: RwSignal<Option<QueueView>>,
    pub library: RwSignal<Vec<TemplateView>>,
    pub error: RwSignal<Option<String>>,
    pub plan: RwSignal<Option<Plan>>,
    pub busy: RwSignal<bool>,
    /// The name typed on the page, until there is sign-in.
    pub user: RwSignal<String>,
}

impl Page {
    pub fn new() -> Self {
        Self {
            queue: RwSignal::new(None),
            library: RwSignal::new(Vec::new()),
            error: RwSignal::new(None),
            plan: RwSignal::new(None),
            busy: RwSignal::new(false),
            user: RwSignal::new(String::new()),
        }
    }

    async fn refresh_queue(self) {
        match get_queue().await {
            // The page may have been left while waiting.
            Ok(queue) => _ = self.queue.try_set(Some(queue)),
            Err(e) => _ = self.error.try_set(Some(message(e))),
        }
    }

    async fn refresh_library(self) {
        match get_library().await {
            Ok(library) => {
                // Only redraw when something changed.
                if self.library.try_with_untracked(|l| *l != library) == Some(true) {
                    _ = self.library.try_set(library);
                }
            }
            Err(e) => _ = self.error.try_set(Some(message(e))),
        }
    }

    /// Loads the queue and the library, and keeps them up to date.
    pub fn watch(self) {
        // Effects only run in the browser.
        Effect::new(move || {
            spawn_local(self.refresh_queue());
            spawn_local(self.refresh_library());
            let timers = [
                set_interval_with_handle(move || spawn_local(self.refresh_queue()), QUEUE_REFRESH),
                set_interval_with_handle(
                    move || spawn_local(self.refresh_library()),
                    LIBRARY_REFRESH,
                ),
            ];
            for timer in timers.into_iter().flatten() {
                on_cleanup(move || timer.clear());
            }
        });
    }

    /// Runs one change, shows what went wrong and reloads.
    pub fn act(self, change: impl Future<Output = Result<(), ServerFnError>> + 'static) {
        self.busy.set(true);
        spawn_local(async move {
            self.error.set(change.await.err().map(message));
            self.refresh_queue().await;
            self.refresh_library().await;
            self.busy.set(false);
        });
    }
}
