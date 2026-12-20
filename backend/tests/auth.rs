mod common;

use axum::http::{Method, StatusCode};

use common::*;
use emote_analyzer::discord::models::DiscordGuild;

const GUILD_A: &str = "100000000000000001";
const GUILD_B: &str = "100000000000000002";

async fn setup_env() -> TestEnv {
    let env = spawn_env(TestEnvOptions {
        admins: vec!["admin-1".to_string()],
        ..Default::default()
    })
    .await;
    env.mock.add_guild(&DiscordGuild {
        id: GUILD_A.to_string(),
        name: "Alpha Server".to_string(),
        icon: None,
    });
    env.mock.add_guild(&DiscordGuild {
        id: GUILD_B.to_string(),
        name: "Beta Server".to_string(),
        icon: None,
    });
    env.mock.add_oauth_user(&human_user("admin-1", "Admin"));
    env.mock.add_oauth_user(&human_user("member-a", "Member A"));
    env.mock.add_oauth_user(&human_user("member-b", "Member B"));
    env.mock.add_oauth_user(&human_user("outsider", "Outsider"));
    env.mock.set_user_guilds("member-a", &[GUILD_A]);
    env.mock.set_user_guilds("member-b", &[GUILD_B]);
    env.mock.set_user_guilds("outsider", &[]);
    // The admin is allowlisted globally even though they are only a member of Beta.
    env.mock.set_user_guilds("admin-1", &[GUILD_B]);
    env
}

#[tokio::test]
async fn unauthenticated_requests_are_rejected() {
    let env = setup_env().await;
    for uri in [
        "/api/auth/me",
        "/api/guilds",
        "/api/snapshots",
        "/api/scans",
        "/api/guilds/100000000000000001/scan-setup",
    ] {
        let resp = env.get_anon(uri).await;
        assert_eq!(
            resp.status,
            StatusCode::UNAUTHORIZED,
            "GET {uri}: {}",
            resp.body
        );
        assert_eq!(
            resp.json["error"]["code"], "unauthenticated",
            "GET {uri}: {}",
            resp.body
        );
    }

    let logout = env
        .request(Method::POST, "/api/auth/logout", None, None, None, None)
        .await;
    assert_eq!(logout.status, StatusCode::UNAUTHORIZED);

    let me_anon = env.get_anon("/api/auth/me").await;
    assert_eq!(me_anon.status, StatusCode::UNAUTHORIZED);
    assert_eq!(
        me_anon.header("cache-control"),
        Some("no-store"),
        "API responses must not be cached"
    );

    let unknown = env.get_anon("/api/does-not-exist").await;
    assert_eq!(unknown.status, StatusCode::NOT_FOUND);
    assert_eq!(unknown.json["error"]["code"], "not_found");
}

#[tokio::test]
async fn admin_login_returns_profile_and_allowlisted_guilds() {
    let env = setup_env().await;
    seed_snapshot(
        &env,
        "snap-a",
        GUILD_A,
        "Alpha Server",
        "admin-1",
        "completed",
    )
    .await;

    let admin = env.login_user("admin-1").await;
    let me = env.get("/api/auth/me", &admin).await;
    assert_eq!(me.status, StatusCode::OK);
    assert_eq!(me.json["user"]["id"], "admin-1");
    assert_eq!(me.json["is_admin"], true);
    assert!(
        me.json["csrf_token"]
            .as_str()
            .map(|s| !s.is_empty())
            .unwrap_or(false)
    );
    assert!(
        !me.body.contains("access-"),
        "OAuth tokens must never be sent to the browser"
    );

    let guilds = env.get("/api/guilds", &admin).await;
    assert_eq!(guilds.status, StatusCode::OK, "{}", guilds.body);
    let items = guilds.json["guilds"].as_array().unwrap();
    assert_eq!(items.len(), 2, "allowlisted admins see every bot guild");
    for item in items {
        assert_eq!(item["role"], "admin");
    }
    let alpha = items.iter().find(|g| g["id"] == GUILD_A).unwrap();
    assert_eq!(alpha["snapshot_count"], 1);
    assert_eq!(alpha["latest_snapshot_id"], "snap-a");
    assert!(alpha["active_scan_id"].is_null());
    let beta = items.iter().find(|g| g["id"] == GUILD_B).unwrap();
    assert_eq!(beta["snapshot_count"], 0);
    assert!(beta["latest_snapshot_id"].is_null());
}

#[tokio::test]
async fn oauth_callback_validates_issuer_state_and_scope() {
    let env = setup_env().await;

    // Invalid state
    let bad = env
        .get_anon("/api/auth/callback?code=x&state=unknown&iss=https%3A%2F%2Fdiscord.com")
        .await;
    assert_eq!(bad.status, StatusCode::SEE_OTHER);
    assert_eq!(bad.header("location"), Some("/login?error=invalid_state"));

    // Denied authorization
    let denied = env.get_anon("/api/auth/callback?error=access_denied").await;
    assert_eq!(
        denied.header("location"),
        Some("/login?error=access_denied")
    );

    // The state must be bound to the browser via the short-lived state cookie.
    let (state, state_cookie) = env.start_oauth().await;
    let code = env.mock.issue_code("admin-1");
    let no_cookie = env
        .get_anon(&format!(
            "/api/auth/callback?code={code}&state={state}&iss=https%3A%2F%2Fdiscord.com"
        ))
        .await;
    assert_eq!(
        no_cookie.header("location"),
        Some("/login?error=invalid_state")
    );
    let wrong_cookie = env
        .get_with_cookie(
            &format!("/api/auth/callback?code={code}&state={state}&iss=https%3A%2F%2Fdiscord.com"),
            "eva_oauth_state=some-other-state",
        )
        .await;
    assert_eq!(
        wrong_cookie.header("location"),
        Some("/login?error=invalid_state")
    );

    // A wrong issuer fails without consuming the server-side state.
    let wrong_iss = env
        .get_with_cookie(
            &format!(
                "/api/auth/callback?code=whatever&state={state}&iss=https%3A%2F%2Fevil.example"
            ),
            &state_cookie,
        )
        .await;
    assert_eq!(
        wrong_iss.header("location"),
        Some("/login?error=oauth_failed")
    );

    let good = env
        .get_with_cookie(
            &format!("/api/auth/callback?code={code}&state={state}&iss=https%3A%2F%2Fdiscord.com"),
            &state_cookie,
        )
        .await;
    assert_eq!(good.status, StatusCode::SEE_OTHER);
    assert_eq!(good.header("location"), Some("/"));
    let set_cookies: Vec<String> = good
        .headers
        .get_all("set-cookie")
        .iter()
        .filter_map(|v| v.to_str().ok().map(ToOwned::to_owned))
        .collect();
    assert!(
        set_cookies.iter().any(|c| c.starts_with("eva_session=")),
        "session cookie missing: {set_cookies:?}"
    );
    assert!(
        set_cookies
            .iter()
            .any(|c| c.starts_with("eva_oauth_state=") && c.contains("Max-Age=0")),
        "state cookie not cleared: {set_cookies:?}"
    );

    // State is single-use.
    let replay = env
        .get_with_cookie(
            &format!("/api/auth/callback?code={code}&state={state}&iss=https%3A%2F%2Fdiscord.com"),
            &state_cookie,
        )
        .await;
    assert_eq!(
        replay.header("location"),
        Some("/login?error=invalid_state")
    );

    // Missing guilds scope is rejected.
    env.mock.set_oauth_scope("identify");
    let (state2, state_cookie2) = env.start_oauth().await;
    let code2 = env.mock.issue_code("admin-1");
    let missing_scope = env
        .get_with_cookie(
            &format!(
                "/api/auth/callback?code={code2}&state={state2}&iss=https%3A%2F%2Fdiscord.com"
            ),
            &state_cookie2,
        )
        .await;
    assert_eq!(
        missing_scope.header("location"),
        Some("/login?error=missing_scope")
    );
    assert!(
        !env.mock
            .state
            .inner
            .lock()
            .unwrap()
            .revoked_tokens
            .is_empty()
    );
}

#[tokio::test]
async fn csrf_and_origin_are_required_for_admin_mutations() {
    let env = setup_env().await;
    let admin = env.login_user("admin-1").await;

    let no_csrf = env
        .request(
            Method::POST,
            &format!("/api/guilds/{GUILD_A}/scans"),
            Some(serde_json::json!({})),
            Some(&admin.cookie),
            None,
            Some("http://localhost:5173"),
        )
        .await;
    assert_eq!(no_csrf.status, StatusCode::FORBIDDEN, "{}", no_csrf.body);
    assert_eq!(no_csrf.json["error"]["code"], "forbidden");

    let wrong_csrf = env
        .request(
            Method::POST,
            &format!("/api/guilds/{GUILD_A}/scans"),
            Some(serde_json::json!({})),
            Some(&admin.cookie),
            Some("wrong-token"),
            Some("http://localhost:5173"),
        )
        .await;
    assert_eq!(wrong_csrf.status, StatusCode::FORBIDDEN);

    let wrong_origin = env
        .request(
            Method::POST,
            &format!("/api/guilds/{GUILD_A}/scans"),
            Some(serde_json::json!({})),
            Some(&admin.cookie),
            Some(&admin.csrf),
            Some("http://evil.example"),
        )
        .await;
    assert_eq!(wrong_origin.status, StatusCode::FORBIDDEN);
    assert_eq!(wrong_origin.json["error"]["code"], "forbidden");

    let logout_no_csrf = env
        .request(
            Method::POST,
            "/api/auth/logout",
            None,
            Some(&admin.cookie),
            None,
            None,
        )
        .await;
    assert_eq!(logout_no_csrf.status, StatusCode::FORBIDDEN);

    // Without an Origin header, a cross-origin Referer is still rejected.
    {
        use axum::body::Body;
        use axum::http::Request;
        use tower::ServiceExt;
        let wrong_referer = env
            .app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri(format!("/api/guilds/{GUILD_A}/scans"))
                    .header("cookie", &admin.cookie)
                    .header("x-csrf-token", &admin.csrf)
                    .header("referer", "http://evil.example/attack")
                    .header("content-type", "application/json")
                    .body(Body::from("{}"))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(wrong_referer.status(), StatusCode::FORBIDDEN);
    }

    // No scan rows were created by the rejected requests.
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM scans")
        .fetch_one(&env.state.db)
        .await
        .unwrap();
    assert_eq!(count, 0);
}

#[tokio::test]
async fn viewers_have_read_only_access_to_completed_snapshots_of_their_guilds() {
    let env = setup_env().await;
    seed_snapshot(
        &env,
        "snap-a",
        GUILD_A,
        "Alpha Server",
        "admin-1",
        "completed",
    )
    .await;
    seed_snapshot_user(&env, "snap-a", "member-a", "Member A").await;
    // Another completed snapshot in the same guild without member-a's data: hidden from
    // member-a (and not counted in their guild card) but visible to admins.
    seed_snapshot(
        &env,
        "snap-a-hidden",
        GUILD_A,
        "Alpha Server",
        "admin-1",
        "completed",
    )
    .await;
    seed_snapshot(
        &env,
        "snap-b",
        GUILD_B,
        "Beta Server",
        "admin-1",
        "completed",
    )
    .await;
    seed_snapshot_user(&env, "snap-b", "member-b", "Member B").await;
    seed_snapshot(
        &env,
        "snap-a-live",
        GUILD_A,
        "Alpha Server",
        "admin-1",
        "running",
    )
    .await;

    let member = env.login_user("member-a").await;
    let me = env.get("/api/auth/me", &member).await;
    assert_eq!(me.json["is_admin"], false);

    let guilds = env.get("/api/guilds", &member).await;
    assert_eq!(guilds.status, StatusCode::OK);
    let items = guilds.json["guilds"].as_array().unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["id"], GUILD_A);
    assert_eq!(items[0]["role"], "viewer");
    assert_eq!(items[0]["snapshot_count"], 1);
    assert_eq!(items[0]["latest_snapshot_id"], "snap-a");
    assert!(
        items[0]["active_scan_id"].is_null(),
        "viewers never see live scan state"
    );

    let snapshots = env.get("/api/snapshots", &member).await;
    assert_eq!(snapshots.status, StatusCode::OK);
    let snaps = snapshots.json["snapshots"].as_array().unwrap();
    assert_eq!(snaps.len(), 1);
    assert_eq!(snaps[0]["id"], "snap-a");

    let summary = env.get("/api/snapshots/snap-a/summary", &member).await;
    assert_eq!(summary.status, StatusCode::OK, "{}", summary.body);
    assert_eq!(summary.json["snapshot"]["id"], "snap-a");
    assert_eq!(summary.json["coverage"]["channels_total"], 1);

    let emojis = env.get("/api/snapshots/snap-a/emojis", &member).await;
    assert_eq!(emojis.status, StatusCode::OK, "{}", emojis.body);
    assert_eq!(emojis.json["items"].as_array().unwrap().len(), 0);

    // Same guild, non-existent, incomplete, and no-personal-data snapshots are indistinguishable.
    for uri in [
        "/api/snapshots/snap-a-hidden/summary",
        "/api/snapshots/snap-a-hidden/me",
        "/api/snapshots/snap-b/summary",
        "/api/snapshots/snap-a-live/summary",
        "/api/snapshots/does-not-exist/summary",
    ] {
        let resp = env.get(uri, &member).await;
        assert_eq!(
            resp.status,
            StatusCode::NOT_FOUND,
            "GET {uri}: {}",
            resp.body
        );
    }

    // Viewer is denied every admin-only endpoint, even with valid CSRF headers.
    assert_eq!(
        env.get("/api/scans", &member).await.status,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        env.get("/api/scans/snap-a", &member).await.status,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        env.get(&format!("/api/guilds/{GUILD_A}/scan-setup"), &member)
            .await
            .status,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        env.post_viewer(
            &format!("/api/guilds/{GUILD_A}/scans"),
            serde_json::json!({}),
            &member
        )
        .await
        .status,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        env.post_viewer("/api/scans/snap-a/cancel", serde_json::json!({}), &member)
            .await
            .status,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        env.post_viewer("/api/scans/snap-a/resume", serde_json::json!({}), &member)
            .await
            .status,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        env.delete_admin("/api/scans/snap-a", &member).await.status,
        StatusCode::FORBIDDEN
    );

    // A member of Beta only sees Beta's completed snapshot.
    let member_b = env.login_user("member-b").await;
    let snaps_b = env.get("/api/snapshots", &member_b).await;
    assert_eq!(snaps_b.json["snapshots"].as_array().unwrap().len(), 1);
    assert_eq!(snaps_b.json["snapshots"][0]["id"], "snap-b");
    assert_eq!(
        env.get("/api/snapshots/snap-a/summary", &member_b)
            .await
            .status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        env.get("/api/snapshots/snap-b/summary", &member_b)
            .await
            .status,
        StatusCode::OK
    );

    // Outsiders see no guilds and no snapshots.
    let outsider = env.login_user("outsider").await;
    assert_eq!(
        env.get("/api/guilds", &outsider).await.json["guilds"]
            .as_array()
            .unwrap()
            .len(),
        0
    );
    assert_eq!(
        env.get("/api/snapshots", &outsider).await.json["snapshots"]
            .as_array()
            .unwrap()
            .len(),
        0
    );
    assert_eq!(
        env.get("/api/snapshots/snap-a/summary", &outsider)
            .await
            .status,
        StatusCode::NOT_FOUND
    );

    // Admins can inspect every completed snapshot and manage/list all scans (including incomplete).
    let admin = env.login_user("admin-1").await;
    let admin_snaps = env.get("/api/snapshots", &admin).await;
    assert_eq!(admin_snaps.json["snapshots"].as_array().unwrap().len(), 3);
    let admin_scans = env.get("/api/scans", &admin).await;
    assert_eq!(admin_scans.status, StatusCode::OK);
    assert_eq!(admin_scans.json["scans"].as_array().unwrap().len(), 4);
    assert_eq!(
        env.get("/api/scans/snap-a-live", &admin).await.status,
        StatusCode::OK
    );
    // But incomplete scan data is still not exposed through snapshot analytics, even to admins.
    assert_eq!(
        env.get("/api/snapshots/snap-a-live/summary", &admin)
            .await
            .status,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn memberships_refresh_tokens_refresh_and_access_is_revoked_after_leaving() {
    let env = spawn_env(TestEnvOptions {
        admins: vec!["admin-1".to_string()],
        membership_refresh_secs: 0,
        ..Default::default()
    })
    .await;
    env.mock.add_guild(&DiscordGuild {
        id: GUILD_A.to_string(),
        name: "Alpha Server".to_string(),
        icon: None,
    });
    env.mock.add_oauth_user(&human_user("member-a", "Member A"));
    env.mock.set_user_guilds("member-a", &[GUILD_A]);
    seed_snapshot(
        &env,
        "snap-a",
        GUILD_A,
        "Alpha Server",
        "admin-1",
        "completed",
    )
    .await;
    seed_snapshot_user(&env, "snap-a", "member-a", "Member A").await;

    let member = env.login_user("member-a").await;
    assert_eq!(
        env.get("/api/snapshots/snap-a/summary", &member)
            .await
            .status,
        StatusCode::OK
    );

    // Force the stored access token to look expired. The backend must refresh it with the
    // refresh token and continue serving the request.
    let before_counter = env.mock.state.inner.lock().unwrap().token_counter;
    env.mock.expire_access_tokens_for("member-a");
    sqlx::query("UPDATE sessions SET token_expires_at = 0 WHERE user_id = 'member-a'")
        .execute(&env.state.db)
        .await
        .unwrap();
    let after_refresh = env.get("/api/snapshots/snap-a/summary", &member).await;
    assert_eq!(
        after_refresh.status,
        StatusCode::OK,
        "{}",
        after_refresh.body
    );
    assert!(
        env.mock.state.inner.lock().unwrap().token_counter > before_counter,
        "refresh token should have been exchanged"
    );

    // Removing the user from the guild revokes access on the next refresh.
    env.mock.set_user_guilds("member-a", &[]);
    let revoked = env.get("/api/snapshots/snap-a/summary", &member).await;
    assert_eq!(revoked.status, StatusCode::NOT_FOUND, "{}", revoked.body);
    let guilds = env.get("/api/guilds", &member).await;
    assert_eq!(guilds.json["guilds"].as_array().unwrap().len(), 0);

    // If Discord rejects both access and refresh tokens, the local session is invalidated.
    env.mock.set_user_guilds("member-a", &[GUILD_A]);
    env.mock.expire_access_tokens_for("member-a");
    env.mock.state.inner.lock().unwrap().refresh_tokens.clear();
    sqlx::query("UPDATE sessions SET token_expires_at = 0 WHERE user_id = 'member-a'")
        .execute(&env.state.db)
        .await
        .unwrap();
    let expired = env.get("/api/snapshots/snap-a/summary", &member).await;
    assert_eq!(expired.status, StatusCode::UNAUTHORIZED, "{}", expired.body);
    let me = env.get("/api/auth/me", &member).await;
    assert_eq!(me.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn spa_fallback_serves_index_with_ok_for_client_routes_but_not_for_unknown_api_paths() {
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    let env = setup_env().await;
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("index.html"),
        "<!doctype html><title>SPA shell</title>",
    )
    .unwrap();
    let app = emote_analyzer::build_app(env.state.clone(), Some(dir.path().to_path_buf()));

    let page = app
        .clone()
        .oneshot(
            axum::http::Request::builder()
                .uri("/snapshots/12f45ed0-0000-0000-0000-000000000000?tab=reactions")
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(page.status(), StatusCode::OK);
    let body = page.into_body().collect().await.unwrap().to_bytes();
    assert!(String::from_utf8_lossy(&body).contains("SPA shell"));

    // API 404s still return the JSON error envelope rather than the SPA shell.
    let api = app
        .clone()
        .oneshot(
            axum::http::Request::builder()
                .uri("/api/not-a-route")
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(api.status(), StatusCode::NOT_FOUND);
    let body = api.into_body().collect().await.unwrap().to_bytes();
    let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json["error"]["code"], "not_found");

    let health = app
        .oneshot(
            axum::http::Request::builder()
                .uri("/api/health")
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(health.status(), StatusCode::OK);
}

#[tokio::test]
async fn logout_requires_csrf_revokes_discord_token_and_clears_cookie() {
    let env = setup_env().await;
    let admin = env.login_user("admin-1").await;

    let logout = env
        .post_admin("/api/auth/logout", serde_json::json!({}), &admin)
        .await;
    assert_eq!(logout.status, StatusCode::OK, "{}", logout.body);
    assert_eq!(logout.json["ok"], true);
    let set_cookie = logout.header("set-cookie").unwrap_or("");
    assert!(
        set_cookie.contains("Max-Age=0"),
        "cookie not cleared: {set_cookie}"
    );
    assert!(
        !env.mock
            .state
            .inner
            .lock()
            .unwrap()
            .revoked_tokens
            .is_empty(),
        "Discord token should be revoked on logout"
    );

    let me = env.get("/api/auth/me", &admin).await;
    assert_eq!(me.status, StatusCode::UNAUTHORIZED);
}
