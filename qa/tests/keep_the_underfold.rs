//! In a database of its own, because each step it checks runs once per database.
//!
//! Requires Postgres: set `MELD_DATABASE_URL` (see qa/scripts/local_pg.sh).

use meld_db::Db;
use meld_proto::delve_conditions::{open_to, CONDITIONS};
use meld_proto::delves::first_delve_done;
use sqlx::{Connection, Executor, PgConnection};
use uuid::Uuid;

async fn in_a_database_of_its_own<F: std::future::Future<Output = ()> + Send + 'static>(test: impl FnOnce(String) -> F) {
    let shared = std::env::var("MELD_DATABASE_URL").expect("set MELD_DATABASE_URL (see qa/scripts/local_pg.sh)");
    let name = format!("once_{}", Uuid::new_v4().simple());
    let (server, _) = shared.rsplit_once('/').expect("a database url");
    let own = format!("{server}/{name}");
    let mut admin = PgConnection::connect(&shared).await.unwrap();
    admin.execute(format!("CREATE DATABASE {name}").as_str()).await.unwrap();
    let checked = tokio::spawn(test(own)).await;
    admin.execute(format!("DROP DATABASE {name} WITH (FORCE)").as_str()).await.unwrap();
    checked.unwrap();
}

#[tokio::test]
async fn the_underfold_stays_open_for_those_who_had_it_and_only_for_them() {
    in_a_database_of_its_own(|own| async move {
        let db = Db::connect(&own, 4).await.unwrap();
        db.migrate().await.unwrap();
        let grant = |who: Uuid, keys: &'static [&'static str]| {
            let (db, keys) = (db.clone(), keys.iter().map(|k| k.to_string()).collect::<Vec<_>>());
            async move { db.grant_unlocks(who, &keys).await.unwrap() }
        };
        let had_it = db.register("had_it", &Uuid::new_v4().to_string()).await.unwrap().player_id;
        let half_way = db.register("half_way", &Uuid::new_v4().to_string()).await.unwrap().player_id;
        grant(had_it, &["party_slot_2", "class_hunter"]).await;
        grant(half_way, &["party_slot_2"]).await;

        let mut raw = PgConnection::connect(&own).await.unwrap();
        raw.execute("DELETE FROM steps_taken").await.unwrap();
        db.migrate().await.unwrap();
        assert!(first_delve_done(&db.get_unlocks(had_it).await.unwrap()));
        assert!(!first_delve_done(&db.get_unlocks(half_way).await.unwrap()));

        grant(half_way, &["class_hunter"]).await;
        db.migrate().await.unwrap();
        assert!(!first_delve_done(&db.get_unlocks(half_way).await.unwrap()), "a restart let them out early");
    })
    .await;
}

/// DC-1: whoever had beaten The Underfold before it took conditions has the first one open.
#[tokio::test]
async fn the_first_condition_is_open_to_those_who_had_beaten_the_underfold() {
    in_a_database_of_its_own(|own| async move {
        let db = Db::connect(&own, 4).await.unwrap();
        db.migrate().await.unwrap();
        let open = |who: Uuid| {
            let db = db.clone();
            async move { open_to(&db.get_unlocks(who).await.unwrap()) }
        };
        let mut raw = PgConnection::connect(&own).await.unwrap();
        let mut who = Vec::new();
        for (name, delve, board) in [
            ("beat_it", "underfold", "fastest"),
            ("got_deep", "underfold", "deepest"),
            ("garden", "sunken_garden", "fastest"),
        ] {
            let id = db.register(name, &Uuid::new_v4().to_string()).await.unwrap().player_id;
            sqlx::query("INSERT INTO delve_board (season, delve, board, player_id, depth, ticks, group_size) VALUES (1, $1, $2, $3, 10, 9000, 1)")
                .bind(delve)
                .bind(board)
                .bind(id)
                .execute(&mut raw)
                .await
                .unwrap();
            who.push(id);
        }
        assert_eq!(open(who[0]).await, 0, "nothing opens while conditions are off");
        db.credit_who_beat_the_deep_delve().await.unwrap();
        assert_eq!([open(who[0]).await, open(who[1]).await, open(who[2]).await], [1, 0, 0]);

        raw.execute("UPDATE delve_board SET board = 'fastest'").await.unwrap();
        db.credit_who_beat_the_deep_delve().await.unwrap();
        assert_eq!(open(who[1]).await, 0, "it is done once");

        db.grant_unlocks(who[0], &[CONDITIONS[1].key.to_string()]).await.unwrap();
        let after_a_restart = Db::connect(&own, 1).await.unwrap();
        after_a_restart.migrate().await.unwrap();
        assert_eq!(open_to(&after_a_restart.get_unlocks(who[0]).await.unwrap()), 2);
    })
    .await;
}
