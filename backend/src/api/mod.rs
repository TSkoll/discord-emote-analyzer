pub mod guilds;
pub mod scans;
pub mod snapshots;

use axum::Router;
use axum::response::{IntoResponse, Response};

use crate::auth;
use crate::error::AppError;
use crate::state::AppState;

async fn api_not_found() -> Response {
    AppError::NotFound("API endpoint not found.".to_string()).into_response()
}

pub fn api_router() -> Router<AppState> {
    Router::new()
        .merge(auth::router())
        .merge(guilds::router())
        .merge(scans::router())
        .merge(snapshots::router())
        .fallback(api_not_found)
}
