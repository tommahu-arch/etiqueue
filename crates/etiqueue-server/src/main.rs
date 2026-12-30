//! The `etiqueue` program.

mod accounts;
mod assets;
mod guard;
mod pictures;
mod service;
mod settings;
mod store;
mod worker;

use std::error::Error;
use std::net::SocketAddr;
use std::sync::Arc;

use axum::{Router, middleware};
use etiqueue_app::api::{Accounts, Service};
use etiqueue_app::{App, shell};
use leptos::config::get_configuration;
use leptos::prelude::provide_context;
use leptos_axum::{LeptosRoutes, generate_route_list};

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match arguments.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] => serve().await,
        ["reset-password", name] => settings::reset_password(name),
        _ => Err("usage: etiqueue [reset-password NAME]".into()),
    }
}

async fn serve() -> Result<(), Box<dyn Error>> {
    // Defaults, overridden by the `LEPTOS_*` variables that cargo-leptos sets.
    let mut options = get_configuration(None)?.leptos_options;
    options.output_name = "etiqueue".into();
    let address = options.site_addr;
    // Checked before anything is opened.
    let network = settings::Network::read(address)?;

    // The lock is held until the program ends: it keeps a second copy off the
    // same data.
    let (queue, _lock) = settings::open_queue()?;
    let accounts = settings::open_accounts(&network, queue.store.clone())?;
    let gate = Arc::new(guard::Gate {
        names: guard::Names::new(address.port(), network.public_url.as_ref()),
        accounts: accounts.clone(),
        trusted_proxies: network.trusted_proxies,
    });
    let service: Arc<dyn Service> = Arc::new(queue);

    let routes = generate_route_list(App);
    let app = Router::new()
        .route("/pictures/{id}", pictures::route(service.clone()))
        .leptos_routes_with_context(
            &options,
            routes,
            move || {
                provide_context(service.clone());
                if let Some(accounts) = &accounts {
                    provide_context::<Arc<dyn Accounts>>(accounts.clone());
                }
            },
            {
                let options = options.clone();
                move || shell(options.clone())
            },
        )
        .fallback(assets::serve)
        .layer(middleware::from_fn_with_state(gate, guard::check))
        .with_state(options);

    let listener = tokio::net::TcpListener::bind(address).await?;
    println!("Etiqueue is listening on http://{address}");
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown())
    .await?;
    Ok(())
}

/// Ctrl+C, or the request to stop that a service manager sends.
async fn shutdown() {
    // If a signal can't be watched, run until the process is killed.
    let interrupt = async {
        if tokio::signal::ctrl_c().await.is_err() {
            std::future::pending::<()>().await;
        }
    };
    #[cfg(unix)]
    let terminate = async {
        use tokio::signal::unix::{SignalKind, signal};
        match signal(SignalKind::terminate()) {
            Ok(mut signal) => _ = signal.recv().await,
            Err(_) => std::future::pending().await,
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! {
        () = interrupt => {}
        () = terminate => {}
    }
}
