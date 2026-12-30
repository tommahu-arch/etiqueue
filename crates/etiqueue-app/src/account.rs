//! What stands in front of the page: sign-in, and managing users.

use leptos::prelude::*;
use leptos::task::spawn_local;

use crate::api::{
    Access, get_access, get_users, invite_user, link_name, remove_user, reset_user, set_up,
    sign_in, sign_out, use_link,
};
use crate::page::message;
use crate::queue::QueuePage;

/// Invitation and reset links end in this and a token. It stays in the
/// browser: servers and proxies don't see what follows a `#`.
const LINK: &str = "#link=";

/// Loads the page again, without a spent link in its address.
fn start_over() {
    let location = window().location();
    // If this fails the page stays as it is, and can be reloaded by hand.
    let _ = location.set_hash("");
    let _ = location.reload();
}

#[component]
pub fn Gate() -> impl IntoView {
    let access = RwSignal::new(None::<Result<Access, String>>);
    let token = RwSignal::new(None::<String>);
    // Effects only run in the browser.
    Effect::new(move || {
        let hash = window().location().hash().unwrap_or_default();
        token.set(hash.strip_prefix(LINK).map(str::to_string));
        spawn_local(async move {
            access.set(Some(get_access().await.map_err(message)));
        });
    });

    move || {
        let link = token.get();
        match access.get() {
            None => view! { <p>"Loading…"</p> }.into_any(),
            Some(Err(e)) => view! { <p class="warning">{e}</p> }.into_any(),
            Some(Ok(Access::SignedOut { setup })) => match link {
                Some(token) => view! { <Link token/> }.into_any(),
                None => view! { <SignIn setup/> }.into_any(),
            },
            Some(Ok(access)) => {
                provide_context(access.clone());
                view! {
                    {match access {
                        Access::SignedIn { name, admin } => Some(view! { <Who name admin/> }),
                        _ => None,
                    }}
                    <QueuePage/>
                }
                .into_any()
            }
        }
    }
}

/// Runs a request that signs in, then starts over, or shows what went wrong.
fn enter(
    error: RwSignal<Option<String>>,
    request: impl Future<Output = Result<(), ServerFnError>> + 'static,
) {
    spawn_local(async move {
        match request.await {
            Ok(()) => start_over(),
            Err(e) => error.set(Some(message(e))),
        }
    });
}

#[component]
fn SignIn(setup: bool) -> impl IntoView {
    let code = RwSignal::new(String::new());
    let name = RwSignal::new(String::new());
    let password = RwSignal::new(String::new());
    let error = RwSignal::new(None::<String>);
    let submit = move |event: leptos::ev::SubmitEvent| {
        event.prevent_default();
        if setup {
            enter(error, set_up(code.get(), name.get(), password.get()));
        } else {
            enter(error, sign_in(name.get(), password.get()));
        }
    };

    view! {
        <h1>"Etiqueue"</h1>
        <form on:submit=submit>
            <h2>{if setup { "Create the administrator" } else { "Sign in" }}</h2>
            {setup.then(|| view! {
                <p>"The setup code is shown in the terminal or log of the server."</p>
                <label>"Setup code "<input type="text" required bind:value=code/></label>
            })}
            <label>"Name "
                <input type="text" required maxlength="40" autocomplete="username" bind:value=name/>
            </label>
            <label>"Password "
                <input type="password" required maxlength="128"
                    minlength=setup.then_some("10")
                    autocomplete=if setup { "new-password" } else { "current-password" }
                    bind:value=password/>
            </label>
            <button type="submit">{if setup { "Create account" } else { "Sign in" }}</button>
            <p class="warning" role="alert">{move || error.get()}</p>
        </form>
    }
}

/// An invitation or a password reset.
#[component]
fn Link(token: String) -> impl IntoView {
    // `Some(None)` is an invitation, `Some(Some(name))` a reset.
    let kind = RwSignal::new(None::<Option<String>>);
    let name = RwSignal::new(String::new());
    let password = RwSignal::new(String::new());
    let error = RwSignal::new(None::<String>);
    let asked = token.clone();
    spawn_local(async move {
        match link_name(asked).await {
            Ok(found) => kind.set(Some(found)),
            Err(e) => error.set(Some(message(e))),
        }
    });
    let submit = move |event: leptos::ev::SubmitEvent| {
        event.prevent_default();
        enter(error, use_link(token.clone(), name.get(), password.get()));
    };

    view! {
        <h1>"Etiqueue"</h1>
        <form on:submit=submit>
            {move || kind.get().map(|reset| match reset {
                None => view! {
                    <h2>"Create your account"</h2>
                    <label>"Name "
                        <input type="text" required maxlength="40" autocomplete="username"
                            bind:value=name/>
                    </label>
                }.into_any(),
                Some(user) => view! { <h2>"New password for " {user}</h2> }.into_any(),
            })}
            <label>"Password (10 characters or more) "
                <input type="password" required minlength="10" maxlength="128"
                    autocomplete="new-password" bind:value=password/>
            </label>
            <button type="submit" disabled=move || kind.with(Option::is_none)>"Continue"</button>
            <p class="warning" role="alert">{move || error.get()}</p>
            <button type="button" on:click=move |_| start_over()>"Sign in instead"</button>
        </form>
    }
}

#[component]
fn Who(name: String, admin: bool) -> impl IntoView {
    view! {
        <p>
            "Signed in as " <strong>{name}</strong> " "
            <button on:click=move |_| spawn_local(async move {
                // Reload either way: the page shows whether it worked.
                let _ = sign_out().await;
                start_over();
            })>"Sign out"</button>
        </p>
        {admin.then(|| view! { <Users/> })}
    }
}

#[component]
fn Users() -> impl IntoView {
    let users = RwSignal::new(Vec::new());
    let link = RwSignal::new(None::<String>);
    let error = RwSignal::new(None::<String>);
    let load = move || {
        spawn_local(async move {
            match get_users().await {
                Ok(found) => users.set(found),
                Err(e) => error.set(Some(message(e))),
            }
        });
    };
    let show = move |made: Result<String, ServerFnError>| match made {
        Ok(token) => {
            let origin = window().location().origin().unwrap_or_default();
            link.set(Some(format!("{origin}/{LINK}{token}")));
            error.set(None);
        }
        Err(e) => error.set(Some(message(e))),
    };

    view! {
        <details on:toggle=move |_| load()>
            <summary>"Users"</summary>
            <ul>
                <For each=move || users.get() key=|u| u.id let:user>
                    <li>
                        <span>{user.name.clone()} {user.admin.then_some(" (administrator)")}</span>
                        {(!user.me).then(|| view! {
                            <button on:click=move |_| spawn_local(async move {
                                show(reset_user(user.id).await);
                            })>"Reset password"</button>
                            <button on:click=move |_| spawn_local(async move {
                                error.set(remove_user(user.id).await.err().map(message));
                                load();
                            })>"Remove"</button>
                        })}
                    </li>
                </For>
            </ul>
            <button on:click=move |_| spawn_local(async move { show(invite_user().await) })>
                "Invite someone"
            </button>
            {move || link.get().map(|link| view! {
                <p>"Send this link. It works once, for two days:"</p>
                <p><code class="link">{link}</code></p>
            })}
            <p class="warning" role="alert">{move || error.get()}</p>
        </details>
    }
}
