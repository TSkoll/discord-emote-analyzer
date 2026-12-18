use anyhow::Context;
use emote_analyzer::auth::oauth::OAuthClient;
use emote_analyzer::build_app;
use emote_analyzer::config::AppConfig;
use emote_analyzer::db;
use emote_analyzer::discord::DiscordApi;
use emote_analyzer::scanner;
use emote_analyzer::state::AppState;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    tracing_subscriber::fmt().with_env_filter(filter).init();

    let config = AppConfig::from_env().map_err(|e| anyhow::anyhow!("configuration error: {e}"))?;

    let pool = db::connect(&config.database_url)
        .await
        .context("failed to connect to SQLite")?;
    scanner::recover_interrupted_scans(&pool)
        .await
        .context("failed to recover interrupted scans")?;

    let discord = DiscordApi::new(
        config.discord_api_base.clone(),
        config.discord_bot_token.clone(),
    )
    .context("failed to construct Discord HTTP client")?;

    let oauth = match config.oauth_config_error() {
        None => match OAuthClient::from_config(discord.http().clone(), &config) {
            Ok(client) => Some(client),
            Err(err) => {
                tracing::warn!(error = %err, "Discord OAuth is disabled");
                None
            }
        },
        Some(reason) => {
            tracing::warn!(reason = %reason, "Discord OAuth login is not fully configured; users cannot sign in yet");
            None
        }
    };

    if !discord.bot_configured() {
        tracing::warn!("DISCORD_BOT_TOKEN is not configured; scan setup and scans are unavailable");
    }
    if config.admin_user_ids.is_empty() {
        tracing::warn!("ADMIN_USER_IDS is empty; no one can start or manage scans");
    }

    let bind_addr = config.bind_addr.clone();
    let frontend_dir = config.frontend_dir.clone();

    let state = AppState::new(config, pool, discord, oauth);
    let app = build_app(state, Some(frontend_dir));

    let listener = tokio::net::TcpListener::bind(&bind_addr)
        .await
        .with_context(|| format!("failed to bind {bind_addr}"))?;
    tracing::info!("listening on http://{bind_addr}");

    axum::serve(listener, app)
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await
        .context("server error")?;
    Ok(())
}
