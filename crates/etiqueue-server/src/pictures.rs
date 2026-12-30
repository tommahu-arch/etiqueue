//! Sends a stored picture, to show or to download.

use std::sync::Arc;

use axum::Extension;
use axum::extract::Path;
use axum::http::{StatusCode, header};
use axum::response::IntoResponse;
use axum::routing::{MethodRouter, get};
use etiqueue_app::api::{Caller, Service};

pub fn route<S: Clone + Send + Sync + 'static>(service: Arc<dyn Service>) -> MethodRouter<S> {
    get(
        move |Extension(caller): Extension<Caller>, Path(id): Path<i64>| async move {
            if !caller.open && caller.user.is_none() {
                return (StatusCode::UNAUTHORIZED, "Sign in first").into_response();
            }
            match tokio::task::spawn_blocking(move || service.picture(id)).await {
                Ok(Ok(file)) => (
                    [
                        (header::CONTENT_TYPE, file.media_type.to_string()),
                        // Shown in an `img`, saved under this name by a download link.
                        (
                            header::CONTENT_DISPOSITION,
                            format!("inline; filename=\"{}\"", file.file_name),
                        ),
                        (header::X_CONTENT_TYPE_OPTIONS, "nosniff".to_string()),
                    ],
                    file.data,
                )
                    .into_response(),
                _ => (StatusCode::NOT_FOUND, "Not found").into_response(),
            }
        },
    )
}
