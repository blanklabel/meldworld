//! A run's haul reaches the Vault whole and once, in memory and, where `MELD_DATABASE_URL` names
//! one, in Postgres.

use meld_db::{Db, Haul, LootedGear};
use meld_proto::Insurance;
use uuid::Uuid;

fn ring() -> LootedGear {
    LootedGear {
        gear_id: Uuid::now_v7(),
        name: "Ring".into(),
        slot: "accessory".into(),
        class_key: String::new(),
        insurance: Insurance::Insured,
        tier: 1,
        base_max_durability: 100,
        max_durability: 100,
        damage_modifiers: "{}".into(),
        affixes: "[]".into(),
        atk_bonus: 1,
        def_bonus: 0,
        spd_bonus: 0,
        family: String::new(),
        armor_weight: String::new(),
        unique_key: String::new(),
        set_key: String::new(),
    }
}

async fn whole_and_once(url: &str) {
    let db = Db::connect(url, 8).await.unwrap();
    if url.starts_with("postgres") {
        db.migrate().await.unwrap();
    }
    let name = format!("haul_{}", &Uuid::new_v4().simple().to_string()[..12]);
    let player_id = db.register(&name, &Uuid::new_v4().to_string()).await.unwrap().player_id;
    let owned = db.get_gear(player_id).await.unwrap().len();
    let had = db.get_vault(player_id).await.unwrap().0;
    let haul = Haul {
        haul_id: Uuid::now_v7(),
        player_id,
        items: vec![("bog_iron".into(), 1), ("bog_iron".into(), 1)],
        chits: 30,
        gear: vec![ring()],
        alchemy_xp: 5,
    };
    let (a, b) = tokio::join!(db.bank_haul(&haul), db.bank_haul(&haul));
    a.and(b).unwrap();
    db.bank_haul(&haul).await.unwrap();

    let (chits, items) = db.get_vault(player_id).await.unwrap();
    assert_eq!(chits - had, 30);
    assert_eq!(items.iter().find(|(k, _)| k == "bog_iron").map(|(_, n)| *n), Some(2));
    assert_eq!(db.get_gear(player_id).await.unwrap().len(), owned + 1);
    let skills = db.get_skills(player_id).await.unwrap();
    assert_eq!(skills.iter().find(|(k, _)| k == "alchemy").map(|(_, xp)| *xp), Some(5));

    db.bank_haul(&Haul { haul_id: Uuid::now_v7(), gear: vec![], ..haul }).await.unwrap();
    assert_eq!(db.get_vault(player_id).await.unwrap().0 - had, 60, "the next run's haul was taken for the last");
}

#[tokio::test]
async fn a_haul_sent_twice_is_banked_once() {
    whole_and_once("memory://").await;
    if let Ok(url) = std::env::var("MELD_DATABASE_URL") {
        whole_and_once(&url).await;
    }
}
