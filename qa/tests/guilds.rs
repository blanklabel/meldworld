//! SOC-2: a guild is kept in Postgres, whoever is or is not connected.
//! Requires Postgres: set `MELD_DATABASE_URL` (see qa/scripts/local_pg.sh).

use meld_db::{Db, DbError};
use meld_proto::flags::{Flag, Part};
use meld_proto::guilds::{Act, Joining, Ladder, Rank};
use uuid::Uuid;

type Who = (Uuid, String);

const LADDER: Ladder = Ladder { step: 9, top: 2, members: 2, members_per_level: 1, places: 3, places_per_level: 1 };

async fn player(db: &Db, tag: &str) -> Who {
    let name = format!("{tag}_{}", &Uuid::new_v4().simple().to_string()[..8]);
    (db.register(&name, &Uuid::new_v4().to_string()).await.unwrap().player_id, name)
}

fn by(p: &Who) -> (Uuid, &str) {
    (p.0, &p.1)
}

fn refused<T: std::fmt::Debug>(r: Result<T, DbError>) -> String {
    match r {
        Err(DbError::Refused(why)) => why,
        r => panic!("{r:?}"),
    }
}

#[tokio::test]
async fn a_guild_is_kept_and_its_rules_hold_in_postgres() {
    let url = std::env::var("MELD_DATABASE_URL").expect("set MELD_DATABASE_URL");
    let db = Db::connect(&url, 4).await.unwrap();
    db.migrate().await.unwrap();
    let (anna, bert, cleo) = (player(&db, "anna").await, player(&db, "bert").await, player(&db, "cleo").await);
    let unlike = Uuid::new_v4().simple().to_string();
    let (name, tag) = (format!("Ash {}", &unlike[..12]), unlike[..5].to_string());

    let purse = db.get_vault(anna.0).await.unwrap().0;
    assert!(refused(db.found_guild(by(&anna), &name, &tag, purse + 1).await).contains("costs"));
    let g = db.found_guild(by(&anna), &name, &tag, purse).await.unwrap().id;
    assert_eq!(db.get_vault(anna.0).await.unwrap().0, 0);
    assert!(refused(db.found_guild(by(&bert), &name.to_uppercase(), "zz9zz", 0).await).contains("called"));
    assert!(refused(db.found_guild(by(&bert), &unlike[12..30], &tag.to_uppercase(), 0).await).contains("tag"));
    assert!(refused(db.found_guild(by(&anna), &unlike[12..30], &unlike[5..10], 0).await).contains("already"));

    let act = |p: &Who, a: Act| {
        let (db, p) = (db.clone(), p.clone());
        async move { db.act_on_guild(by(&p), g, &a, &LADDER).await }
    };
    act(&bert, Act::Join).await.unwrap();
    act(&anna, Act::Invite { username: cleo.1.to_uppercase() }).await.unwrap();
    let (_, asks) = db.guilds_of(cleo.0).await.unwrap();
    assert_eq!(asks[0].1.invited_by.as_deref(), Some(anna.1.as_str()));
    act(&anna, Act::Admit { username: bert.1.clone() }).await.unwrap();
    assert!(refused(act(&cleo, Act::Join).await).contains("full"));
    act(&anna, Act::SetRank { username: bert.1.clone(), rank: Rank::Officer }).await.unwrap();
    act(&bert, Act::Motto { text: "Onward".into() }).await.unwrap();
    let new = db.guild(g).await.unwrap().unwrap().flag;
    assert_eq!(new, Flag::of(g.as_u128()));
    let flag = Flag::of(9).with(Part::Emblem, 7);
    act(&bert, Act::Flag { flag }).await.unwrap();
    act(&anna, Act::Joining { how: Joining::Open }).await.unwrap();

    // Read by a connection that had nothing to do with any of it.
    let again = Db::connect(&url, 1).await.unwrap();
    let kept = again.guild(g).await.unwrap().unwrap();
    assert_eq!(kept.flag, flag);
    assert!(again.list_guilds(&LADDER).await.unwrap().iter().all(|l| l.id != g.to_string() || l.flag == flag));
    assert_eq!((kept.motto.as_str(), kept.joining, kept.asks.len()), ("Onward", Joining::Open, 1));
    let ranks: Vec<_> = kept.members.iter().map(|m| (m.username.as_str(), m.rank)).collect();
    assert_eq!(ranks, [(anna.1.as_str(), Rank::Leader), (bert.1.as_str(), Rank::Officer)]);

    act(&anna, Act::HandOver { username: bert.1.clone() }).await.unwrap();
    act(&anna, Act::Leave).await.unwrap();
    // Two at once for the one place left.
    let (a, c) = tokio::join!(act(&anna, Act::Join), act(&cleo, Act::Join));
    assert!(a.is_ok() != c.is_ok(), "{a:?} {c:?}");
    act(&bert, Act::Disband).await.unwrap();
    assert!(db.guild(g).await.unwrap().is_none());
    for p in [&anna, &bert, &cleo] {
        assert_eq!(db.guilds_of(p.0).await.unwrap().0, None);
    }
}
