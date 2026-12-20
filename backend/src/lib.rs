pub mod analytics;
pub mod api;
pub mod auth;
pub mod config;
pub mod db;
pub mod discord;
pub mod emoji;
pub mod error;
pub mod models;
pub mod scanner;
pub mod state;

use std::path::PathBuf;

use axum::Router;
use axum::http::{HeaderValue, StatusCode, header};
use axum::routing::get;
use tower_http::services::{ServeDir, ServeFile};
use tower_http::set_header::SetResponseHeaderLayer;
use tower_http::trace::TraceLayer;

use crate::state::AppState;

async fn frontend_not_built() -> (StatusCode, &'static str) {
    (
        StatusCode::NOT_FOUND,
        "Frontend build not found. Run `pnpm build` in frontend/ or use the Vite dev server.",
    )
}

async fn health() -> &'static str {
    "ok"
}

/// Build the complete Axum application: `/api/*` routes, optional SPA static serving, and
/// defensive security headers.
pub fn build_app(state: AppState, frontend_dir: Option<PathBuf>) -> Router {
    let api = api::api_router()
        .with_state(state)
        .layer(SetResponseHeaderLayer::if_not_present(
            header::CACHE_CONTROL,
            HeaderValue::from_static("no-store"),
        ));

    let mut app = Router::new()
        .route("/api/health", get(health))
        .nest("/api", api);

    if let Some(dir) = frontend_dir {
        let index = dir.join("index.html");
        if dir.is_dir() && index.is_file() {
            // Missing files fall back to index.html with status 200 so client-side routes
            // such as /snapshots/:id work on a full page load or refresh.
            let serve = ServeDir::new(&dir).fallback(ServeFile::new(&index));
            app = app.fallback_service(serve);
        } else {
            app = app.fallback(frontend_not_built);
        }
    } else {
        app = app.fallback(frontend_not_built);
    }

    app.layer(TraceLayer::new_for_http())
        .layer(SetResponseHeaderLayer::if_not_present(
            header::X_CONTENT_TYPE_OPTIONS,
            HeaderValue::from_static("nosniff"),
        ))
        .layer(SetResponseHeaderLayer::if_not_present(
            header::X_FRAME_OPTIONS,
            HeaderValue::from_static("DENY"),
        ))
        .layer(SetResponseHeaderLayer::if_not_present(
            header::REFERRER_POLICY,
            HeaderValue::from_static("same-origin"),
        ))
}
