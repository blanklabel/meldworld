//! Which pieces a hero can hold at once, in memory and, where `MELD_DATABASE_URL` names one, in
//! Postgres.

use meld_db::{Db, EquipResult, LootedGear};
use meld_proto::Insurance;
use uuid::Uuid;

fn piece(slot: &str, family: &str) -> LootedGear {
    LootedGear {
        gear_id: Uuid::now_v7(),
        name: format!("{slot} {family}"),
        slot: slot.into(),
        class_key: String::new(),
        insurance: Insurance::Insured,
        tier: 1,
        base_max_durability: 100,
        max_durability: 100,
        damage_modifiers: "{}".into(),
        affixes: "[]".into(),
        atk_bonus: 9,
        def_bonus: 0,
        spd_bonus: 0,
        family: family.into(),
        armor_weight: String::new(),
        unique_key: String::new(),
        set_key: String::new(),
    }
}

async fn hero(url: &str, kit: &[LootedGear]) -> (Db, Uuid) {
    let db = Db::connect(url, 8).await.unwrap();
    if url.starts_with("postgres") {
        db.migrate().await.unwrap();
    }
    let name = format!("hands_{}", &Uuid::new_v4().simple().to_string()[..12]);
    let id = db.register(&name, &Uuid::new_v4().to_string()).await.unwrap().player_id;
    db.set_hero_class(id, 0, "explorer").await.unwrap();
    db.insert_looted_gear(id, kit).await.unwrap();
    (db, id)
}

async fn worn(db: &Db, id: Uuid, slot: &str) -> Vec<Uuid> {
    let all = db.get_gear(id).await.unwrap();
    all.into_iter().filter(|g| g.slot == slot && g.equipped_hero_slot == Some(0)).map(|g| g.gear_id).collect()
}

async fn no_shield_is_handed_to_a_spearman(url: &str) {
    let spear = piece("main_hand", "spear");
    let (db, id) = hero(url, std::slice::from_ref(&spear)).await;
    for g in worn(&db, id, "off_hand").await {
        db.set_equipped(id, g, None).await.unwrap();
    }
    assert_eq!(db.set_equipped(id, spear.gear_id, Some(0)).await.unwrap(), EquipResult::Ok);
    let before = db.get_gear(id).await.unwrap().len();
    db.ensure_starter_gear(id, 1).await.unwrap();
    assert!(worn(&db, id, "off_hand").await.is_empty(), "a shield beside a two-handed spear");
    db.ensure_starter_gear(id, 1).await.unwrap();
    assert_eq!(db.get_gear(id).await.unwrap().len(), before, "it is given another one every time");
}

async fn two_weapons_at_once_leave_one_in_hand(url: &str) {
    let kit = [piece("main_hand", "sword"), piece("main_hand", "sword")];
    let (db, id) = hero(url, &kit).await;
    for _ in 0..30 {
        for g in worn(&db, id, "main_hand").await {
            db.set_equipped(id, g, None).await.unwrap();
        }
        let (a, b) = tokio::join!(
            db.set_equipped(id, kit[0].gear_id, Some(0)),
            db.set_equipped(id, kit[1].gear_id, Some(0))
        );
        a.unwrap();
        b.unwrap();
        assert_eq!(worn(&db, id, "main_hand").await.len(), 1);
    }
}

async fn the_starting_kit_is_what_a_new_account_wears(url: &str) {
    let classes = ["explorer", "resonant", "hunter", "shifter"].map(String::from);
    let (db, id) = hero(url, &[]).await;
    db.ensure_starter_gear(id, 4).await.unwrap();
    let new = db.equipped_gear_bonuses(id, 4, &classes).await.unwrap();
    for (mut theirs, mut kit) in new.into_iter().zip(meld_db::starting_bonuses(&classes)) {
        theirs.pieces.sort_by(|a, b| a.slot.cmp(&b.slot));
        kit.pieces.sort_by(|a, b| a.slot.cmp(&b.slot));
        kit.pieces.retain(|p| p.slot != "off_hand");
        theirs.pieces.retain(|p| p.slot != "off_hand");
        assert_eq!(theirs, kit);
    }
    let shown = meld_db::starting_kit(4);
    let ids: std::collections::HashSet<_> = shown.iter().map(|g| g.gear_id).collect();
    assert_eq!((shown.len(), ids.len()), (24, 24), "every piece is its own");
}

macro_rules! in_both {
    ($($name:ident)*) => {$(
        mod $name {
            #[tokio::test]
            async fn in_memory() {
                super::$name("memory://hands").await;
            }

            #[tokio::test]
            async fn in_postgres() {
                if let Ok(url) = std::env::var("MELD_DATABASE_URL") {
                    super::$name(&url).await;
                }
            }
        }
    )*};
}

in_both! { the_starting_kit_is_what_a_new_account_wears no_shield_is_handed_to_a_spearman two_weapons_at_once_leave_one_in_hand }
