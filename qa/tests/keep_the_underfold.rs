//! In a database of its own, because the step it checks runs once per database.
//!
//! Requires Postgres: set `MELD_DATABASE_URL` (see qa/scripts/local_pg.sh).

use meld_db::Db;
use meld_proto::delves::first_delve_done;
use sqlx::{Connection, Executor, PgConnection};
use uuid::Uuid;

#[tokio::test]
async fn the_underfold_stays_open_for_those_who_had_it_and_only_for_them() {
    let shared = std::env::var("MELD_DATABASE_URL").expect("set MELD_DATABASE_URL (see qa/scripts/local_pg.sh)");
    let name = format!("dg98_{}", Uuid::new_v4().simple());
    let (server, _) = shared.rsplit_once('/').expect("a database url");
    let own = format!("{server}/{name}");
    let mut admin = PgConnection::connect(&shared).await.unwrap();
    admin.execute(format!("CREATE DATABASE {name}").as_str()).await.unwrap();

    let checked = tokio::spawn(async move {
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
    admin.execute(format!("DROP DATABASE {name} WITH (FORCE)").as_str()).await.unwrap();
    checked.unwrap();
}
