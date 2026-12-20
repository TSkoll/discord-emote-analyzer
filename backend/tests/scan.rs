mod common;

use std::time::Duration;

use axum::http::StatusCode;
use serde_json::{Value, json};

use common::*;
use emote_analyzer::discord::models::*;

const GUILD: &str = "100000000000000100";
const CATEGORY: &str = "200000000000000100";
const T1: &str = "300000000000000101"; // #general
const T2: &str = "300000000000000102"; // #media
const FORUM: &str = "300000000000000103"; // #memes
const TH1: &str = "400000000000000101"; // active thread under forum
const TH2: &str = "400000000000000102"; // active thread under T1
const TH3: &str = "400000000000000103"; // archived public thread under T1

const EMOJI_PEPE: &str = "500000000000000101";
const EMOJI_UNUSED: &str = "500000000000000102";
const EMOJI_EXT: &str = "777777777777777777";
const STICKER_GUILD: &str = "600000000000000101";
const STICKER_UNUSED: &str = "600000000000000102";
const STICKER_OTHER: &str = "620000000000000109";

const ALICE: &str = "800000000000000101";
const BOB: &str = "800000000000000102";
const CARA: &str = "800000000000000103";
const DAN: &str = "800000000000000104";
const EVE: &str = "800000000000000105";
const HELPER_BOT: &str = "800000000000000106";

const MSG_OLD: &str = "900000000000000001";
const MSG_ARCHIVED: &str = "900000000000000002";
const MSG_ALICE: &str = "900000000000000003";
const MSG_BOB: &str = "900000000000000004";
const MSG_BOT: &str = "900000000000000005";
const MSG_THREAD_FORUM: &str = "900000000000000006";
const MSG_THREAD_GENERAL: &str = "900000000000000007";

const JAN_09: &str = "2026-01-09T12:00:00+00:00";
const JAN_10: &str = "2026-01-10T12:00:00+00:00";
const JAN_11: &str = "2026-01-11T12:00:00+00:00";
const JAN_12: &str = "2026-01-12T12:00:00+00:00";
const JAN_13: &str = "2026-01-13T12:00:00+00:00";
const JAN_14: &str = "2026-01-14T12:00:00+00:00";
const DEC_01: &str = "2025-12-01T12:00:00+00:00";

async fn setup_fixture() -> TestEnv {
    let env = spawn_env(TestEnvOptions {
        admins: vec!["admin-1".to_string()],
        ..Default::default()
    })
    .await;
    let mock = &env.mock;
    mock.add_guild(&DiscordGuild {
        id: GUILD.to_string(),
        name: "Fixture Server".to_string(),
        icon: Some("iconhash".to_string()),
    });
    mock.add_channel(GUILD, &category_channel(CATEGORY, "Text Channels", 0));
    mock.add_channel(
        GUILD,
        &guild_channel(T1, CHANNEL_GUILD_TEXT, "general", Some(CATEGORY), 0),
    );
    mock.add_channel(
        GUILD,
        &guild_channel(T2, CHANNEL_GUILD_TEXT, "media", Some(CATEGORY), 1),
    );
    mock.add_channel(
        GUILD,
        &guild_channel(FORUM, CHANNEL_GUILD_FORUM, "memes", Some(CATEGORY), 2),
    );

    let mut active_forum = thread_channel(TH1, CHANNEL_PUBLIC_THREAD, "Cool post", FORUM, JAN_13);
    active_forum.thread_metadata = Some(ThreadMetadata {
        archived: Some(false),
        archive_timestamp: Some(JAN_13.to_string()),
    });
    mock.add_active_thread(GUILD, &active_forum);
    let mut active_general = thread_channel(TH2, CHANNEL_PUBLIC_THREAD, "Off-topic", T1, JAN_14);
    active_general.thread_metadata = Some(ThreadMetadata {
        archived: Some(false),
        archive_timestamp: Some(JAN_14.to_string()),
    });
    mock.add_active_thread(GUILD, &active_general);
    mock.add_archived_thread(
        T1,
        &thread_channel(TH3, CHANNEL_PUBLIC_THREAD, "Old thread", T1, JAN_09),
    );

    mock.set_emojis(
        GUILD,
        vec![
            guild_emoji(EMOJI_PEPE, "pepe", false, true),
            guild_emoji(EMOJI_UNUSED, "unused", true, true),
        ],
    );
    mock.set_stickers(
        GUILD,
        vec![
            guild_sticker(STICKER_GUILD, "guild-wave", 1),
            guild_sticker(STICKER_UNUSED, "guild-unused", 2),
        ],
    );

    // T1: Alice's message with custom/Unicode emoji, external emoji, and reactions.
    mock.add_message(
        T1,
        message(
            MSG_ALICE,
            human_user(ALICE, "Alice"),
            &format!("hey <:pepe:{EMOJI_PEPE}> 🔥 <:ext:{EMOJI_EXT}> 🔥"),
            JAN_10,
            vec![],
            Some(vec![
                reaction(unicode_emoji("🔥"), 3, 2, 1),
                reaction(custom_emoji("pepe", EMOJI_PEPE), 1, 1, 0),
            ]),
        ),
    );
    mock.set_reaction_users(
        T1,
        MSG_ALICE,
        "🔥",
        0,
        vec![human_user(BOB, "Bob"), human_user(CARA, "Cara")],
    );
    mock.set_reaction_users(T1, MSG_ALICE, "🔥", 1, vec![human_user(DAN, "Dan")]);
    mock.set_reaction_users(
        T1,
        MSG_ALICE,
        &format!("pepe:{EMOJI_PEPE}"),
        0,
        vec![human_user(BOB, "Bob")],
    );

    // T1: Bob's message with repeated emoji and two stickers (guild + non-guild).
    mock.add_message(
        T1,
        message(
            MSG_BOB,
            human_user(BOB, "Bob"),
            &format!("🔥🔥 <:pepe:{EMOJI_PEPE}>"),
            JAN_11,
            vec![
                sticker_item(STICKER_GUILD, "guild-wave", 1),
                sticker_item(STICKER_OTHER, "standard-party", 2),
            ],
            None,
        ),
    );

    // T2: an old message (for date filtering) and a bot message that a human reacted to.
    mock.add_message(
        T2,
        message(
            MSG_OLD,
            human_user(CARA, "Cara"),
            "old 🔥",
            DEC_01,
            vec![],
            None,
        ),
    );
    mock.add_message(
        T2,
        message(
            MSG_BOT,
            bot_user(HELPER_BOT, "Helper"),
            "🔥",
            JAN_12,
            vec![sticker_item(STICKER_GUILD, "guild-wave", 1)],
            Some(vec![reaction(unicode_emoji("🔥"), 1, 1, 0)]),
        ),
    );
    mock.set_reaction_users(T2, MSG_BOT, "🔥", 0, vec![human_user(EVE, "Eve")]);

    // Threads
    mock.add_message(
        TH1,
        message(
            MSG_THREAD_FORUM,
            human_user(CARA, "Cara"),
            "thread 🔥",
            JAN_13,
            vec![],
            None,
        ),
    );
    mock.add_message(
        TH2,
        message(
            MSG_THREAD_GENERAL,
            human_user(DAN, "Dan"),
            &format!("offtopic <:pepe:{EMOJI_PEPE}>"),
            JAN_14,
            vec![],
            None,
        ),
    );
    mock.add_message(
        TH3,
        message(
            MSG_ARCHIVED,
            human_user(ALICE, "Alice"),
            "archived 🎉",
            JAN_09,
            vec![],
            None,
        ),
    );

    mock.add_oauth_user(&human_user("admin-1", "Admin"));
    mock.set_user_guilds("admin-1", &[GUILD]);
    mock.add_oauth_user(&human_user("member-1", "Member One"));
    mock.set_user_guilds("member-1", &[GUILD]);
    mock.add_oauth_user(&human_user(ALICE, "Alice"));
    mock.set_user_guilds(ALICE, &[GUILD]);
    mock.add_oauth_user(&human_user(EVE, "Eve"));
    mock.set_user_guilds(EVE, &[GUILD]);

    env
}

async fn wait_for_status(
    env: &TestEnv,
    session: &Session,
    scan_id: &str,
    wanted: &[&str],
) -> Value {
    let path = format!("/api/scans/{scan_id}");
    let mut last = Value::Null;
    for _ in 0..600 {
        let resp = env.get(&path, session).await;
        if resp.status == StatusCode::OK {
            last = resp.json.clone();
            let status = last["scan"]["status"].as_str().unwrap_or("");
            if wanted.contains(&status) {
                return last;
            }
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("timed out waiting for scan status {wanted:?}; last response: {last}");
}

#[tokio::test]
async fn admin_scan_end_to_end_with_full_analytics() {
    let env = setup_fixture().await;
    let admin = env.login_user("admin-1").await;

    // Scan setup preflight lists message-bearing channels and inventories.
    let setup = env
        .get(&format!("/api/guilds/{GUILD}/scan-setup"), &admin)
        .await;
    assert_eq!(setup.status, StatusCode::OK, "{}", setup.body);
    assert_eq!(setup.json["guild"]["name"], "Fixture Server");
    let setup_channels = setup.json["channels"].as_array().unwrap();
    assert_eq!(setup_channels.len(), 3);
    assert_eq!(setup.json["emoji_count"], 2);
    assert_eq!(setup.json["sticker_count"], 2);

    let created = env
        .post_admin(&format!("/api/guilds/{GUILD}/scans"), json!({}), &admin)
        .await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.body);
    let scan_id = created.json["scan"]["id"].as_str().unwrap().to_string();
    assert!(created.json["channels"].is_array());

    let detail = wait_for_status(&env, &admin, &scan_id, &["completed", "failed"]).await;
    assert_eq!(detail["scan"]["status"], "completed", "{detail}");
    assert_eq!(detail["scan"]["progress"]["channels_total"], 5);
    assert_eq!(detail["scan"]["progress"]["channels_done"], 5);
    assert_eq!(detail["scan"]["progress"]["channels_skipped"], 0);
    assert_eq!(detail["scan"]["progress"]["channels_failed"], 0);
    assert_eq!(detail["scan"]["progress"]["channels_remaining"], 0);
    assert_eq!(detail["scan"]["progress"]["messages_scanned"], 7);
    assert_eq!(detail["scan"]["progress"]["messages_included"], 7);
    assert_eq!(detail["scan"]["progress"]["emoji_occurrences"], 12);
    assert_eq!(detail["scan"]["progress"]["reaction_adds"], 5);
    assert_eq!(detail["scan"]["progress"]["stickers_sent"], 3);
    assert_eq!(detail["warnings"].as_array().unwrap().len(), 0);
    let channels = detail["channels"].as_array().unwrap();
    assert_eq!(channels.len(), 5);
    assert!(channels.iter().all(|c| c["status"] == "done"));
    let names: Vec<&str> = channels
        .iter()
        .map(|c| c["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        vec!["general", "media", "Cool post", "Off-topic", "Old thread"]
    );
    assert_eq!(channels[2]["parent_name"], "memes");
    assert_eq!(channels[3]["parent_name"], "general");

    // ---- Summary (defaults: human members only) ----
    let snap = format!("/api/snapshots/{scan_id}");
    let summary = env.get(&format!("{snap}/summary"), &admin).await;
    assert_eq!(summary.status, StatusCode::OK, "{}", summary.body);
    let totals = &summary.json["totals"];
    assert_eq!(totals["messages_sent"], 6);
    assert_eq!(totals["total_actions"], 18);
    assert_eq!(totals["message_emoji_occurrences"], 11);
    assert_eq!(totals["message_emoji_custom_occurrences"], 4);
    assert_eq!(totals["message_emoji_unicode_occurrences"], 7);
    assert_eq!(totals["messages_with_emoji"], 6);
    assert_eq!(totals["emoji_users"], 4);
    assert_eq!(totals["unique_message_emojis"], 4);
    assert_eq!(totals["reaction_adds"], 5);
    assert_eq!(totals["reaction_normal_adds"], 4);
    assert_eq!(totals["reaction_burst_adds"], 1);
    assert_eq!(totals["reacted_messages"], 2);
    assert_eq!(totals["reaction_users"], 4);
    assert_eq!(totals["unique_reaction_emojis"], 2);
    assert_eq!(totals["sticker_sends"], 2);
    assert_eq!(totals["messages_with_stickers"], 1);
    assert_eq!(totals["sticker_users"], 1);
    assert_eq!(totals["unique_stickers"], 2);
    assert_eq!(totals["unique_members"], 5);
    assert_eq!(summary.json["coverage"]["channels_done"], 5);
    assert_eq!(
        summary.json["available_filters"]["channels"]
            .as_array()
            .unwrap()
            .len(),
        5
    );
    assert_eq!(summary.json["snapshot"]["guild_name"], "Fixture Server");

    // Including bots and webhooks adds the bot's message emoji and sticker.
    let all = env
        .get(&format!("{snap}/summary?author_scope=all"), &admin)
        .await;
    assert_eq!(all.json["totals"]["message_emoji_occurrences"], 12);
    assert_eq!(all.json["totals"]["sticker_sends"], 3);
    assert_eq!(all.json["totals"]["reaction_adds"], 5);
    assert_eq!(all.json["totals"]["unique_members"], 6);
    assert_eq!(
        all.json["totals"]["messages_sent"], 7,
        "bot message adds to message volume"
    );
    assert_eq!(all.json["totals"]["total_actions"], 20);

    // Super reaction filter only.
    let super_only = env
        .get(&format!("{snap}/summary?reaction_kind=super"), &admin)
        .await;
    assert_eq!(super_only.json["totals"]["reaction_adds"], 1);
    assert_eq!(super_only.json["totals"]["reaction_burst_adds"], 1);
    assert_eq!(super_only.json["totals"]["reaction_normal_adds"], 0);
    assert_eq!(super_only.json["totals"]["reaction_users"], 1);
    assert_eq!(super_only.json["totals"]["messages_sent"], 6);
    assert_eq!(super_only.json["totals"]["total_actions"], 14);

    // ---- Emoji leaderboard (message content) ----
    let emojis = env.get(&format!("{snap}/emojis"), &admin).await;
    assert_eq!(emojis.status, StatusCode::OK, "{}", emojis.body);
    assert_eq!(emojis.json["usage"], "messages");
    assert_eq!(emojis.json["total"], 4);
    assert_eq!(emojis.json["scope_count"], 11);
    let items = emojis.json["items"].as_array().unwrap();
    assert_eq!(items.len(), 4);
    assert_eq!(items[0]["emoji_key"], "unicode:🔥");
    assert_eq!(items[0]["count"], 6);
    assert_eq!(items[0]["messages"], 4);
    assert_eq!(items[0]["unique_users"], 3);
    assert_eq!(items[0]["source"], "unicode");
    assert!((items[0]["share"].as_f64().unwrap() - 6.0 / 11.0).abs() < 1e-9);

    let pepe = items
        .iter()
        .find(|i| i["emoji_key"] == format!("custom:{EMOJI_PEPE}"))
        .unwrap();
    assert_eq!(pepe["name"], "pepe");
    assert_eq!(pepe["display"], "pepe");
    assert_eq!(pepe["custom_emoji_id"], EMOJI_PEPE);
    assert_eq!(pepe["kind"], "custom");
    assert_eq!(pepe["source"], "guild");
    assert_eq!(pepe["count"], 3);
    assert_eq!(pepe["messages"], 3);
    assert_eq!(pepe["unique_users"], 3);
    assert!(pepe.get("normal_count").is_none());

    let ext = items
        .iter()
        .find(|i| i["emoji_key"] == format!("custom:{EMOJI_EXT}"))
        .unwrap();
    assert_eq!(ext["source"], "external");
    assert_eq!(ext["count"], 1);
    let party = items
        .iter()
        .find(|i| i["emoji_key"] == "unicode:🎉")
        .unwrap();
    assert_eq!(party["name"], "party popper");
    assert_eq!(party["count"], 1);

    let search = env.get(&format!("{snap}/emojis?q=pepe"), &admin).await;
    assert_eq!(search.json["total"], 1);
    assert_eq!(search.json["scope_count"], 11);
    assert_eq!(search.json["items"].as_array().unwrap().len(), 1);

    let top2 = env
        .get(
            &format!("{snap}/emojis?limit=2&offset=1&sort=count"),
            &admin,
        )
        .await;
    assert_eq!(top2.json["total"], 4);
    assert_eq!(top2.json["items"].as_array().unwrap().len(), 2);
    assert_eq!(
        top2.json["items"][0]["emoji_key"],
        format!("custom:{EMOJI_PEPE}")
    );

    // ---- Reaction leaderboard ----
    let reactions = env
        .get(&format!("{snap}/emojis?kind=reactions"), &admin)
        .await;
    assert_eq!(reactions.status, StatusCode::OK, "{}", reactions.body);
    assert_eq!(reactions.json["usage"], "reactions");
    assert_eq!(reactions.json["total"], 2);
    assert_eq!(reactions.json["scope_count"], 5);
    let ritems = reactions.json["items"].as_array().unwrap();
    let fire = ritems
        .iter()
        .find(|i| i["emoji_key"] == "unicode:🔥")
        .unwrap();
    assert_eq!(fire["count"], 4);
    assert_eq!(fire["normal_count"], 3);
    assert_eq!(fire["burst_count"], 1);
    assert_eq!(fire["messages"], 2);
    assert_eq!(fire["unique_users"], 4);
    assert!((fire["share"].as_f64().unwrap() - 0.8).abs() < 1e-9);
    let pepe_r = ritems
        .iter()
        .find(|i| i["emoji_key"] == format!("custom:{EMOJI_PEPE}"))
        .unwrap();
    assert_eq!(pepe_r["count"], 1);
    assert_eq!(pepe_r["normal_count"], 1);
    assert_eq!(pepe_r["burst_count"], 0);
    assert_eq!(pepe_r["messages"], 1);
    assert_eq!(pepe_r["unique_users"], 1);

    let super_reactions = env
        .get(
            &format!("{snap}/emojis?kind=reactions&reaction_kind=super"),
            &admin,
        )
        .await;
    assert_eq!(super_reactions.json["scope_count"], 1);
    let sitems = super_reactions.json["items"].as_array().unwrap();
    assert_eq!(sitems.len(), 1);
    assert_eq!(sitems[0]["count"], 1);
    assert_eq!(sitems[0]["burst_count"], 1);
    assert_eq!(sitems[0]["normal_count"], 0);

    // ---- Stickers ----
    let stickers = env.get(&format!("{snap}/stickers"), &admin).await;
    assert_eq!(stickers.status, StatusCode::OK, "{}", stickers.body);
    assert_eq!(stickers.json["total"], 2);
    assert_eq!(stickers.json["scope_count"], 2);
    let sitems = stickers.json["items"].as_array().unwrap();
    let guild_sticker_row = sitems
        .iter()
        .find(|s| s["sticker_id"] == STICKER_GUILD)
        .unwrap();
    assert_eq!(guild_sticker_row["name"], "guild-wave");
    assert_eq!(guild_sticker_row["source"], "guild");
    assert_eq!(guild_sticker_row["in_guild"], true);
    assert_eq!(guild_sticker_row["count"], 1);
    let other_sticker_row = sitems
        .iter()
        .find(|s| s["sticker_id"] == STICKER_OTHER)
        .unwrap();
    assert_eq!(other_sticker_row["source"], "other");
    assert_eq!(other_sticker_row["in_guild"], false);
    assert_eq!(other_sticker_row["name"], "standard-party");
    let all_stickers = env
        .get(&format!("{snap}/stickers?author_scope=all"), &admin)
        .await;
    let g = all_stickers.json["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["sticker_id"] == STICKER_GUILD)
        .unwrap();
    assert_eq!(g["count"], 2);
    assert_eq!(all_stickers.json["scope_count"], 3);

    // ---- Members ----
    let members = env.get(&format!("{snap}/members"), &admin).await;
    assert_eq!(members.status, StatusCode::OK, "{}", members.body);
    assert_eq!(members.json["total"], 5);
    let mitems = members.json["items"].as_array().unwrap();
    let ids: Vec<&str> = mitems
        .iter()
        .map(|m| m["user"]["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, vec![BOB, ALICE, CARA, DAN, EVE]);
    let bob = &mitems[0];
    assert_eq!(bob["emoji_occurrences"], 3);
    assert_eq!(bob["emoji_messages"], 1);
    assert_eq!(bob["reaction_adds"], 2);
    assert_eq!(bob["normal_reactions"], 2);
    assert_eq!(bob["super_reactions"], 0);
    assert_eq!(bob["sticker_sends"], 2);
    assert_eq!(bob["total_actions"], 7);
    assert_eq!(bob["messages_sent"], 1);
    let alice = &mitems[1];
    assert_eq!(alice["emoji_occurrences"], 5);
    assert_eq!(alice["emoji_messages"], 2);
    assert_eq!(alice["total_actions"], 5);
    assert_eq!(alice["messages_sent"], 2);
    let cara = &mitems[2];
    assert_eq!(cara["messages_sent"], 2);
    let dan = &mitems[3];
    assert_eq!(dan["reaction_adds"], 1);
    assert_eq!(dan["super_reactions"], 1);
    assert_eq!(dan["emoji_occurrences"], 1);
    assert_eq!(dan["messages_sent"], 1);
    let eve = &mitems[4];
    assert_eq!(eve["emoji_occurrences"], 0);
    assert_eq!(eve["reaction_adds"], 1);
    assert_eq!(
        eve["messages_sent"], 0,
        "reaction-only members sent no messages"
    );

    let members_by_emoji = env.get(&format!("{snap}/members?sort=emoji"), &admin).await;
    let order: Vec<&str> = members_by_emoji.json["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["user"]["id"].as_str().unwrap())
        .collect();
    assert_eq!(order, vec![ALICE, BOB, CARA, DAN, EVE]);

    // ---- Channels ----
    let channel_stats = env.get(&format!("{snap}/channels"), &admin).await;
    assert_eq!(
        channel_stats.status,
        StatusCode::OK,
        "{}",
        channel_stats.body
    );
    assert_eq!(channel_stats.json["total"], 5);
    let citems = channel_stats.json["items"].as_array().unwrap();
    let t1 = citems.iter().find(|c| c["channel_id"] == T1).unwrap();
    assert_eq!(t1["name"], "general");
    assert_eq!(t1["emoji_occurrences"], 7);
    assert_eq!(t1["reaction_adds"], 4);
    assert_eq!(t1["sticker_sends"], 2);
    assert_eq!(t1["total_actions"], 13);
    assert_eq!(t1["unique_members"], 4);
    assert_eq!(t1["messages_sent"], 2);
    let t2 = citems.iter().find(|c| c["channel_id"] == T2).unwrap();
    assert_eq!(t2["emoji_occurrences"], 1);
    assert_eq!(t2["reaction_adds"], 1);
    assert_eq!(t2["sticker_sends"], 0);
    assert_eq!(t2["total_actions"], 2);
    assert_eq!(t2["unique_members"], 2);
    assert_eq!(t2["messages_sent"], 1);
    let th1 = citems.iter().find(|c| c["channel_id"] == TH1).unwrap();
    assert_eq!(th1["is_thread"], true);
    assert_eq!(th1["parent_name"], "memes");
    assert_eq!(th1["total_actions"], 1);
    assert_eq!(th1["messages_sent"], 1);

    // ---- Inventory (unused server emoji and stickers) ----
    let inventory = env.get(&format!("{snap}/inventory"), &admin).await;
    assert_eq!(inventory.status, StatusCode::OK, "{}", inventory.body);
    let inv_emojis = inventory.json["emojis"].as_array().unwrap();
    assert_eq!(inv_emojis.len(), 2);
    assert_eq!(inv_emojis[0]["emoji_key"], format!("custom:{EMOJI_UNUSED}"));
    assert_eq!(inv_emojis[0]["total_uses"], 0);
    assert_eq!(inv_emojis[0]["used"], false);
    assert_eq!(inv_emojis[1]["emoji_key"], format!("custom:{EMOJI_PEPE}"));
    assert_eq!(inv_emojis[1]["message_occurrences"], 3);
    assert_eq!(inv_emojis[1]["reaction_adds"], 1);
    assert_eq!(inv_emojis[1]["total_uses"], 4);
    assert_eq!(inv_emojis[1]["used"], true);
    let inv_stickers = inventory.json["stickers"].as_array().unwrap();
    assert_eq!(inv_stickers.len(), 2);
    assert_eq!(inv_stickers[0]["sticker_id"], STICKER_UNUSED);
    assert_eq!(inv_stickers[0]["sends"], 0);
    assert_eq!(inv_stickers[0]["used"], false);
    assert_eq!(inv_stickers[1]["sticker_id"], STICKER_GUILD);
    assert_eq!(inv_stickers[1]["sends"], 1);
    assert_eq!(inv_stickers[1]["used"], true);

    // ---- Time series (UTC daily buckets, zero-filled) ----
    let from_jan09 = "2026-01-09T00:00:00Z";
    let to_jan14 = "2026-01-14T23:59:59Z";
    let from_ms = chrono::DateTime::parse_from_rfc3339(from_jan09)
        .unwrap()
        .timestamp_millis();
    let to_ms = chrono::DateTime::parse_from_rfc3339(to_jan14)
        .unwrap()
        .timestamp_millis();
    let ts = env
        .get(
            &format!("{snap}/timeseries?granularity=day&from={from_ms}&to={to_ms}"),
            &admin,
        )
        .await;
    assert_eq!(ts.status, StatusCode::OK, "{}", ts.body);
    assert_eq!(ts.json["granularity"], "day");
    let points = ts.json["points"].as_array().unwrap();
    assert_eq!(points.len(), 6);
    let sum_emoji: i64 = points
        .iter()
        .map(|p| p["message_emoji"].as_i64().unwrap())
        .sum();
    let sum_reactions: i64 = points.iter().map(|p| p["reaction"].as_i64().unwrap()).sum();
    let sum_stickers: i64 = points.iter().map(|p| p["sticker"].as_i64().unwrap()).sum();
    let sum_messages: i64 = points.iter().map(|p| p["messages"].as_i64().unwrap()).sum();
    assert_eq!(
        (sum_emoji, sum_reactions, sum_stickers, sum_messages),
        (10, 5, 2, 5)
    );
    let jan10_start = chrono::DateTime::parse_from_rfc3339("2026-01-10T00:00:00Z")
        .unwrap()
        .timestamp_millis();
    let jan10 = points
        .iter()
        .find(|p| p["bucket_start"] == jan10_start)
        .unwrap();
    assert_eq!(jan10["messages"], 1);
    assert_eq!(jan10["message_emoji"], 4);
    assert_eq!(jan10["reaction"], 4);
    assert_eq!(jan10["sticker"], 0);
    let jan11 = points
        .iter()
        .find(|p| p["bucket_start"] == jan10_start + 86_400_000)
        .unwrap();
    assert_eq!(jan11["messages"], 1);
    assert_eq!(jan11["message_emoji"], 3);
    assert_eq!(jan11["reaction"], 0);
    assert_eq!(jan11["sticker"], 2);
    // Jan 12 has only the bot's message, which is excluded from the default human scope.
    let jan12 = points
        .iter()
        .find(|p| p["bucket_start"] == jan10_start + 2 * 86_400_000)
        .unwrap();
    assert_eq!(jan12["messages"], 0);
    assert_eq!(
        jan12["reaction"], 1,
        "human reactions to the bot message still count"
    );
    let ts_week = env
        .get(
            &format!("{snap}/timeseries?granularity=week&from={from_ms}&to={to_ms}"),
            &admin,
        )
        .await;
    let wpoints = ts_week.json["points"].as_array().unwrap();
    assert_eq!(wpoints.len(), 2);
    assert_eq!(wpoints[0]["message_emoji"], 8);
    assert_eq!(wpoints[0]["reaction"], 4);
    assert_eq!(wpoints[0]["sticker"], 2);
    assert_eq!(wpoints[0]["messages"], 3);
    assert_eq!(wpoints[1]["message_emoji"], 2);
    assert_eq!(wpoints[1]["reaction"], 1);
    assert_eq!(wpoints[1]["messages"], 2);
    let ts_month = env
        .get(
            &format!("{snap}/timeseries?granularity=month&from={from_ms}&to={to_ms}"),
            &admin,
        )
        .await;
    let mpoints = ts_month.json["points"].as_array().unwrap();
    assert_eq!(mpoints.len(), 1);
    assert_eq!(mpoints[0]["message_emoji"], 10);
    assert_eq!(mpoints[0]["messages"], 5);

    // ---- Filters: date range Jan 12-13 and single channel T1 ----
    let jan12_ms = chrono::DateTime::parse_from_rfc3339("2026-01-12T00:00:00Z")
        .unwrap()
        .timestamp_millis();
    let jan13_end_ms = chrono::DateTime::parse_from_rfc3339("2026-01-13T23:59:59Z")
        .unwrap()
        .timestamp_millis();
    let ranged = env
        .get(
            &format!("{snap}/summary?from={jan12_ms}&to={jan13_end_ms}"),
            &admin,
        )
        .await;
    assert_eq!(ranged.json["totals"]["message_emoji_occurrences"], 1);
    assert_eq!(ranged.json["totals"]["reaction_adds"], 1);
    assert_eq!(ranged.json["totals"]["sticker_sends"], 0);
    assert_eq!(ranged.json["totals"]["total_actions"], 2);
    assert_eq!(ranged.json["totals"]["unique_members"], 2);
    assert_eq!(ranged.json["totals"]["messages_sent"], 1);

    let t1_only = env
        .get(&format!("{snap}/emojis?channels={T1}"), &admin)
        .await;
    assert_eq!(t1_only.json["scope_count"], 7);
    let fire_t1 = t1_only.json["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["emoji_key"] == "unicode:🔥")
        .unwrap();
    assert_eq!(fire_t1["count"], 4);
    let t1_channels = env
        .get(&format!("{snap}/channels?channels={T1}"), &admin)
        .await;
    assert_eq!(t1_channels.json["total"], 1);
    assert_eq!(t1_channels.json["items"][0]["channel_id"], T1);
    assert_eq!(t1_channels.json["items"][0]["messages_sent"], 2);

    // ---- Emoji details ----
    let pepe_detail = env
        .get(
            &format!("{snap}/emojis/detail?emoji_key=custom:{EMOJI_PEPE}&kind=messages"),
            &admin,
        )
        .await;
    assert_eq!(pepe_detail.status, StatusCode::OK, "{}", pepe_detail.body);
    assert_eq!(pepe_detail.json["emoji"]["name"], "pepe");
    assert_eq!(pepe_detail.json["count"], 3);
    assert_eq!(pepe_detail.json["messages"], 3);
    assert_eq!(pepe_detail.json["unique_users"], 3);
    assert!((pepe_detail.json["share"].as_f64().unwrap() - 3.0 / 11.0).abs() < 1e-9);
    let pepe_series = pepe_detail.json["timeseries"].as_array().unwrap();
    let (snapshot_first, snapshot_last, snapshot_day_count) = fixture_snapshot_bounds(&detail);
    assert_eq!(
        pepe_series.len(),
        snapshot_day_count,
        "detail charts span the full snapshot timeline"
    );
    assert_eq!(pepe_series[0]["bucket_start"], snapshot_first);
    assert_eq!(pepe_series.last().unwrap()["bucket_start"], snapshot_last);
    let jan10_ms = chrono::DateTime::parse_from_rfc3339("2026-01-10T00:00:00Z")
        .unwrap()
        .timestamp_millis();
    let day_ms = 86_400_000i64;
    assert_eq!(point_count(pepe_series, jan10_ms), 1);
    assert_eq!(point_count(pepe_series, jan10_ms + day_ms), 1);
    assert_eq!(point_count(pepe_series, jan10_ms + 4 * day_ms), 1);
    assert_eq!(
        pepe_series
            .iter()
            .map(|p| p["count"].as_i64().unwrap())
            .sum::<i64>(),
        3
    );
    let top_users = pepe_detail.json["top_users"].as_array().unwrap();
    assert_eq!(top_users.len(), 3);
    assert_eq!(top_users[0]["user_id"], ALICE);
    assert_eq!(top_users[0]["count"], 1);
    let pepe_channels = pepe_detail.json["channels"].as_array().unwrap();
    assert_eq!(pepe_channels[0]["channel_id"], T1);
    assert_eq!(pepe_channels[0]["count"], 2);

    let fire_detail = env
        .get(
            &format!("{snap}/emojis/detail?kind=reactions&emoji_key=unicode:%F0%9F%94%A5"),
            &admin,
        )
        .await;
    assert_eq!(fire_detail.status, StatusCode::OK, "{}", fire_detail.body);
    assert_eq!(fire_detail.json["count"], 4);
    assert_eq!(fire_detail.json["normal_count"], 3);
    assert_eq!(fire_detail.json["burst_count"], 1);
    assert_eq!(fire_detail.json["unique_users"], 4);

    // ---- Sticker details ----
    let sticker_detail = env
        .get(
            &format!("{snap}/stickers/detail?sticker_id={STICKER_GUILD}"),
            &admin,
        )
        .await;
    assert_eq!(
        sticker_detail.status,
        StatusCode::OK,
        "{}",
        sticker_detail.body
    );
    assert_eq!(sticker_detail.json["sticker"]["name"], "guild-wave");
    assert_eq!(sticker_detail.json["count"], 1);
    assert_eq!(sticker_detail.json["messages"], 1);
    assert_eq!(sticker_detail.json["unique_users"], 1);
    assert_eq!(sticker_detail.json["top_users"][0]["user_id"], BOB);
    assert_eq!(sticker_detail.json["channels"][0]["channel_id"], T1);

    // ---- Viewer access ----
    // member-1 is a current guild member but has no captured data in this snapshot, so the
    // snapshot is hidden from them (404 and absent from the list).
    let non_participant = env.login_user("member-1").await;
    let hidden_snaps = env.get("/api/snapshots", &non_participant).await;
    assert_eq!(hidden_snaps.status, StatusCode::OK);
    assert!(
        hidden_snaps.json["snapshots"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    let non_participant_summary = env.get(&format!("{snap}/summary"), &non_participant).await;
    assert_eq!(non_participant_summary.status, StatusCode::NOT_FOUND);
    let non_participant_guilds = env.get("/api/guilds", &non_participant).await;
    assert_eq!(non_participant_guilds.status, StatusCode::OK);
    let guild_items = non_participant_guilds.json["guilds"].as_array().unwrap();
    assert_eq!(guild_items.len(), 1);
    assert_eq!(guild_items[0]["snapshot_count"], 0);
    assert!(guild_items[0]["latest_snapshot_id"].is_null());

    // Alice is a current guild member and appears in the scan's captured users, so she can
    // read the completed snapshot read-only but cannot access admin scan endpoints.
    let viewer = env.login_user(ALICE).await;
    let snapshots = env.get("/api/snapshots", &viewer).await;
    assert_eq!(snapshots.status, StatusCode::OK);
    let snaps = snapshots.json["snapshots"].as_array().unwrap();
    assert_eq!(snaps.len(), 1);
    assert_eq!(snaps[0]["id"], scan_id);
    let viewer_summary = env.get(&format!("{snap}/summary"), &viewer).await;
    assert_eq!(viewer_summary.status, StatusCode::OK);
    assert_eq!(viewer_summary.json["totals"]["total_actions"], 18);
    let viewer_guilds = env.get("/api/guilds", &viewer).await;
    let viewer_guild = &viewer_guilds.json["guilds"][0];
    assert_eq!(viewer_guild["snapshot_count"], 1);
    assert_eq!(viewer_guild["latest_snapshot_id"], scan_id);
    assert_eq!(
        env.get(&format!("/api/scans/{scan_id}"), &viewer)
            .await
            .status,
        StatusCode::FORBIDDEN
    );
    // Eve has no authored messages or emoji but reacted to a captured message, so the
    // snapshot also contains data related to her and is readable read-only.
    let reaction_only = env.login_user(EVE).await;
    let eve_snaps = env.get("/api/snapshots", &reaction_only).await;
    assert_eq!(eve_snaps.json["snapshots"].as_array().unwrap().len(), 1);
    assert_eq!(
        env.get(&format!("{snap}/summary"), &reaction_only)
            .await
            .status,
        StatusCode::OK
    );
    assert_eq!(
        env.get(&format!("/api/scans/{scan_id}"), &reaction_only)
            .await
            .status,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        env.get(&format!("/api/scans/{scan_id}"), &admin)
            .await
            .status,
        StatusCode::OK
    );
}

#[tokio::test]
async fn scan_honors_scope_and_dates_and_recovers_from_rate_limit() {
    let env = setup_fixture().await;
    let admin = env.login_user("admin-1").await;
    env.mock.set_rate_limit_messages(1);

    // Only #general, no threads, only messages on Jan 11.
    let jan11_start = chrono::DateTime::parse_from_rfc3339("2026-01-11T00:00:00Z")
        .unwrap()
        .timestamp_millis();
    let jan11_end = chrono::DateTime::parse_from_rfc3339("2026-01-11T23:59:59Z")
        .unwrap()
        .timestamp_millis();
    let created = env
        .post_admin(
            &format!("/api/guilds/{GUILD}/scans"),
            json!({
                "channel_ids": [T1],
                "include_threads": false,
                "date_from": jan11_start,
                "date_to": jan11_end,
            }),
            &admin,
        )
        .await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.body);
    let scan_id = created.json["scan"]["id"].as_str().unwrap().to_string();

    let detail = wait_for_status(&env, &admin, &scan_id, &["completed", "failed"]).await;
    assert_eq!(detail["scan"]["status"], "completed", "{detail}");
    assert_eq!(detail["scan"]["progress"]["channels_total"], 1);
    assert_eq!(detail["scan"]["progress"]["channels_done"], 1);
    assert_eq!(detail["scan"]["progress"]["messages_included"], 1);
    assert_eq!(detail["scan"]["progress"]["messages_scanned"], 1);
    assert_eq!(detail["scan"]["progress"]["emoji_occurrences"], 3);
    assert_eq!(detail["scan"]["progress"]["reaction_adds"], 0);
    assert_eq!(detail["scan"]["progress"]["stickers_sent"], 2);
    assert_eq!(detail["channels"].as_array().unwrap().len(), 1);
    assert_eq!(detail["channels"][0]["channel_id"], T1);
    assert_eq!(
        env.mock
            .state
            .rate_limit_messages
            .load(std::sync::atomic::Ordering::SeqCst),
        0
    );

    let snap = format!("/api/snapshots/{scan_id}");
    let summary = env.get(&format!("{snap}/summary"), &admin).await;
    assert_eq!(summary.json["totals"]["message_emoji_occurrences"], 3);
    assert_eq!(
        summary.json["totals"]["message_emoji_custom_occurrences"],
        1
    );
    assert_eq!(
        summary.json["totals"]["message_emoji_unicode_occurrences"],
        2
    );
    assert_eq!(summary.json["totals"]["reaction_adds"], 0);
    assert_eq!(summary.json["totals"]["sticker_sends"], 2);
    assert_eq!(summary.json["totals"]["unique_stickers"], 2);
    assert_eq!(summary.json["totals"]["unique_members"], 1);
    assert_eq!(summary.json["totals"]["messages_sent"], 1);
    assert_eq!(summary.json["totals"]["total_actions"], 5);
    let channels = env.get(&format!("{snap}/channels"), &admin).await;
    assert_eq!(channels.json["total"], 1);
    assert_eq!(channels.json["items"][0]["messages_sent"], 1);
    // A configured scan window becomes the full detail-chart timeline.
    let jan11_day = jan11_start.div_euclid(86_400_000) * 86_400_000;
    let t1_detail = env
        .get(&format!("{snap}/channels/detail?channel_id={T1}"), &admin)
        .await;
    assert_eq!(t1_detail.status, StatusCode::OK, "{}", t1_detail.body);
    let t1_points = t1_detail.json["timeseries"].as_array().unwrap();
    assert_eq!(t1_points.len(), 1);
    assert_eq!(t1_points[0]["bucket_start"], jan11_day);
    assert_eq!(t1_points[0]["count"], 5);
    let bob_detail = env
        .get(&format!("{snap}/members/detail?user_id={BOB}"), &admin)
        .await;
    assert_eq!(bob_detail.status, StatusCode::OK, "{}", bob_detail.body);
    let bob_points = bob_detail.json["timeseries"].as_array().unwrap();
    assert_eq!(bob_points.len(), 1);
    assert_eq!(bob_points[0]["bucket_start"], jan11_day);
    assert_eq!(bob_points[0]["count"], 5);
}

#[tokio::test]
async fn scan_records_skipped_channels_and_warnings() {
    let env = setup_fixture().await;
    let admin = env.login_user("admin-1").await;

    // #media returns 404 (message map removed); the active Off-topic thread returns 403.
    env.mock.remove_messages_channel(T2);
    env.mock.forbid_channel(TH2);

    let created = env
        .post_admin(&format!("/api/guilds/{GUILD}/scans"), json!({}), &admin)
        .await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.body);
    let scan_id = created.json["scan"]["id"].as_str().unwrap().to_string();
    let detail = wait_for_status(&env, &admin, &scan_id, &["completed", "failed"]).await;
    assert_eq!(detail["scan"]["status"], "completed", "{detail}");
    assert_eq!(detail["scan"]["progress"]["channels_total"], 5);
    assert_eq!(detail["scan"]["progress"]["channels_done"], 3);
    assert_eq!(detail["scan"]["progress"]["channels_skipped"], 2);
    assert_eq!(detail["scan"]["progress"]["channels_failed"], 0);
    assert_eq!(detail["scan"]["progress"]["channels_remaining"], 0);

    let channels = detail["channels"].as_array().unwrap();
    let media = channels.iter().find(|c| c["channel_id"] == T2).unwrap();
    assert_eq!(media["status"], "skipped");
    assert_eq!(media["skip_reason"], "not_found");
    let off_topic = channels.iter().find(|c| c["channel_id"] == TH2).unwrap();
    assert_eq!(off_topic["status"], "skipped");
    assert_eq!(off_topic["skip_reason"], "missing_access");

    let warnings = detail["warnings"].as_array().unwrap();
    assert_eq!(warnings.len(), 2);
    assert!(warnings.iter().all(|w| w["code"] == "channel_skipped"));
    let media_warning = warnings
        .iter()
        .find(|w| w["channel_id"] == T2)
        .expect("warning for #media");
    assert!(media_warning["message"].as_str().unwrap().contains("media"));
    let thread_warning = warnings
        .iter()
        .find(|w| w["channel_id"] == TH2)
        .expect("warning for Off-topic thread");
    assert!(
        thread_warning["message"]
            .as_str()
            .unwrap()
            .contains("Off-topic")
    );

    let summary = env
        .get(&format!("/api/snapshots/{scan_id}/summary"), &admin)
        .await;
    assert_eq!(summary.status, StatusCode::OK, "{}", summary.body);
    assert_eq!(summary.json["coverage"]["channels_skipped"], 2);
    assert_eq!(
        summary.json["coverage"]["warnings"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(summary.json["totals"]["message_emoji_occurrences"], 9);
    assert_eq!(
        summary.json["available_filters"]["channels"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    // 2026-01-12 (bot msg) has a human reaction and 2026-01-13 thread message remains.
    let channels_summary = env
        .get(&format!("/api/snapshots/{scan_id}/channels"), &admin)
        .await;
    assert_eq!(channels_summary.json["total"], 3);
}

#[tokio::test]
async fn concurrent_scans_conflict_and_cancel_resume_delete_work() {
    let env = setup_fixture().await;
    let admin = env.login_user("admin-1").await;
    let viewer = env.login_user("member-1").await;
    env.mock.set_message_delay_ms(250);

    let created = env
        .post_admin(&format!("/api/guilds/{GUILD}/scans"), json!({}), &admin)
        .await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.body);
    let scan_id = created.json["scan"]["id"].as_str().unwrap().to_string();
    assert!(matches!(
        created.json["scan"]["status"].as_str(),
        Some("queued") | Some("running")
    ));

    // Only one scan may run at a time, including across guilds.
    let conflict = env
        .post_admin(&format!("/api/guilds/{GUILD}/scans"), json!({}), &admin)
        .await;
    assert_eq!(conflict.status, StatusCode::CONFLICT, "{}", conflict.body);
    assert_eq!(conflict.json["error"]["code"], "conflict");

    // Viewers cannot watch live progress; admins can.
    assert_eq!(
        env.get(&format!("/api/scans/{scan_id}"), &viewer)
            .await
            .status,
        StatusCode::FORBIDDEN
    );
    let progress = env.get(&format!("/api/scans/{scan_id}"), &admin).await;
    assert_eq!(progress.status, StatusCode::OK);
    assert!(matches!(
        progress.json["scan"]["status"].as_str(),
        Some("queued") | Some("running")
    ));

    // Cancel the active scan.
    let cancel = env
        .post_admin(&format!("/api/scans/{scan_id}/cancel"), json!({}), &admin)
        .await;
    assert_eq!(cancel.status, StatusCode::OK, "{}", cancel.body);
    let cancelled = wait_for_status(&env, &admin, &scan_id, &["cancelled"]).await;
    let done_before = cancelled["scan"]["progress"]["channels_done"]
        .as_i64()
        .unwrap();
    assert!(
        done_before < 5,
        "scan should not have completed before cancel: {cancelled}"
    );
    assert_eq!(
        env.get(&format!("/api/snapshots/{scan_id}/summary"), &admin)
            .await
            .status,
        StatusCode::NOT_FOUND,
        "cancelled scans are not snapshots"
    );
    assert!(
        !env.get("/api/snapshots", &admin).await.json["snapshots"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s["id"] == scan_id)
    );
    // Delete while still active is impossible now (it's terminal), but resuming a non-cancelled
    // completed scan is rejected later; here verify wrong state transitions are rejected.
    let resume_completed = env
        .post_admin(&format!("/api/scans/{scan_id}/cancel"), json!({}), &admin)
        .await;
    assert_eq!(resume_completed.status, StatusCode::CONFLICT);

    // Resume and let it finish.
    env.mock.set_message_delay_ms(0);
    let resume = env
        .post_admin(&format!("/api/scans/{scan_id}/resume"), json!({}), &admin)
        .await;
    assert_eq!(resume.status, StatusCode::OK, "{}", resume.body);
    let completed = wait_for_status(&env, &admin, &scan_id, &["completed", "failed"]).await;
    assert_eq!(completed["scan"]["status"], "completed", "{completed}");
    assert_eq!(completed["scan"]["progress"]["channels_done"], 5);
    assert_eq!(completed["scan"]["progress"]["channels_skipped"], 0);
    assert_eq!(completed["scan"]["progress"]["channels_failed"], 0);
    assert_eq!(completed["scan"]["progress"]["messages_included"], 7);
    assert_eq!(completed["scan"]["progress"]["messages_scanned"], 7);
    assert_eq!(completed["scan"]["progress"]["emoji_occurrences"], 12);
    assert_eq!(completed["scan"]["progress"]["reaction_adds"], 5);
    assert_eq!(completed["scan"]["progress"]["stickers_sent"], 3);

    // Resumed scan data is complete and not double counted.
    let summary = env
        .get(&format!("/api/snapshots/{scan_id}/summary"), &admin)
        .await;
    assert_eq!(summary.status, StatusCode::OK, "{}", summary.body);
    assert_eq!(summary.json["totals"]["total_actions"], 18);
    assert_eq!(summary.json["totals"]["message_emoji_occurrences"], 11);
    assert_eq!(summary.json["totals"]["reaction_adds"], 5);
    assert_eq!(summary.json["totals"]["sticker_sends"], 2);
    assert_eq!(summary.json["totals"]["unique_members"], 5);

    // A viewer without captured data in the resumed snapshot still cannot see it.
    let viewer_snaps = env.get("/api/snapshots", &viewer).await;
    assert!(
        viewer_snaps.json["snapshots"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        env.get(&format!("/api/snapshots/{scan_id}/summary"), &viewer)
            .await
            .status,
        StatusCode::NOT_FOUND
    );

    // A new scan can start once the first finished; active scans cannot be deleted.
    env.mock.set_message_delay_ms(300);
    let second = env
        .post_admin(&format!("/api/guilds/{GUILD}/scans"), json!({}), &admin)
        .await;
    assert_eq!(second.status, StatusCode::CREATED, "{}", second.body);
    let second_id = second.json["scan"]["id"].as_str().unwrap().to_string();
    let delete_active = env
        .delete_admin(&format!("/api/scans/{second_id}"), &admin)
        .await;
    assert_eq!(
        delete_active.status,
        StatusCode::CONFLICT,
        "{}",
        delete_active.body
    );
    let cancel_second = env
        .post_admin(&format!("/api/scans/{second_id}/cancel"), json!({}), &admin)
        .await;
    assert_eq!(cancel_second.status, StatusCode::OK);
    wait_for_status(&env, &admin, &second_id, &["cancelled"]).await;
    let delete_cancelled = env
        .delete_admin(&format!("/api/scans/{second_id}"), &admin)
        .await;
    assert_eq!(delete_cancelled.status, StatusCode::NO_CONTENT);
    assert_eq!(
        env.get(&format!("/api/scans/{second_id}"), &admin)
            .await
            .status,
        StatusCode::NOT_FOUND
    );

    // Deleting the completed snapshot removes it for viewers too.
    env.mock.set_message_delay_ms(0);
    let delete_completed = env
        .delete_admin(&format!("/api/scans/{scan_id}"), &admin)
        .await;
    assert_eq!(delete_completed.status, StatusCode::NO_CONTENT);
    assert_eq!(
        env.get(&format!("/api/snapshots/{scan_id}/summary"), &admin)
            .await
            .status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        env.get("/api/snapshots", &viewer).await.json["snapshots"]
            .as_array()
            .unwrap()
            .len(),
        0
    );
}

#[tokio::test]
async fn startup_recovery_marks_running_scans_interrupted_and_resume_continues() {
    let env = setup_fixture().await;
    let admin = env.login_user("admin-1").await;

    // Simulate a scan that was running when the backend exited: #media was already done and
    // #general was mid-flight.
    seed_snapshot(
        &env,
        "recover-me",
        GUILD,
        "Fixture Server",
        "admin-1",
        "running",
    )
    .await;
    sqlx::query("UPDATE scans SET channels_total = 2, channels_done = 1 WHERE id = 'recover-me'")
        .execute(&env.state.db)
        .await
        .unwrap();
    sqlx::query(
        "UPDATE scan_channels SET channel_id = ?, name = 'media', position = 0 WHERE scan_id = 'recover-me'",
    )
    .bind(T2)
    .execute(&env.state.db)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO scan_channels (scan_id, channel_id, name, kind, is_thread, position, status) VALUES ('recover-me', ?, 'general', 'text', 0, 1, 'running')",
    )
    .bind(T1)
    .execute(&env.state.db)
    .await
    .unwrap();

    // Startup recovery must flip the scan to interrupted and return running channels to pending,
    // leaving completed channels untouched.
    emote_analyzer::scanner::recover_interrupted_scans(&env.state.db)
        .await
        .unwrap();
    let status: String = sqlx::query_scalar("SELECT status FROM scans WHERE id = 'recover-me'")
        .fetch_one(&env.state.db)
        .await
        .unwrap();
    assert_eq!(status, "interrupted");
    let pending: String = sqlx::query_scalar(
        "SELECT status FROM scan_channels WHERE scan_id = 'recover-me' AND channel_id = ?",
    )
    .bind(T1)
    .fetch_one(&env.state.db)
    .await
    .unwrap();
    assert_eq!(pending, "pending");
    let done: String = sqlx::query_scalar(
        "SELECT status FROM scan_channels WHERE scan_id = 'recover-me' AND channel_id = ?",
    )
    .bind(T2)
    .fetch_one(&env.state.db)
    .await
    .unwrap();
    assert_eq!(done, "done");

    // Interrupted scans are still hidden from snapshot endpoints.
    assert_eq!(
        env.get("/api/snapshots/recover-me/summary", &admin)
            .await
            .status,
        StatusCode::NOT_FOUND
    );
    let detail = env.get("/api/scans/recover-me", &admin).await;
    assert_eq!(detail.status, StatusCode::OK);
    assert_eq!(detail.json["scan"]["status"], "interrupted");

    // Resuming continues with only the pending channel and completes the scan.
    let resumed = env
        .post_admin("/api/scans/recover-me/resume", json!({}), &admin)
        .await;
    assert_eq!(resumed.status, StatusCode::OK, "{}", resumed.body);
    let completed = wait_for_status(&env, &admin, "recover-me", &["completed", "failed"]).await;
    assert_eq!(completed["scan"]["status"], "completed", "{completed}");
    assert_eq!(completed["scan"]["progress"]["channels_done"], 2);
    assert_eq!(completed["scan"]["progress"]["messages_included"], 2);
    assert_eq!(completed["scan"]["progress"]["emoji_occurrences"], 7);
    assert_eq!(completed["scan"]["progress"]["reaction_adds"], 4);
    assert_eq!(completed["scan"]["progress"]["stickers_sent"], 2);

    let summary = env.get("/api/snapshots/recover-me/summary", &admin).await;
    assert_eq!(summary.status, StatusCode::OK, "{}", summary.body);
    assert_eq!(summary.json["totals"]["message_emoji_occurrences"], 7);
    assert_eq!(summary.json["totals"]["reaction_adds"], 4);
    assert_eq!(summary.json["totals"]["sticker_sends"], 2);
    assert_eq!(summary.json["totals"]["unique_members"], 4);
}

#[tokio::test]
async fn emoji_source_filter_applies_across_snapshot_analytics() {
    let env = setup_fixture().await;
    let admin = env.login_user("admin-1").await;
    let created = env
        .post_admin(&format!("/api/guilds/{GUILD}/scans"), json!({}), &admin)
        .await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.body);
    let scan_id = created.json["scan"]["id"].as_str().unwrap().to_string();
    let detail = wait_for_status(&env, &admin, &scan_id, &["completed", "failed"]).await;
    assert_eq!(detail["scan"]["status"], "completed", "{detail}");
    let snap = format!("/api/snapshots/{scan_id}");

    // ---- Summary totals per source ----
    let server = env
        .get(&format!("{snap}/summary?emoji_source=server"), &admin)
        .await;
    assert_eq!(server.status, StatusCode::OK, "{}", server.body);
    let t = &server.json["totals"];
    assert_eq!(t["message_emoji_occurrences"], 3);
    assert_eq!(t["message_emoji_custom_occurrences"], 3);
    assert_eq!(t["message_emoji_unicode_occurrences"], 0);
    assert_eq!(t["messages_with_emoji"], 3);
    assert_eq!(t["emoji_users"], 3);
    assert_eq!(t["unique_message_emojis"], 1);
    assert_eq!(t["reaction_adds"], 1);
    assert_eq!(t["reaction_normal_adds"], 1);
    assert_eq!(t["reaction_burst_adds"], 0);
    assert_eq!(t["reacted_messages"], 1);
    assert_eq!(t["reaction_users"], 1);
    assert_eq!(t["unique_reaction_emojis"], 1);
    assert_eq!(t["sticker_sends"], 1);
    assert_eq!(t["messages_with_stickers"], 1);
    assert_eq!(t["sticker_users"], 1);
    assert_eq!(t["unique_stickers"], 1);
    assert_eq!(t["unique_members"], 3);
    assert_eq!(
        t["messages_sent"], 6,
        "message volume ignores the emoji source filter"
    );
    assert_eq!(t["total_actions"], 5);

    let external = env
        .get(&format!("{snap}/summary?emoji_source=external"), &admin)
        .await;
    let t = &external.json["totals"];
    assert_eq!(t["message_emoji_occurrences"], 1);
    assert_eq!(t["message_emoji_custom_occurrences"], 1);
    assert_eq!(t["message_emoji_unicode_occurrences"], 0);
    assert_eq!(t["reaction_adds"], 0);
    assert_eq!(t["sticker_sends"], 1);
    assert_eq!(t["unique_stickers"], 1);
    assert_eq!(t["unique_members"], 2);
    assert_eq!(t["messages_sent"], 6);
    assert_eq!(t["total_actions"], 2);

    let unicode = env
        .get(&format!("{snap}/summary?emoji_source=unicode"), &admin)
        .await;
    let t = &unicode.json["totals"];
    assert_eq!(t["message_emoji_occurrences"], 7);
    assert_eq!(t["message_emoji_custom_occurrences"], 0);
    assert_eq!(t["message_emoji_unicode_occurrences"], 7);
    assert_eq!(t["messages_with_emoji"], 5);
    assert_eq!(t["emoji_users"], 3);
    assert_eq!(t["unique_message_emojis"], 2);
    assert_eq!(t["reaction_adds"], 4);
    assert_eq!(t["reaction_normal_adds"], 3);
    assert_eq!(t["reaction_burst_adds"], 1);
    assert_eq!(t["reacted_messages"], 2);
    assert_eq!(t["reaction_users"], 4);
    assert_eq!(t["unique_reaction_emojis"], 1);
    assert_eq!(t["sticker_sends"], 0);
    assert_eq!(t["messages_with_stickers"], 0);
    assert_eq!(t["unique_stickers"], 0);
    assert_eq!(t["unique_members"], 5);
    assert_eq!(t["messages_sent"], 6);
    assert_eq!(t["total_actions"], 11);

    // Source + reaction kind combine with AND semantics; message volume still ignores both.
    let unicode_super = env
        .get(
            &format!("{snap}/summary?emoji_source=unicode&reaction_kind=super"),
            &admin,
        )
        .await;
    let t = &unicode_super.json["totals"];
    assert_eq!(t["message_emoji_occurrences"], 7);
    assert_eq!(t["reaction_adds"], 1);
    assert_eq!(t["reaction_burst_adds"], 1);
    assert_eq!(t["messages_sent"], 6);
    assert_eq!(t["total_actions"], 8);

    // ---- Leaderboards ----
    let server_emojis = env
        .get(&format!("{snap}/emojis?emoji_source=server"), &admin)
        .await;
    assert_eq!(server_emojis.json["total"], 1);
    assert_eq!(server_emojis.json["scope_count"], 3);
    assert_eq!(
        server_emojis.json["items"][0]["emoji_key"],
        format!("custom:{EMOJI_PEPE}")
    );
    assert_eq!(server_emojis.json["items"][0]["count"], 3);

    let external_emojis = env
        .get(&format!("{snap}/emojis?emoji_source=external"), &admin)
        .await;
    assert_eq!(external_emojis.json["total"], 1);
    assert_eq!(external_emojis.json["scope_count"], 1);
    assert_eq!(
        external_emojis.json["items"][0]["emoji_key"],
        format!("custom:{EMOJI_EXT}")
    );

    let unicode_emojis = env
        .get(&format!("{snap}/emojis?emoji_source=unicode"), &admin)
        .await;
    assert_eq!(unicode_emojis.json["total"], 2);
    assert_eq!(unicode_emojis.json["scope_count"], 7);
    assert_eq!(unicode_emojis.json["items"][0]["emoji_key"], "unicode:🔥");
    assert_eq!(unicode_emojis.json["items"][0]["count"], 6);

    let server_reactions = env
        .get(
            &format!("{snap}/emojis?kind=reactions&emoji_source=server"),
            &admin,
        )
        .await;
    assert_eq!(server_reactions.json["total"], 1);
    assert_eq!(server_reactions.json["scope_count"], 1);
    assert_eq!(server_reactions.json["items"][0]["count"], 1);
    assert_eq!(server_reactions.json["items"][0]["normal_count"], 1);
    assert_eq!(server_reactions.json["items"][0]["burst_count"], 0);

    let unicode_reactions = env
        .get(
            &format!("{snap}/emojis?kind=reactions&emoji_source=unicode"),
            &admin,
        )
        .await;
    assert_eq!(unicode_reactions.json["total"], 1);
    assert_eq!(unicode_reactions.json["scope_count"], 4);
    assert_eq!(unicode_reactions.json["items"][0]["count"], 4);
    assert_eq!(unicode_reactions.json["items"][0]["normal_count"], 3);
    assert_eq!(unicode_reactions.json["items"][0]["burst_count"], 1);

    let external_reactions = env
        .get(
            &format!("{snap}/emojis?kind=reactions&emoji_source=external"),
            &admin,
        )
        .await;
    assert_eq!(external_reactions.json["total"], 0);
    assert_eq!(external_reactions.json["scope_count"], 0);

    let server_stickers = env
        .get(&format!("{snap}/stickers?emoji_source=server"), &admin)
        .await;
    assert_eq!(server_stickers.json["total"], 1);
    assert_eq!(server_stickers.json["scope_count"], 1);
    assert_eq!(
        server_stickers.json["items"][0]["sticker_id"],
        STICKER_GUILD
    );

    let external_stickers = env
        .get(&format!("{snap}/stickers?emoji_source=external"), &admin)
        .await;
    assert_eq!(external_stickers.json["total"], 1);
    assert_eq!(
        external_stickers.json["items"][0]["sticker_id"],
        STICKER_OTHER
    );

    let unicode_stickers = env
        .get(&format!("{snap}/stickers?emoji_source=unicode"), &admin)
        .await;
    assert_eq!(unicode_stickers.json["total"], 0);
    assert_eq!(unicode_stickers.json["scope_count"], 0);

    // ---- Members ----
    let unicode_members = env
        .get(&format!("{snap}/members?emoji_source=unicode"), &admin)
        .await;
    let members = unicode_members.json["items"].as_array().unwrap();
    assert_eq!(unicode_members.json["total"], 5);
    let order: Vec<&str> = members
        .iter()
        .map(|m| m["user"]["id"].as_str().unwrap())
        .collect();
    assert_eq!(order, vec![ALICE, BOB, CARA, DAN, EVE]);
    assert_eq!(members[0]["emoji_occurrences"], 3);
    assert_eq!(members[0]["reaction_adds"], 0);
    assert_eq!(members[0]["total_actions"], 3);
    assert_eq!(
        members[0]["messages_sent"], 2,
        "Alice: MSG_ALICE + archived thread"
    );
    assert_eq!(members[1]["emoji_occurrences"], 2);
    assert_eq!(members[1]["reaction_adds"], 1);
    assert_eq!(members[1]["normal_reactions"], 1);
    assert_eq!(members[1]["super_reactions"], 0);
    assert_eq!(members[1]["sticker_sends"], 0);
    assert_eq!(members[1]["messages_sent"], 1);
    assert_eq!(
        members[2]["messages_sent"], 2,
        "Cara: old T2 message + thread reply"
    );
    assert_eq!(members[3]["reaction_adds"], 1);
    assert_eq!(members[3]["super_reactions"], 1);
    assert_eq!(members[3]["messages_sent"], 1);
    assert_eq!(members[4]["messages_sent"], 0);
    let server_members = env
        .get(&format!("{snap}/members?emoji_source=server"), &admin)
        .await;
    assert_eq!(server_members.json["total"], 3);
    assert_eq!(server_members.json["items"][0]["user"]["id"], BOB);
    assert_eq!(server_members.json["items"][0]["sticker_sends"], 1);
    assert_eq!(server_members.json["items"][0]["messages_sent"], 1);

    // Sorting members by message volume uses the message count (source-independent).
    let members_by_messages = env
        .get(
            &format!("{snap}/members?emoji_source=server&sort=messages"),
            &admin,
        )
        .await;
    let message_order: Vec<&str> = members_by_messages.json["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["user"]["id"].as_str().unwrap())
        .collect();
    assert_eq!(message_order, vec![ALICE, BOB, DAN]);

    // ---- Channels ----
    let unicode_channels = env
        .get(&format!("{snap}/channels?emoji_source=unicode"), &admin)
        .await;
    assert_eq!(unicode_channels.json["total"], 5);
    let channels = unicode_channels.json["items"].as_array().unwrap();
    let find_channel = |id: &str| {
        channels
            .iter()
            .find(|c| c["channel_id"] == id)
            .unwrap_or_else(|| panic!("missing channel {id}"))
    };
    let t1 = find_channel(T1);
    assert_eq!(t1["emoji_occurrences"], 4);
    assert_eq!(t1["reaction_adds"], 3);
    assert_eq!(t1["sticker_sends"], 0);
    assert_eq!(t1["total_actions"], 7);
    assert_eq!(t1["unique_members"], 4);
    assert_eq!(t1["messages_sent"], 2);
    let t2 = find_channel(T2);
    assert_eq!(t2["emoji_occurrences"], 1);
    assert_eq!(t2["reaction_adds"], 1);
    assert_eq!(t2["sticker_sends"], 0);
    assert_eq!(t2["total_actions"], 2);
    assert_eq!(t2["unique_members"], 2);
    assert_eq!(t2["messages_sent"], 1);
    let th1 = find_channel(TH1);
    assert_eq!(th1["messages_sent"], 1);
    let th2 = find_channel(TH2);
    assert_eq!(th2["total_actions"], 0);
    assert_eq!(th2["unique_members"], 0);
    assert_eq!(
        th2["messages_sent"], 1,
        "thread still has message volume context"
    );
    let th3 = find_channel(TH3);
    assert_eq!(th3["messages_sent"], 1);

    // Sorting channels by message volume uses message counts (source-independent).
    let channels_by_messages = env
        .get(
            &format!("{snap}/channels?emoji_source=unicode&sort=messages&limit=2"),
            &admin,
        )
        .await;
    assert_eq!(channels_by_messages.json["items"][0]["channel_id"], T1);
    assert_eq!(channels_by_messages.json["items"][0]["messages_sent"], 2);

    // ---- Time series ----
    let ts = env
        .get(&format!("{snap}/timeseries?emoji_source=unicode"), &admin)
        .await;
    assert_eq!(ts.status, StatusCode::OK, "{}", ts.body);
    let points = ts.json["points"].as_array().unwrap();
    let sum_emoji: i64 = points
        .iter()
        .map(|p| p["message_emoji"].as_i64().unwrap())
        .sum();
    let sum_reactions: i64 = points.iter().map(|p| p["reaction"].as_i64().unwrap()).sum();
    let sum_stickers: i64 = points.iter().map(|p| p["sticker"].as_i64().unwrap()).sum();
    let sum_messages: i64 = points.iter().map(|p| p["messages"].as_i64().unwrap()).sum();
    assert_eq!(
        (sum_emoji, sum_reactions, sum_stickers, sum_messages),
        (7, 4, 0, 6)
    );
    // The unicode source filter does not reduce message volume.
    let ts_server = env
        .get(&format!("{snap}/timeseries?emoji_source=server"), &admin)
        .await;
    let server_messages: i64 = ts_server.json["points"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["messages"].as_i64().unwrap())
        .sum();
    assert_eq!(server_messages, 6);

    // ---- Detail endpoints respect the source filter ----
    let fire_detail = env
        .get(
            &format!(
                "{snap}/emojis/detail?kind=messages&emoji_source=unicode&emoji_key=unicode:%F0%9F%94%A5"
            ),
            &admin,
        )
        .await;
    assert_eq!(fire_detail.status, StatusCode::OK, "{}", fire_detail.body);
    assert_eq!(fire_detail.json["count"], 6);
    assert!((fire_detail.json["share"].as_f64().unwrap() - 6.0 / 7.0).abs() < 1e-9);
    // The same emoji is excluded when the active source filter is server-only.
    let fire_excluded = env
        .get(
            &format!(
                "{snap}/emojis/detail?kind=messages&emoji_source=server&emoji_key=unicode:%F0%9F%94%A5"
            ),
            &admin,
        )
        .await;
    assert_eq!(fire_excluded.json["count"], 0);
    assert_eq!(fire_excluded.json["share"], 0.0);
    let sticker_detail = env
        .get(
            &format!("{snap}/stickers/detail?emoji_source=external&sticker_id={STICKER_OTHER}"),
            &admin,
        )
        .await;
    assert_eq!(sticker_detail.json["count"], 1);
    assert_eq!(sticker_detail.json["share"], 1.0);
    let sticker_excluded = env
        .get(
            &format!("{snap}/stickers/detail?emoji_source=server&sticker_id={STICKER_OTHER}"),
            &admin,
        )
        .await;
    assert_eq!(sticker_excluded.json["count"], 0);

    // ---- Inventory is always server-owned, so it ignores only the emoji source filter ----
    let inventory_default = env.get(&format!("{snap}/inventory"), &admin).await;
    let inventory_filtered = env
        .get(&format!("{snap}/inventory?emoji_source=unicode"), &admin)
        .await;
    let pepe_default = inventory_default.json["emojis"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["emoji_key"] == format!("custom:{EMOJI_PEPE}"))
        .unwrap();
    let pepe_filtered = inventory_filtered.json["emojis"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["emoji_key"] == format!("custom:{EMOJI_PEPE}"))
        .unwrap();
    assert_eq!(pepe_filtered["total_uses"], pepe_default["total_uses"]);
    assert_eq!(pepe_filtered["total_uses"], 4);
    let guild_sticker = inventory_filtered.json["stickers"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["sticker_id"] == STICKER_GUILD)
        .unwrap();
    assert_eq!(guild_sticker["sends"], 1);

    // Invalid source values are rejected.
    let invalid = env
        .get(&format!("{snap}/summary?emoji_source=wat"), &admin)
        .await;
    assert_eq!(invalid.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(invalid.json["error"]["code"], "validation_error");
}

#[tokio::test]
async fn plain_messages_are_tracked_for_message_volume_context() {
    let env = setup_fixture().await;
    let admin = env.login_user("admin-1").await;

    // A message with no emoji, stickers, or reactions must still be tracked for message volume,
    // without changing any emote facts or emote totals.
    let plain_id = "900000000000000008";
    let plain_ts = "2026-01-15T12:00:00+00:00";
    env.mock.add_message(
        T1,
        message(
            plain_id,
            human_user(ALICE, "Alice"),
            "just chatting, no emoji here",
            plain_ts,
            vec![],
            None,
        ),
    );

    let created = env
        .post_admin(&format!("/api/guilds/{GUILD}/scans"), json!({}), &admin)
        .await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.body);
    let scan_id = created.json["scan"]["id"].as_str().unwrap().to_string();
    let detail = wait_for_status(&env, &admin, &scan_id, &["completed", "failed"]).await;
    assert_eq!(detail["scan"]["status"], "completed", "{detail}");
    assert_eq!(detail["scan"]["progress"]["messages_scanned"], 8);
    assert_eq!(detail["scan"]["progress"]["messages_included"], 8);
    assert_eq!(detail["scan"]["progress"]["emoji_occurrences"], 12);
    assert_eq!(detail["scan"]["progress"]["reaction_adds"], 5);
    assert_eq!(detail["scan"]["progress"]["stickers_sent"], 3);

    let snap = format!("/api/snapshots/{scan_id}");
    let summary = env.get(&format!("{snap}/summary"), &admin).await;
    assert_eq!(summary.status, StatusCode::OK, "{}", summary.body);
    let totals = &summary.json["totals"];
    assert_eq!(
        totals["messages_sent"], 7,
        "6 previous human messages + 1 plain message"
    );
    assert_eq!(
        totals["total_actions"], 18,
        "plain message adds no emote actions"
    );
    assert_eq!(totals["message_emoji_occurrences"], 11);
    assert_eq!(totals["reaction_adds"], 5);
    assert_eq!(totals["sticker_sends"], 2);
    assert_eq!(
        messages_sent_for_source(&env, &snap, "server", &admin).await,
        7
    );
    assert_eq!(
        messages_sent_for_source(&env, &snap, "unicode", &admin).await,
        7
    );

    let all_scope = env
        .get(&format!("{snap}/summary?author_scope=all"), &admin)
        .await;
    assert_eq!(all_scope.json["totals"]["messages_sent"], 8);

    // Channel and member tables show the plain message's volume even though it has no emote facts.
    let channels = env.get(&format!("{snap}/channels"), &admin).await;
    let t1 = channels.json["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["channel_id"] == T1)
        .unwrap();
    assert_eq!(t1["messages_sent"], 3);
    assert_eq!(t1["total_actions"], 13);
    let channels_by_messages = env
        .get(&format!("{snap}/channels?sort=messages&limit=1"), &admin)
        .await;
    assert_eq!(channels_by_messages.json["items"][0]["channel_id"], T1);
    assert_eq!(channels_by_messages.json["items"][0]["messages_sent"], 3);

    let members = env.get(&format!("{snap}/members"), &admin).await;
    let alice = members.json["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["user"]["id"] == ALICE)
        .unwrap();
    assert_eq!(alice["messages_sent"], 3);
    assert_eq!(alice["total_actions"], 5);

    // Time series includes a bucket for the plain message (messages = 1, emote fields = 0)
    // and keeps the bucket for days that have no activity at all.
    let ts = env
        .get(&format!("{snap}/timeseries?granularity=day"), &admin)
        .await;
    let points = ts.json["points"].as_array().unwrap();
    let sum_messages: i64 = points.iter().map(|p| p["messages"].as_i64().unwrap()).sum();
    assert_eq!(sum_messages, 7);
    let jan15 = chrono::DateTime::parse_from_rfc3339("2026-01-15T00:00:00Z")
        .unwrap()
        .timestamp_millis();
    let jan15_point = points
        .iter()
        .find(|p| p["bucket_start"] == jan15)
        .expect("Jan 15 bucket present because of the plain message");
    assert_eq!(jan15_point["messages"], 1);
    assert_eq!(jan15_point["message_emoji"], 0);
    assert_eq!(jan15_point["reaction"], 0);
    assert_eq!(jan15_point["sticker"], 0);
    // Source filtering does not change message volume.
    let ts_unicode = env
        .get(
            &format!("{snap}/timeseries?granularity=day&emoji_source=unicode"),
            &admin,
        )
        .await;
    let unicode_messages: i64 = ts_unicode.json["points"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["messages"].as_i64().unwrap())
        .sum();
    assert_eq!(unicode_messages, 7);
}

#[tokio::test]
async fn sort_direction_orders_leaderboards_and_validates_input() {
    let env = setup_fixture().await;
    let admin = env.login_user("admin-1").await;
    let created = env
        .post_admin(&format!("/api/guilds/{GUILD}/scans"), json!({}), &admin)
        .await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.body);
    let scan_id = created.json["scan"]["id"].as_str().unwrap().to_string();
    let detail = wait_for_status(&env, &admin, &scan_id, &["completed", "failed"]).await;
    assert_eq!(detail["scan"]["status"], "completed", "{detail}");
    let snap = format!("/api/snapshots/{scan_id}");

    // Emoji message counts ascending and descending (default).
    let emoji_asc = env
        .get(
            &format!("{snap}/emojis?sort=count&sort_dir=asc&limit=10"),
            &admin,
        )
        .await;
    assert_eq!(emoji_asc.status, StatusCode::OK, "{}", emoji_asc.body);
    let emoji_items = emoji_asc.json["items"].as_array().unwrap();
    let counts: Vec<i64> = emoji_items
        .iter()
        .map(|i| i["count"].as_i64().unwrap())
        .collect();
    assert_eq!(counts, vec![1, 1, 3, 6]);
    assert_eq!(emoji_items.last().unwrap()["emoji_key"], "unicode:🔥");
    let emoji_desc = env
        .get(&format!("{snap}/emojis?sort=count&sort_dir=desc"), &admin)
        .await;
    assert_eq!(emoji_desc.json["items"][0]["emoji_key"], "unicode:🔥");
    assert_eq!(emoji_desc.json["items"][3]["count"], 1);
    // Share is ordered by count.
    let emoji_share_asc = env
        .get(
            &format!("{snap}/emojis?sort=share&sort_dir=asc&limit=10"),
            &admin,
        )
        .await;
    assert_eq!(
        emoji_share_asc.json["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|i| i["count"].as_i64().unwrap())
            .collect::<Vec<_>>(),
        vec![1, 1, 3, 6]
    );
    // Source sorting ranks server -> external -> Unicode.
    let emoji_source_asc = env
        .get(
            &format!("{snap}/emojis?sort=source&sort_dir=asc&limit=10"),
            &admin,
        )
        .await;
    let sources: Vec<&str> = emoji_source_asc.json["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["source"].as_str().unwrap())
        .collect();
    assert_eq!(sources, vec!["guild", "external", "unicode", "unicode"]);
    let emoji_source_desc = env
        .get(
            &format!("{snap}/emojis?sort=source&sort_dir=desc&limit=10"),
            &admin,
        )
        .await;
    assert_eq!(emoji_source_desc.json["items"][0]["source"], "unicode");
    assert_eq!(emoji_source_desc.json["items"][3]["source"], "guild");
    // Name sorting reverses between ascending and descending.
    let emoji_name_asc = env
        .get(&format!("{snap}/emojis?sort=name&sort_dir=asc"), &admin)
        .await;
    let names_asc: Vec<String> = emoji_name_asc.json["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["name"].as_str().unwrap_or("").to_lowercase())
        .collect();
    let mut sorted_names = names_asc.clone();
    sorted_names.sort();
    assert_eq!(names_asc, sorted_names);
    let emoji_name_desc = env
        .get(&format!("{snap}/emojis?sort=name&sort_dir=desc"), &admin)
        .await;
    let names_desc: Vec<String> = emoji_name_desc.json["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["name"].as_str().unwrap_or("").to_lowercase())
        .collect();
    sorted_names.reverse();
    assert_eq!(names_desc, sorted_names);

    // Reaction leaderboard: normal/burst counts honor direction.
    let reactions_normal_asc = env
        .get(
            &format!("{snap}/emojis?kind=reactions&sort=normal&sort_dir=asc"),
            &admin,
        )
        .await;
    assert_eq!(reactions_normal_asc.json["items"][0]["normal_count"], 1);
    let reactions_normal_desc = env
        .get(
            &format!("{snap}/emojis?kind=reactions&sort=normal&sort_dir=desc"),
            &admin,
        )
        .await;
    assert_eq!(reactions_normal_desc.json["items"][0]["normal_count"], 3);
    let reactions_burst_asc = env
        .get(
            &format!("{snap}/emojis?kind=reactions&sort=burst&sort_dir=asc"),
            &admin,
        )
        .await;
    assert_eq!(reactions_burst_asc.json["items"][0]["burst_count"], 0);
    let reactions_burst_desc = env
        .get(
            &format!("{snap}/emojis?kind=reactions&sort=burst&sort_dir=desc"),
            &admin,
        )
        .await;
    assert_eq!(reactions_burst_desc.json["items"][0]["burst_count"], 1);

    // Stickers: with bots included the guild sticker has 2 sends vs. 1 for the other.
    let stickers_asc = env
        .get(
            &format!("{snap}/stickers?author_scope=all&sort=count&sort_dir=asc"),
            &admin,
        )
        .await;
    assert_eq!(stickers_asc.json["items"][0]["sticker_id"], STICKER_OTHER);
    let stickers_desc = env
        .get(
            &format!("{snap}/stickers?author_scope=all&sort=count&sort_dir=desc"),
            &admin,
        )
        .await;
    assert_eq!(stickers_desc.json["items"][0]["sticker_id"], STICKER_GUILD);
    let stickers_source_asc = env
        .get(&format!("{snap}/stickers?sort=source&sort_dir=asc"), &admin)
        .await;
    assert_eq!(
        stickers_source_asc.json["items"][0]["sticker_id"],
        STICKER_GUILD
    );
    let stickers_source_desc = env
        .get(
            &format!("{snap}/stickers?sort=source&sort_dir=desc"),
            &admin,
        )
        .await;
    assert_eq!(
        stickers_source_desc.json["items"][0]["sticker_id"],
        STICKER_OTHER
    );

    // Members: total emotes ascending goes from fewest to most; names sort both ways.
    let members_asc = env
        .get(
            &format!("{snap}/members?sort=total_actions&sort_dir=asc"),
            &admin,
        )
        .await;
    let member_ids_asc: Vec<&str> = members_asc.json["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["user"]["id"].as_str().unwrap())
        .collect();
    assert_eq!(
        member_ids_asc,
        vec![EVE, DAN, CARA, ALICE, BOB],
        "1, 2, 4, 5, 7 total emotes"
    );
    let members_name_desc = env
        .get(&format!("{snap}/members?sort=name&sort_dir=desc"), &admin)
        .await;
    let member_ids_desc: Vec<&str> = members_name_desc.json["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["user"]["id"].as_str().unwrap())
        .collect();
    assert_eq!(member_ids_desc, vec![EVE, DAN, CARA, BOB, ALICE]);
    let members_messages_asc = env
        .get(
            &format!("{snap}/members?sort=messages&sort_dir=asc"),
            &admin,
        )
        .await;
    assert_eq!(
        members_messages_asc.json["items"][0]["user"]["id"], EVE,
        "reaction-only member with 0 messages comes first ascending"
    );

    // Channels: total emotes ascending, names both ways, and message volume ascending.
    let channels_asc = env
        .get(
            &format!("{snap}/channels?sort=total_actions&sort_dir=asc"),
            &admin,
        )
        .await;
    assert_eq!(channels_asc.status, StatusCode::OK, "{}", channels_asc.body);
    let channel_ids_asc: Vec<&str> = channels_asc.json["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["channel_id"].as_str().unwrap())
        .collect();
    assert_eq!(channel_ids_asc, vec![TH1, TH2, TH3, T2, T1]);
    let channels_name_asc = env
        .get(&format!("{snap}/channels?sort=name&sort_dir=asc"), &admin)
        .await;
    let channel_ids_name_asc: Vec<&str> = channels_name_asc.json["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["channel_id"].as_str().unwrap())
        .collect();
    assert_eq!(channel_ids_name_asc, vec![TH1, T1, T2, TH2, TH3]);
    let channels_name_desc = env
        .get(&format!("{snap}/channels?sort=name&sort_dir=desc"), &admin)
        .await;
    let channel_ids_name_desc: Vec<&str> = channels_name_desc.json["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["channel_id"].as_str().unwrap())
        .collect();
    assert_eq!(channel_ids_name_desc, vec![TH3, TH2, T2, T1, TH1]);
    let channels_messages_asc = env
        .get(
            &format!("{snap}/channels?sort=messages&sort_dir=asc"),
            &admin,
        )
        .await;
    let channel_ids_messages_asc: Vec<&str> = channels_messages_asc.json["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["channel_id"].as_str().unwrap())
        .collect();
    assert_eq!(channel_ids_messages_asc, vec![T2, TH1, TH2, TH3, T1]);

    // Invalid direction values are rejected with the standard validation envelope.
    let invalid = env
        .get(
            &format!("{snap}/emojis?sort=count&sort_dir=sideways"),
            &admin,
        )
        .await;
    assert_eq!(invalid.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(invalid.json["error"]["code"], "validation_error");
}

#[tokio::test]
async fn detail_endpoints_cover_members_channels_and_inventory() {
    let env = setup_fixture().await;
    let admin = env.login_user("admin-1").await;
    let created = env
        .post_admin(&format!("/api/guilds/{GUILD}/scans"), json!({}), &admin)
        .await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.body);
    let scan_id = created.json["scan"]["id"].as_str().unwrap().to_string();
    let detail = wait_for_status(&env, &admin, &scan_id, &["completed", "failed"]).await;
    assert_eq!(detail["scan"]["status"], "completed", "{detail}");
    let snap = format!("/api/snapshots/{scan_id}");
    let (snapshot_first, snapshot_last, snapshot_day_count) = fixture_snapshot_bounds(&detail);
    let day_ms = 86_400_000i64;
    let jan09 = chrono::DateTime::parse_from_rfc3339("2026-01-09T00:00:00Z")
        .unwrap()
        .timestamp_millis();
    let jan10 = jan09 + day_ms;
    let jan11 = jan10 + day_ms;
    let jan12 = jan10 + 2 * day_ms;
    let jan14 = jan10 + 4 * day_ms;

    // ---- Member detail: Alice ----
    let alice_detail = env
        .get(&format!("{snap}/members/detail?user_id={ALICE}"), &admin)
        .await;
    assert_eq!(alice_detail.status, StatusCode::OK, "{}", alice_detail.body);
    assert_eq!(alice_detail.json["member"]["id"], ALICE);
    assert_eq!(alice_detail.json["member"]["username"], "Alice");
    assert_eq!(alice_detail.json["total_actions"], 5);
    assert_eq!(alice_detail.json["messages_sent"], 2);
    assert_eq!(alice_detail.json["emoji_occurrences"], 5);
    assert_eq!(alice_detail.json["emoji_messages"], 2);
    assert_eq!(alice_detail.json["reaction_adds"], 0);
    assert_eq!(alice_detail.json["sticker_sends"], 0);
    let alice_top = alice_detail.json["top_emojis"].as_array().unwrap();
    assert_eq!(alice_top.len(), 4);
    assert_eq!(alice_top[0]["emoji"]["emoji_key"], "unicode:🔥");
    assert_eq!(alice_top[0]["count"], 2);
    let alice_channels = alice_detail.json["channels"].as_array().unwrap();
    assert_eq!(alice_channels.len(), 2);
    assert_eq!(alice_channels[0]["channel_id"], T1);
    assert_eq!(alice_channels[0]["count"], 4);
    assert_eq!(alice_channels[1]["channel_id"], TH3);
    assert_eq!(alice_channels[1]["count"], 1);
    let alice_series = alice_detail.json["timeseries"].as_array().unwrap();
    assert_eq!(
        alice_series.len(),
        snapshot_day_count,
        "member detail spans the full snapshot timeline"
    );
    assert_eq!(alice_series[0]["bucket_start"], snapshot_first);
    assert_eq!(alice_series.last().unwrap()["bucket_start"], snapshot_last);
    assert_eq!(point_count(alice_series, jan09), 1);
    assert_eq!(point_count(alice_series, jan10), 4);
    assert_eq!(
        alice_series
            .iter()
            .map(|p| p["count"].as_i64().unwrap())
            .sum::<i64>(),
        5
    );

    // Bob: combined message emoji + reactions + stickers; timeseries per UTC day.
    let bob_detail = env
        .get(&format!("{snap}/members/detail?user_id={BOB}"), &admin)
        .await;
    assert_eq!(bob_detail.json["total_actions"], 7);
    assert_eq!(bob_detail.json["messages_sent"], 1);
    assert_eq!(bob_detail.json["emoji_occurrences"], 3);
    assert_eq!(bob_detail.json["reaction_adds"], 2);
    assert_eq!(bob_detail.json["normal_reactions"], 2);
    assert_eq!(bob_detail.json["super_reactions"], 0);
    assert_eq!(bob_detail.json["sticker_sends"], 2);
    let bob_top = bob_detail.json["top_emojis"].as_array().unwrap();
    assert_eq!(bob_top[0]["emoji"]["emoji_key"], "unicode:🔥");
    assert_eq!(bob_top[0]["count"], 3);
    assert_eq!(
        bob_top[1]["emoji"]["emoji_key"],
        format!("custom:{EMOJI_PEPE}")
    );
    assert_eq!(bob_top[1]["count"], 2);
    let bob_points = bob_detail.json["timeseries"].as_array().unwrap();
    assert_eq!(bob_points.len(), snapshot_day_count);
    assert_eq!(bob_points[0]["bucket_start"], snapshot_first);
    assert_eq!(bob_points.last().unwrap()["bucket_start"], snapshot_last);
    assert_eq!(point_count(bob_points, jan10), 2);
    assert_eq!(point_count(bob_points, jan11), 5);
    assert_eq!(
        bob_points
            .iter()
            .map(|p| p["count"].as_i64().unwrap())
            .sum::<i64>(),
        7
    );

    // Eve is reaction-only (no messages or emoji) but still has a detail view.
    let eve_detail = env
        .get(&format!("{snap}/members/detail?user_id={EVE}"), &admin)
        .await;
    assert_eq!(eve_detail.json["total_actions"], 1);
    assert_eq!(eve_detail.json["messages_sent"], 0);
    assert_eq!(eve_detail.json["reaction_adds"], 1);
    assert_eq!(eve_detail.json["channels"][0]["channel_id"], T2);
    assert_eq!(eve_detail.json["top_emojis"][0]["count"], 1);
    let eve_points = eve_detail.json["timeseries"].as_array().unwrap();
    assert_eq!(eve_points.len(), snapshot_day_count);
    assert_eq!(point_count(eve_points, jan12), 1);
    assert_eq!(
        eve_points
            .iter()
            .map(|p| p["count"].as_i64().unwrap())
            .sum::<i64>(),
        1
    );

    // Member detail honors emoji source filters for emote facts but not message volume.
    let alice_unicode = env
        .get(
            &format!("{snap}/members/detail?user_id={ALICE}&emoji_source=unicode"),
            &admin,
        )
        .await;
    assert_eq!(alice_unicode.json["emoji_occurrences"], 3);
    assert_eq!(alice_unicode.json["total_actions"], 3);
    assert_eq!(alice_unicode.json["messages_sent"], 2);
    assert_eq!(
        alice_unicode.json["top_emojis"].as_array().unwrap().len(),
        2
    );
    let alice_unicode_points = alice_unicode.json["timeseries"].as_array().unwrap();
    assert_eq!(alice_unicode_points.len(), snapshot_day_count);
    assert_eq!(point_count(alice_unicode_points, jan09), 1);
    assert_eq!(point_count(alice_unicode_points, jan10), 2);

    // Active date filters narrow values but the detail chart still spans the full snapshot.
    let alice_filtered = env
        .get(
            &format!(
                "{snap}/members/detail?user_id={ALICE}&emoji_source=unicode&from={jan10}&to={}",
                jan11 - 1
            ),
            &admin,
        )
        .await;
    assert_eq!(
        alice_filtered.status,
        StatusCode::OK,
        "{}",
        alice_filtered.body
    );
    assert_eq!(alice_filtered.json["emoji_occurrences"], 2);
    assert_eq!(alice_filtered.json["total_actions"], 2);
    assert_eq!(alice_filtered.json["messages_sent"], 1);
    assert_eq!(
        alice_filtered.json["top_emojis"].as_array().unwrap().len(),
        1
    );
    let alice_filtered_points = alice_filtered.json["timeseries"].as_array().unwrap();
    assert_eq!(alice_filtered_points.len(), snapshot_day_count);
    assert_eq!(alice_filtered_points[0]["bucket_start"], snapshot_first);
    assert_eq!(
        alice_filtered_points.last().unwrap()["bucket_start"],
        snapshot_last
    );
    assert_eq!(point_count(alice_filtered_points, jan10), 2);
    assert_eq!(
        alice_filtered_points
            .iter()
            .map(|p| p["count"].as_i64().unwrap())
            .sum::<i64>(),
        2
    );

    let missing_member = env.get(&format!("{snap}/members/detail"), &admin).await;
    assert_eq!(missing_member.status, StatusCode::UNPROCESSABLE_ENTITY);
    let unknown_member = env
        .get(&format!("{snap}/members/detail?user_id=404"), &admin)
        .await;
    assert_eq!(unknown_member.status, StatusCode::NOT_FOUND);

    // ---- Channel detail: T1 (#general) ----
    let t1_detail = env
        .get(&format!("{snap}/channels/detail?channel_id={T1}"), &admin)
        .await;
    assert_eq!(t1_detail.status, StatusCode::OK, "{}", t1_detail.body);
    assert_eq!(t1_detail.json["channel"]["channel_id"], T1);
    assert_eq!(t1_detail.json["channel"]["name"], "general");
    assert_eq!(t1_detail.json["channel"]["is_thread"], false);
    assert_eq!(t1_detail.json["messages_sent"], 2);
    assert_eq!(t1_detail.json["emoji_occurrences"], 7);
    assert_eq!(t1_detail.json["reaction_adds"], 4);
    assert_eq!(t1_detail.json["sticker_sends"], 2);
    assert_eq!(t1_detail.json["total_actions"], 13);
    assert_eq!(t1_detail.json["unique_members"], 4);
    let t1_points = t1_detail.json["timeseries"].as_array().unwrap();
    assert_eq!(t1_points.len(), snapshot_day_count);
    assert_eq!(t1_points[0]["bucket_start"], snapshot_first);
    assert_eq!(t1_points.last().unwrap()["bucket_start"], snapshot_last);
    assert_eq!(point_count(t1_points, jan10), 8);
    assert_eq!(point_count(t1_points, jan11), 5);
    assert_eq!(
        t1_points
            .iter()
            .map(|p| p["count"].as_i64().unwrap())
            .sum::<i64>(),
        13
    );
    let t1_users = t1_detail.json["top_users"].as_array().unwrap();
    assert_eq!(t1_users.len(), 4);
    assert_eq!(t1_users[0]["user_id"], BOB);
    assert_eq!(t1_users[0]["count"], 7);
    assert_eq!(t1_users[1]["user_id"], ALICE);
    assert_eq!(t1_users[1]["count"], 4);
    let t1_emojis = t1_detail.json["top_emojis"].as_array().unwrap();
    assert_eq!(t1_emojis.len(), 3);
    assert_eq!(t1_emojis[0]["emoji"]["emoji_key"], "unicode:🔥");
    assert_eq!(t1_emojis[0]["count"], 7);
    assert_eq!(
        t1_emojis[1]["emoji"]["emoji_key"],
        format!("custom:{EMOJI_PEPE}")
    );
    assert_eq!(t1_emojis[1]["count"], 3);
    assert_eq!(
        t1_emojis[2]["emoji"]["emoji_key"],
        format!("custom:{EMOJI_EXT}")
    );
    assert_eq!(t1_emojis[2]["count"], 1);

    // Thread detail carries parent metadata and its own metrics.
    let th2_detail = env
        .get(&format!("{snap}/channels/detail?channel_id={TH2}"), &admin)
        .await;
    assert_eq!(th2_detail.status, StatusCode::OK, "{}", th2_detail.body);
    assert_eq!(th2_detail.json["channel"]["is_thread"], true);
    assert_eq!(th2_detail.json["channel"]["parent_id"], T1);
    assert_eq!(th2_detail.json["total_actions"], 1);
    assert_eq!(th2_detail.json["messages_sent"], 1);
    assert_eq!(th2_detail.json["unique_members"], 1);
    assert_eq!(th2_detail.json["top_users"][0]["user_id"], DAN);
    assert_eq!(th2_detail.json["top_emojis"][0]["count"], 1);

    // Channel detail honors emoji source filtering.
    let t1_unicode = env
        .get(
            &format!("{snap}/channels/detail?channel_id={T1}&emoji_source=unicode"),
            &admin,
        )
        .await;
    assert_eq!(t1_unicode.json["emoji_occurrences"], 4);
    assert_eq!(t1_unicode.json["reaction_adds"], 3);
    assert_eq!(t1_unicode.json["sticker_sends"], 0);
    assert_eq!(t1_unicode.json["total_actions"], 7);
    assert_eq!(t1_unicode.json["messages_sent"], 2);
    assert_eq!(t1_unicode.json["top_emojis"].as_array().unwrap().len(), 1);
    let t1_unicode_points = t1_unicode.json["timeseries"].as_array().unwrap();
    assert_eq!(t1_unicode_points.len(), snapshot_day_count);
    assert_eq!(
        t1_unicode_points
            .iter()
            .map(|p| p["count"].as_i64().unwrap())
            .sum::<i64>(),
        7
    );

    let missing_channel = env.get(&format!("{snap}/channels/detail"), &admin).await;
    assert_eq!(missing_channel.status, StatusCode::UNPROCESSABLE_ENTITY);
    let unknown_channel = env
        .get(&format!("{snap}/channels/detail?channel_id=404"), &admin)
        .await;
    assert_eq!(unknown_channel.status, StatusCode::NOT_FOUND);

    // ---- Inventory emoji detail ----
    let pepe_detail = env
        .get(
            &format!("{snap}/inventory/emojis/detail?emoji_key=custom:{EMOJI_PEPE}"),
            &admin,
        )
        .await;
    assert_eq!(pepe_detail.status, StatusCode::OK, "{}", pepe_detail.body);
    assert_eq!(
        pepe_detail.json["emoji"]["emoji_key"],
        format!("custom:{EMOJI_PEPE}")
    );
    assert_eq!(pepe_detail.json["emoji"]["in_guild"], true);
    assert_eq!(pepe_detail.json["message_occurrences"], 3);
    assert_eq!(pepe_detail.json["reaction_adds"], 1);
    assert_eq!(pepe_detail.json["total_uses"], 4);
    assert_eq!(pepe_detail.json["messages"], 3);
    assert_eq!(pepe_detail.json["unique_users"], 3);
    let pepe_points = pepe_detail.json["timeseries"].as_array().unwrap();
    assert_eq!(
        pepe_points.len(),
        snapshot_day_count,
        "inventory detail spans the full snapshot timeline"
    );
    assert_eq!(pepe_points[0]["bucket_start"], snapshot_first);
    assert_eq!(pepe_points.last().unwrap()["bucket_start"], snapshot_last);
    assert_eq!(point_count(pepe_points, jan10), 2);
    assert_eq!(point_count(pepe_points, jan11), 1);
    assert_eq!(point_count(pepe_points, jan14), 1);
    assert_eq!(
        pepe_points
            .iter()
            .map(|p| p["count"].as_i64().unwrap())
            .sum::<i64>(),
        4
    );
    let pepe_users = pepe_detail.json["top_users"].as_array().unwrap();
    assert_eq!(pepe_users[0]["user_id"], BOB);
    assert_eq!(pepe_users[0]["count"], 2);
    let pepe_channels = pepe_detail.json["channels"].as_array().unwrap();
    assert_eq!(pepe_channels[0]["channel_id"], T1);
    assert_eq!(pepe_channels[0]["count"], 3);
    assert_eq!(pepe_channels[1]["channel_id"], TH2);
    assert_eq!(pepe_channels[1]["count"], 1);

    // Inventory detail ignores emoji_source like the inventory table.
    let pepe_unicode = env
        .get(
            &format!(
                "{snap}/inventory/emojis/detail?emoji_key=custom:{EMOJI_PEPE}&emoji_source=unicode"
            ),
            &admin,
        )
        .await;
    assert_eq!(pepe_unicode.status, StatusCode::OK, "{}", pepe_unicode.body);
    assert_eq!(pepe_unicode.json["message_occurrences"], 3);
    assert_eq!(pepe_unicode.json["reaction_adds"], 1);
    assert_eq!(pepe_unicode.json["total_uses"], 4);
    let pepe_unicode_points = pepe_unicode.json["timeseries"].as_array().unwrap();
    assert_eq!(pepe_unicode_points.len(), snapshot_day_count);
    assert_eq!(
        pepe_unicode_points
            .iter()
            .map(|p| p["count"].as_i64().unwrap())
            .sum::<i64>(),
        4
    );

    let unused_emoji = env
        .get(
            &format!(
                "{snap}/inventory/emojis/detail?emoji_key=custom:{EMOJI_UNUSED}&emoji_source=unicode"
            ),
            &admin,
        )
        .await;
    assert_eq!(unused_emoji.status, StatusCode::OK, "{}", unused_emoji.body);
    assert_eq!(unused_emoji.json["total_uses"], 0);
    assert_eq!(unused_emoji.json["messages"], 0);
    assert_eq!(unused_emoji.json["unique_users"], 0);
    let unused_emoji_points = unused_emoji.json["timeseries"].as_array().unwrap();
    assert_eq!(
        unused_emoji_points.len(),
        snapshot_day_count,
        "unused inventory assets still chart the full zero timeline"
    );
    assert_eq!(unused_emoji_points[0]["bucket_start"], snapshot_first);
    assert_eq!(
        unused_emoji_points.last().unwrap()["bucket_start"],
        snapshot_last
    );
    assert!(
        unused_emoji_points
            .iter()
            .all(|p| p["count"].as_i64() == Some(0))
    );
    assert!(
        unused_emoji.json["top_users"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert!(unused_emoji.json["channels"].as_array().unwrap().is_empty());

    let external_emoji = env
        .get(
            &format!("{snap}/inventory/emojis/detail?emoji_key=custom:{EMOJI_EXT}"),
            &admin,
        )
        .await;
    assert_eq!(external_emoji.status, StatusCode::NOT_FOUND);
    let missing_emoji_key = env
        .get(&format!("{snap}/inventory/emojis/detail"), &admin)
        .await;
    assert_eq!(missing_emoji_key.status, StatusCode::UNPROCESSABLE_ENTITY);

    // ---- Inventory sticker detail ----
    let guild_sticker_detail = env
        .get(
            &format!(
                "{snap}/inventory/stickers/detail?sticker_id={STICKER_GUILD}&emoji_source=unicode"
            ),
            &admin,
        )
        .await;
    assert_eq!(
        guild_sticker_detail.status,
        StatusCode::OK,
        "{}",
        guild_sticker_detail.body
    );
    assert_eq!(
        guild_sticker_detail.json["sticker"]["sticker_id"],
        STICKER_GUILD
    );
    assert_eq!(guild_sticker_detail.json["count"], 1);
    assert_eq!(guild_sticker_detail.json["messages"], 1);
    assert_eq!(guild_sticker_detail.json["unique_users"], 1);
    assert!(
        (guild_sticker_detail.json["share"].as_f64().unwrap() - 0.5).abs() < 1e-9,
        "share uses the source-independent inventory scope"
    );
    assert_eq!(guild_sticker_detail.json["top_users"][0]["user_id"], BOB);
    assert_eq!(guild_sticker_detail.json["channels"][0]["channel_id"], T1);
    let guild_sticker_points = guild_sticker_detail.json["timeseries"].as_array().unwrap();
    assert_eq!(guild_sticker_points.len(), snapshot_day_count);
    assert_eq!(guild_sticker_points[0]["bucket_start"], snapshot_first);
    assert_eq!(
        guild_sticker_points.last().unwrap()["bucket_start"],
        snapshot_last
    );
    assert_eq!(point_count(guild_sticker_points, jan11), 1);
    assert_eq!(
        guild_sticker_points
            .iter()
            .map(|p| p["count"].as_i64().unwrap())
            .sum::<i64>(),
        1
    );

    let all_scope_sticker = env
        .get(
            &format!(
                "{snap}/inventory/stickers/detail?sticker_id={STICKER_GUILD}&author_scope=all"
            ),
            &admin,
        )
        .await;
    assert_eq!(all_scope_sticker.json["count"], 2);
    assert_eq!(all_scope_sticker.json["unique_users"], 2);

    let unused_sticker = env
        .get(
            &format!("{snap}/inventory/stickers/detail?sticker_id={STICKER_UNUSED}"),
            &admin,
        )
        .await;
    assert_eq!(
        unused_sticker.status,
        StatusCode::OK,
        "{}",
        unused_sticker.body
    );
    assert_eq!(unused_sticker.json["count"], 0);
    let unused_sticker_points = unused_sticker.json["timeseries"].as_array().unwrap();
    assert_eq!(unused_sticker_points.len(), snapshot_day_count);
    assert_eq!(unused_sticker_points[0]["bucket_start"], snapshot_first);
    assert_eq!(
        unused_sticker_points.last().unwrap()["bucket_start"],
        snapshot_last
    );
    assert!(
        unused_sticker_points
            .iter()
            .all(|p| p["count"].as_i64() == Some(0))
    );
    let other_sticker = env
        .get(
            &format!("{snap}/inventory/stickers/detail?sticker_id={STICKER_OTHER}"),
            &admin,
        )
        .await;
    assert_eq!(other_sticker.status, StatusCode::NOT_FOUND);
    let missing_sticker = env
        .get(&format!("{snap}/inventory/stickers/detail"), &admin)
        .await;
    assert_eq!(missing_sticker.status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn my_stats_report_viewer_activity_rank_and_empty_state() {
    let env = setup_fixture().await;
    let admin = env.login_user("admin-1").await;
    let created = env
        .post_admin(&format!("/api/guilds/{GUILD}/scans"), json!({}), &admin)
        .await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.body);
    let scan_id = created.json["scan"]["id"].as_str().unwrap().to_string();
    let detail = wait_for_status(&env, &admin, &scan_id, &["completed", "failed"]).await;
    assert_eq!(detail["scan"]["status"], "completed", "{detail}");
    let snap = format!("/api/snapshots/{scan_id}");
    let (snapshot_first, snapshot_last, snapshot_day_count) = fixture_snapshot_bounds(&detail);

    // Admin not captured in the scan still gets a 200 with profile and zero stats.
    let admin_me = env.get(&format!("{snap}/me"), &admin).await;
    assert_eq!(admin_me.status, StatusCode::OK, "{}", admin_me.body);
    assert_eq!(admin_me.json["member"]["id"], "admin-1");
    assert_eq!(admin_me.json["member"]["username"], "Admin");
    assert_eq!(admin_me.json["in_snapshot"], false);
    assert_eq!(admin_me.json["total_actions"], 0);
    assert_eq!(admin_me.json["messages_sent"], 0);
    assert_eq!(admin_me.json["active_days"], 0);
    assert!(admin_me.json["rank"].is_null());
    assert_eq!(admin_me.json["ranked_members"], 5);
    let admin_points = admin_me.json["timeseries"].as_array().unwrap();
    assert_eq!(admin_points.len(), snapshot_day_count);
    assert_eq!(admin_points[0]["bucket_start"], snapshot_first);
    assert_eq!(admin_points.last().unwrap()["bucket_start"], snapshot_last);
    assert!(admin_points.iter().all(|p| {
        p["messages"].as_i64() == Some(0)
            && p["message_emoji"].as_i64() == Some(0)
            && p["reaction"].as_i64() == Some(0)
            && p["sticker"].as_i64() == Some(0)
    }));
    assert!(admin_me.json["top_emojis"].as_array().unwrap().is_empty());
    assert!(admin_me.json["channels"].as_array().unwrap().is_empty());

    // Alice (a guild member) sees her own captured stats and rank.
    let alice = env.login_user(ALICE).await;
    let alice_me = env.get(&format!("{snap}/me"), &alice).await;
    assert_eq!(alice_me.status, StatusCode::OK, "{}", alice_me.body);
    assert_eq!(alice_me.json["member"]["id"], ALICE);
    assert_eq!(alice_me.json["member"]["username"], "Alice");
    assert_eq!(alice_me.json["in_snapshot"], true);
    assert_eq!(alice_me.json["total_actions"], 5);
    assert_eq!(alice_me.json["messages_sent"], 2);
    assert_eq!(alice_me.json["emoji_occurrences"], 5);
    assert_eq!(alice_me.json["emoji_messages"], 2);
    assert_eq!(alice_me.json["reaction_adds"], 0);
    assert_eq!(alice_me.json["sticker_sends"], 0);
    assert_eq!(alice_me.json["rank"], 2);
    assert_eq!(alice_me.json["ranked_members"], 5);
    assert_eq!(alice_me.json["active_days"], 2);
    assert_eq!(
        alice_me.json["top_emojis"][0]["emoji"]["emoji_key"],
        "unicode:🔥"
    );
    assert_eq!(alice_me.json["top_emojis"][0]["count"], 2);
    assert_eq!(alice_me.json["channels"][0]["channel_id"], T1);
    assert_eq!(alice_me.json["channels"][0]["count"], 4);
    assert_eq!(alice_me.json["channels"][0]["messages_sent"], 1);
    assert_eq!(alice_me.json["channels"][1]["channel_id"], TH3);
    assert_eq!(alice_me.json["channels"][1]["count"], 1);
    assert_eq!(alice_me.json["channels"][1]["messages_sent"], 1);

    let day_ms = 86_400_000i64;
    let jan09 = chrono::DateTime::parse_from_rfc3339("2026-01-09T00:00:00Z")
        .unwrap()
        .timestamp_millis();
    let jan10 = jan09 + day_ms;
    let alice_points = alice_me.json["timeseries"].as_array().unwrap();
    assert_eq!(alice_points.len(), snapshot_day_count);
    assert_eq!(alice_points[0]["bucket_start"], snapshot_first);
    assert_eq!(alice_points.last().unwrap()["bucket_start"], snapshot_last);
    let alice_jan09 = alice_points
        .iter()
        .find(|p| p["bucket_start"] == jan09)
        .unwrap();
    assert_eq!(alice_jan09["messages"], 1);
    assert_eq!(alice_jan09["message_emoji"], 1);
    assert_eq!(alice_jan09["reaction"], 0);
    assert_eq!(alice_jan09["sticker"], 0);
    let alice_jan10 = alice_points
        .iter()
        .find(|p| p["bucket_start"] == jan10)
        .unwrap();
    assert_eq!(alice_jan10["messages"], 1);
    assert_eq!(alice_jan10["message_emoji"], 4);
    assert_eq!(
        alice_points
            .iter()
            .map(|p| p["messages"].as_i64().unwrap())
            .sum::<i64>(),
        2
    );
    assert_eq!(
        alice_points
            .iter()
            .map(|p| p["message_emoji"].as_i64().unwrap())
            .sum::<i64>(),
        5
    );

    // Active filters narrow values/rank while the timeline still spans the snapshot.
    let filtered = env
        .get(
            &format!(
                "{snap}/me?emoji_source=unicode&from={jan10}&to={}",
                jan10 + day_ms - 1
            ),
            &alice,
        )
        .await;
    assert_eq!(filtered.status, StatusCode::OK, "{}", filtered.body);
    assert_eq!(filtered.json["total_actions"], 2);
    assert_eq!(filtered.json["emoji_occurrences"], 2);
    assert_eq!(filtered.json["messages_sent"], 1);
    assert_eq!(filtered.json["rank"], 1);
    assert_eq!(filtered.json["ranked_members"], 4);
    assert_eq!(filtered.json["active_days"], 1);
    assert_eq!(
        filtered.json["top_emojis"].as_array().unwrap().len(),
        1,
        "source filter removes server/external emoji"
    );
    assert_eq!(filtered.json["channels"][0]["channel_id"], T1);
    assert_eq!(filtered.json["channels"][0]["count"], 2);
    assert_eq!(
        filtered.json["channels"][0]["messages_sent"], 1,
        "channel message counts follow date/channel scope but ignore emoji source"
    );
    let filtered_points = filtered.json["timeseries"].as_array().unwrap();
    assert_eq!(filtered_points.len(), snapshot_day_count);
    assert_eq!(filtered_points[0]["bucket_start"], snapshot_first);
    assert_eq!(
        filtered_points.last().unwrap()["bucket_start"],
        snapshot_last
    );
    let filtered_jan10 = filtered_points
        .iter()
        .find(|p| p["bucket_start"] == jan10)
        .unwrap();
    assert_eq!(filtered_jan10["messages"], 1);
    assert_eq!(filtered_jan10["message_emoji"], 2);
}

fn utc_day_ms(ms: i64) -> i64 {
    ms.div_euclid(86_400_000) * 86_400_000
}

/// Fixture scans with default options include MSG_OLD (2025-12-01) through the scan cutoff.
fn fixture_snapshot_bounds(scan_detail: &Value) -> (i64, i64, usize) {
    let first = chrono::DateTime::parse_from_rfc3339("2025-12-01T00:00:00Z")
        .unwrap()
        .timestamp_millis();
    let cutoff_at = scan_detail["scan"]["cutoff_at"]
        .as_i64()
        .expect("scan cutoff_at");
    let last = utc_day_ms(cutoff_at);
    let count = ((last - first) / 86_400_000 + 1) as usize;
    (first, last, count)
}

fn point_count(points: &[Value], bucket: i64) -> i64 {
    points
        .iter()
        .find(|p| p["bucket_start"].as_i64() == Some(bucket))
        .map(|p| p["count"].as_i64().unwrap())
        .unwrap_or_else(|| panic!("missing bucket {bucket}"))
}

async fn messages_sent_for_source(env: &TestEnv, snap: &str, source: &str, admin: &Session) -> i64 {
    env.get(&format!("{snap}/summary?emoji_source={source}"), admin)
        .await
        .json["totals"]["messages_sent"]
        .as_i64()
        .unwrap()
}

#[tokio::test]
async fn scan_creation_validates_inputs_and_state_transitions() {
    let env = setup_fixture().await;
    let admin = env.login_user("admin-1").await;

    let empty_channels = env
        .post_admin(
            &format!("/api/guilds/{GUILD}/scans"),
            json!({ "channel_ids": [] }),
            &admin,
        )
        .await;
    assert_eq!(empty_channels.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(empty_channels.json["error"]["code"], "validation_error");

    let bad_dates = env
        .post_admin(
            &format!("/api/guilds/{GUILD}/scans"),
            json!({ "date_from": 2000, "date_to": 1000 }),
            &admin,
        )
        .await;
    assert_eq!(bad_dates.status, StatusCode::UNPROCESSABLE_ENTITY);

    let bad_channel = env
        .post_admin(
            &format!("/api/guilds/{GUILD}/scans"),
            json!({ "channel_ids": ["not-a-channel"] }),
            &admin,
        )
        .await;
    assert_eq!(bad_channel.status, StatusCode::UNPROCESSABLE_ENTITY);

    let bad_guild = env
        .post_admin("/api/guilds/not-a-guild/scans", json!({}), &admin)
        .await;
    assert_eq!(bad_guild.status, StatusCode::BAD_REQUEST);

    let unknown_guild = env
        .post_admin("/api/guilds/123456789012345678/scans", json!({}), &admin)
        .await;
    assert_eq!(
        unknown_guild.status,
        StatusCode::NOT_FOUND,
        "{}",
        unknown_guild.body
    );

    let setup_bad = env.get("/api/guilds/not-a-guild/scan-setup", &admin).await;
    assert_eq!(setup_bad.status, StatusCode::BAD_REQUEST);

    assert_eq!(
        env.get("/api/scans/missing", &admin).await.status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        env.post_admin("/api/scans/missing/cancel", json!({}), &admin)
            .await
            .status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        env.post_admin("/api/scans/missing/resume", json!({}), &admin)
            .await
            .status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        env.delete_admin("/api/scans/missing", &admin).await.status,
        StatusCode::NOT_FOUND
    );

    // Completed scans cannot be cancelled or resumed.
    seed_snapshot(
        &env,
        "done-scan",
        GUILD,
        "Fixture Server",
        "admin-1",
        "completed",
    )
    .await;
    assert_eq!(
        env.post_admin("/api/scans/done-scan/cancel", json!({}), &admin)
            .await
            .status,
        StatusCode::CONFLICT
    );
    assert_eq!(
        env.post_admin("/api/scans/done-scan/resume", json!({}), &admin)
            .await
            .status,
        StatusCode::CONFLICT
    );

    // Invalid analytics filters are rejected with a validation error.
    for uri in [
        "/api/snapshots/done-scan/summary?from=200&to=100",
        "/api/snapshots/done-scan/summary?author_scope=wat",
        "/api/snapshots/done-scan/summary?reaction_kind=wat",
        "/api/snapshots/done-scan/emojis?kind=wat",
        "/api/snapshots/done-scan/timeseries?granularity=wat",
        "/api/snapshots/done-scan/emojis?channels=not-a-channel",
    ] {
        let resp = env.get(uri, &admin).await;
        assert_eq!(
            resp.status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "GET {uri}: {}",
            resp.body
        );
        assert_eq!(resp.json["error"]["code"], "validation_error");
    }
    let missing_key = env
        .get(
            "/api/snapshots/done-scan/emojis/detail?kind=messages",
            &admin,
        )
        .await;
    assert_eq!(missing_key.status, StatusCode::UNPROCESSABLE_ENTITY);
}
