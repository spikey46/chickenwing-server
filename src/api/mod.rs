mod account;
mod admin;
mod extras;
mod hosts;

use crate::App;
use axum::{Router, routing::{delete, get, post, put}};

pub fn router() -> Router<App> {
    Router::new()
        .route("/login", post(account::login))
        .route("/logout", post(account::logout))
        .route("/invite/info", post(account::invite_info))
        .route("/invite/accept", post(account::invite_accept))
        .route("/me", get(account::me))
        .route("/me/password", post(account::change_password))
        .route("/me/totp/start", post(account::totp_start))
        .route("/me/totp/enable", post(account::totp_enable))
        .route("/me/totp/disable", post(account::totp_disable))
        .route("/me/sessions", get(account::sessions))
        .route("/me/sessions/{id}", delete(account::revoke_session))
        .route("/sync", get(hosts::sync))
        .route("/groups", post(hosts::create_group))
        .route("/groups/{id}", put(hosts::update_group).delete(hosts::delete_group))
        .route("/permissions", get(admin::permissions).put(admin::set_permissions))
        .route("/hosts", post(hosts::create_host))
        .route("/hosts/{id}", put(hosts::update_host).delete(hosts::delete_host))
        .route("/snippets", post(extras::create_snippet))
        .route("/snippets/{id}", put(extras::update_snippet).delete(extras::delete_snippet))
        .route("/forwards", post(extras::create_forward))
        .route("/forwards/{id}", put(extras::update_forward).delete(extras::delete_forward))
        .route("/import", post(hosts::import))
        .route("/users", get(admin::users))
        .route("/users/{id}", put(admin::update_user).delete(admin::delete_user))
        .route("/invites", get(admin::invites).post(admin::create_invite))
        .route("/invites/{id}", delete(admin::delete_invite))
        .route("/teams", get(admin::teams).post(admin::create_team))
        .route("/teams/{id}", put(admin::update_team).delete(admin::delete_team))
        .route("/audit", get(admin::audit))
}
