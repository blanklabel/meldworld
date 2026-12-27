//! SOC-2: a guild's storage. The same story in memory and, where `MELD_DATABASE_URL` names one
//! (see `qa/scripts/local_pg.sh`), in Postgres.

use meld_db::guild_stores::{Held, Limits};
use meld_db::{Db, DbError, LootedGear};
use meld_proto::guilds::{Act, Goods, Joining, Ladder, Move, Rank, Share, Way};
use meld_proto::Insurance;
use uuid::Uuid;

fn share(rank: Rank) -> Option<Share> {
    match rank {
        Rank::Leader => None,
        Rank::Officer => Some(Share { chits: 100, items: 9 }),
        Rank::Member => Some(Share { chits: 30, items: 4 }),
        Rank::Recruit => Some(Share::default()),
    }
}

const LADDER: Ladder = Ladder { step: 100, top: 3, members: 2, members_per_level: 1, places: 3, places_per_level: 1 };
const LIMITS: Limits = Limits { ladder: LADDER, share: &share };

struct Story {
    db: Db,
    guild: Uuid,
    who: Vec<(Uuid, String)>,
}

const SEASON: i32 = 1;
const ANNA: usize = 0;
const BERT: usize = 1;
const CLEO: usize = 2;

fn why<T>(r: Result<T, DbError>) -> String {
    match r {
        Err(DbError::Refused(why)) => why,
        Err(e) => panic!("{e}"),
        Ok(_) => panic!("it was allowed"),
    }
}

fn chits(amount: i64) -> Goods {
    Goods::Chits { amount }
}

fn wood(amount: i32) -> Goods {
    Goods::Item { kind: "wood".into(), amount }
}

fn piece(name: &str, tier: i32, class_key: &str, insurance: Insurance) -> LootedGear {
    LootedGear {
        gear_id: Uuid::now_v7(),
        name: name.into(),
        slot: "main_hand".into(),
        class_key: class_key.into(),
        insurance,
        tier,
        base_max_durability: 100,
        max_durability: 80,
        damage_modifiers: "{}".into(),
        affixes: "[]".into(),
        atk_bonus: 9,
        def_bonus: 0,
        spd_bonus: 0,
        family: String::new(),
        armor_weight: String::new(),
        unique_key: String::new(),
        set_key: String::new(),
    }
}

impl Story {
    /// Anna leads, Bert is a recruit and Cleo is in nothing. Each has 200 chits and 20 wood.
    async fn of(url: &str) -> Story {
        let db = Db::connect(url, 4).await.unwrap();
        static READY: tokio::sync::OnceCell<()> = tokio::sync::OnceCell::const_new();
        if url.starts_with("postgres") {
            READY.get_or_init(|| async { Db::connect(url, 1).await.unwrap().migrate().await.unwrap() }).await;
        }
        let unlike = Uuid::new_v4().simple().to_string();
        let mut who = Vec::new();
        for n in ["anna", "bert", "cleo"] {
            let name = format!("{n}_{}", &unlike[..8]);
            let id = db.register(&name, &Uuid::new_v4().to_string()).await.unwrap().player_id;
            db.bank_extraction(id, &[("wood".into(), 20)], 200).await.unwrap();
            who.push((id, name));
        }
        let by = (who[ANNA].0, who[ANNA].1.as_str());
        let guild = db.found_guild(by, &format!("Ash {}", &unlike[..12]), &unlike[..5], 0).await.unwrap().id;
        let s = Story { db, guild, who };
        s.act(ANNA, Act::Joining { how: Joining::Open }).await;
        s.act(BERT, Act::Join).await;
        s
    }

    async fn act(&self, who: usize, act: Act) {
        self.db.act_on_guild((self.who[who].0, &self.who[who].1), self.guild, &act, &LADDER).await.unwrap();
    }

    async fn rank(&self, who: usize, rank: Rank) {
        self.act(ANNA, Act::SetRank { username: self.who[who].1.clone(), rank }).await;
    }

    async fn moves(&self, who: usize, way: Way, goods: Goods) -> Result<(), DbError> {
        self.db.move_goods((self.who[who].0, &self.who[who].1), self.guild, &Move { way, goods }, &LIMITS).await
    }

    async fn held(&self) -> Held {
        self.db.guild_stores(self.who[ANNA].0, self.guild, &LIMITS).await.unwrap()
    }

    /// Chits and wood in somebody's own Vault.
    async fn own(&self, who: usize) -> (i64, i32) {
        let (chits, items) = self.db.get_vault(self.who[who].0).await.unwrap();
        (chits, items.iter().find(|(k, _)| k == "wood").map_or(0, |(_, n)| *n))
    }

    async fn everything(&self) -> (i64, i32) {
        let h = self.held().await;
        let mut sum = (h.chits, h.items.iter().map(|(_, n)| *n).sum());
        for w in [ANNA, BERT, CLEO] {
            let (c, n) = self.own(w).await;
            sum = (sum.0 + c, sum.1 + n);
        }
        sum
    }
}

macro_rules! in_both {
    ($($name:ident)*) => {$(
        mod $name {
            #[tokio::test]
            async fn in_memory() {
                super::$name(super::Story::of("memory://stores").await).await;
            }

            #[tokio::test]
            async fn in_postgres() {
                if let Ok(url) = std::env::var("MELD_DATABASE_URL") {
                    super::$name(super::Story::of(&url).await).await;
                }
            }
        }
    )*};
}

in_both! {
    what_goes_in_comes_out_and_nothing_is_made
    a_rank_takes_its_share_of_a_day_and_no_more
    gear_changes_hands_whole
    some_gear_stays_with_its_owner
    storage_is_only_so_big
    what_members_earn_makes_room
    a_season_ranks_what_was_earned_in_it
    a_guild_that_holds_something_cannot_end
    the_ledger_reads_back_in_pages
    two_hands_cannot_take_the_same_thing
}

async fn what_goes_in_comes_out_and_nothing_is_made(s: Story) {
    let all = s.everything().await;
    s.moves(BERT, Way::Put, chits(150)).await.unwrap();
    s.moves(BERT, Way::Put, wood(20)).await.unwrap();
    assert_eq!(s.own(BERT).await, (50, 0));
    let h = s.held().await;
    assert_eq!((h.chits, h.items, h.left), (150, vec![("wood".to_string(), 20)], None));
    s.moves(ANNA, Way::Take, chits(150)).await.unwrap();
    s.moves(ANNA, Way::Take, wood(5)).await.unwrap();
    assert_eq!(s.own(ANNA).await, (350, 25));
    assert_eq!(s.everything().await, all);

    assert!(why(s.moves(BERT, Way::Put, chits(51)).await).contains("not got"));
    assert!(why(s.moves(BERT, Way::Put, wood(1)).await).contains("not got"));
    assert!(why(s.moves(ANNA, Way::Take, wood(16)).await).contains("not that much"));
    assert!(why(s.moves(ANNA, Way::Take, chits(1)).await).contains("not that much"));
    for n in [0, -5] {
        assert!(why(s.moves(ANNA, Way::Take, chits(n)).await).contains("how many"));
        assert!(why(s.moves(ANNA, Way::Put, wood(n as i32)).await).contains("how many"));
    }
    assert!(why(s.moves(CLEO, Way::Put, chits(1)).await).contains("not in that guild"));
    assert!(why(s.db.guild_stores(s.who[CLEO].0, s.guild, &LIMITS).await).contains("not in that guild"));
    assert!(why(s.db.guild_ledger(s.who[CLEO].0, s.guild, None).await).contains("not in that guild"));
    assert_eq!(s.everything().await, all);
}

async fn a_rank_takes_its_share_of_a_day_and_no_more(s: Story) {
    s.moves(ANNA, Way::Put, chits(200)).await.unwrap();
    s.moves(ANNA, Way::Put, wood(20)).await.unwrap();
    assert!(why(s.moves(BERT, Way::Take, chits(1)).await).contains("rank can't"));
    s.rank(BERT, Rank::Member).await;
    s.moves(BERT, Way::Take, chits(20)).await.unwrap();
    assert!(why(s.moves(BERT, Way::Take, chits(11)).await).contains("10 more chits"));
    s.moves(BERT, Way::Take, wood(4)).await.unwrap();
    assert!(why(s.moves(BERT, Way::Take, wood(1)).await).contains("0 more things"));

    let left = |s: &Story| {
        let (db, me, guild) = (s.db.clone(), s.who[BERT].0, s.guild);
        async move { db.guild_stores(me, guild, &LIMITS).await.unwrap().left.unwrap() }
    };
    assert_eq!(left(&s).await, Share { chits: 10, items: 0 });
    s.moves(BERT, Way::Put, chits(20)).await.unwrap();
    assert_eq!(left(&s).await.chits, 10, "putting something back bought a second share");
    s.act(BERT, Act::Leave).await;
    s.act(BERT, Act::Join).await;
    s.rank(BERT, Rank::Member).await;
    assert_eq!(left(&s).await.chits, 10, "leaving and coming back started the day again");
}

async fn gear_changes_hands_whole(s: Story) {
    let blade = piece("Warden's Edge", 7, "hunter", Insurance::Insured);
    s.db.insert_looted_gear(s.who[BERT].0, std::slice::from_ref(&blade)).await.unwrap();
    let id = || Goods::Gear { id: blade.gear_id.to_string() };
    assert!(why(s.moves(ANNA, Way::Put, id()).await).contains("not there"), "gave away somebody else's");
    s.moves(BERT, Way::Put, id()).await.unwrap();
    assert!(s.db.get_gear_by_id(s.who[BERT].0, blade.gear_id).await.unwrap().is_none());
    let held = s.held().await.gear;
    assert_eq!((held.len(), held[0].tier, held[0].max_durability), (1, 7, 80));
    s.moves(ANNA, Way::Take, id()).await.unwrap();
    let got = s.db.get_gear_by_id(s.who[ANNA].0, blade.gear_id).await.unwrap().unwrap();
    assert_eq!((got.name.as_str(), got.class_key.as_str(), got.equipped_hero_slot), ("Warden's Edge", "hunter", None));
    assert!(why(s.moves(ANNA, Way::Take, id()).await).contains("not there"));
    assert!(why(s.moves(ANNA, Way::Take, Goods::Gear { id: "no".into() }).await).contains("no such"));
}

async fn some_gear_stays_with_its_owner(s: Story) {
    let me = s.who[ANNA].0;
    let gives = |id: Uuid| s.moves(ANNA, Way::Put, Goods::Gear { id: id.to_string() });
    let worn = s.db.get_gear(me).await.unwrap().into_iter().find(|g| g.equipped_hero_slot.is_some()).unwrap().gear_id;
    assert!(why(gives(worn).await).contains("wearing"));
    s.db.set_equipped(me, worn, None).await.unwrap();
    assert!(why(gives(worn).await).contains("Starting gear"));
    let brief = piece("Mayfly", 5, "hunter", Insurance::Ephemeral);
    s.db.insert_looted_gear(me, std::slice::from_ref(&brief)).await.unwrap();
    assert!(why(gives(brief.gear_id).await).contains("not last"));
    assert!(s.held().await.gear.is_empty());
}

async fn storage_is_only_so_big(s: Story) {
    let me = s.who[ANNA].0;
    let kinds: Vec<(String, i32)> = ["ash", "birch", "clay"].iter().map(|k| (k.to_string(), 2)).collect();
    s.db.bank_extraction(me, &kinds, 0).await.unwrap();
    let blade = piece("Edge", 3, "hunter", Insurance::Insured);
    s.db.insert_looted_gear(me, std::slice::from_ref(&blade)).await.unwrap();
    for (kind, _) in &kinds {
        s.moves(ANNA, Way::Put, Goods::Item { kind: kind.clone(), amount: 1 }).await.unwrap();
    }
    assert!(why(s.moves(ANNA, Way::Put, wood(1)).await).contains("full"));
    assert!(why(s.moves(ANNA, Way::Put, Goods::Gear { id: blade.gear_id.to_string() }).await).contains("full"));
    assert_eq!(s.own(ANNA).await.1, 20, "what did not fit was lost");
    s.moves(ANNA, Way::Put, Goods::Item { kind: "ash".into(), amount: 1 }).await.unwrap();
    s.moves(ANNA, Way::Put, chits(5)).await.unwrap();
    s.moves(ANNA, Way::Take, Goods::Item { kind: "clay".into(), amount: 1 }).await.unwrap();
    s.moves(ANNA, Way::Put, wood(1)).await.unwrap();
}

async fn a_guild_that_holds_something_cannot_end(s: Story) {
    let end = || s.db.act_on_guild((s.who[ANNA].0, &s.who[ANNA].1), s.guild, &Act::Disband, &LADDER);
    for goods in [chits(1), wood(1)] {
        s.moves(ANNA, Way::Put, goods.clone()).await.unwrap();
        assert!(why(end().await).contains("Empty"));
        s.moves(ANNA, Way::Take, goods).await.unwrap();
    }
    assert!(end().await.unwrap().guild.is_none());
    assert!(why(s.moves(ANNA, Way::Put, chits(1)).await).contains("no more"));
}

async fn what_members_earn_makes_room(s: Story) {
    let join = || s.db.act_on_guild((s.who[CLEO].0, &s.who[CLEO].1), s.guild, &Act::Join, &LADDER);
    assert!(why(join().await).contains("full"));
    assert_eq!(s.held().await.places, 3);
    assert!(!s.db.earn_renown(s.who[CLEO].0, SEASON, 500).await.unwrap(), "earned for a guild they are not in");

    let (a, b) = tokio::join!(s.db.earn_renown(s.who[ANNA].0, SEASON, 60), s.db.earn_renown(s.who[BERT].0, SEASON, 40));
    assert!(a.unwrap() && b.unwrap());
    let earned = |g: &meld_db::guilds::Guild| g.members.iter().map(|m| m.renown).collect::<Vec<_>>();
    let g = s.db.guild(s.guild).await.unwrap().unwrap();
    assert_eq!((g.renown, earned(&g)), (100, vec![60, 40]));
    assert_eq!(s.held().await.places, 4);
    let all = s.db.list_guilds(&LADDER).await.unwrap();
    let ours = all.iter().find(|l| l.id == s.guild.to_string()).unwrap();
    assert_eq!((ours.level, ours.max_members), (2, 3));

    join().await.unwrap();
    s.act(BERT, Act::Leave).await;
    s.act(BERT, Act::Join).await;
    let g = s.db.guild(s.guild).await.unwrap().unwrap();
    assert_eq!(g.renown, 100, "what a member earned stays when they go");
    assert_eq!(earned(&g), [60, 0, 0]);
}

async fn a_season_ranks_what_was_earned_in_it(s: Story) {
    // A season nobody else has, since the Postgres one is shared.
    let season = (s.guild.as_u128() % 1_000_000_000) as i32 + 1_000;
    let (anna, bert, cleo) = (s.who[ANNA].0, s.who[BERT].0, s.who[CLEO].0);
    let tag: String = s.guild.simple().to_string().chars().rev().take(5).collect();
    let theirs = s.db.found_guild((cleo, &s.who[CLEO].1), &format!("Tide {tag}"), &tag, 0).await.unwrap().id;
    let board = |season, limit, who| {
        let db = s.db.clone();
        async move {
            let b = db.guild_board(season, limit, who, &LADDER).await.unwrap();
            let short = |s: &meld_proto::guilds::Standing| (s.rank, s.renown, s.guild.id.parse::<Uuid>().unwrap());
            (b.entries.iter().map(short).collect::<Vec<_>>(), b.yours.as_ref().map(short))
        }
    };
    assert_eq!(board(season, 10, Some(anna)).await, (vec![], None));

    s.db.earn_renown(anna, season - 1, 900).await.unwrap();
    s.db.earn_renown(cleo, season, 50).await.unwrap();
    s.db.earn_renown(anna, season, 20).await.unwrap();
    s.db.earn_renown(bert, season, 20).await.unwrap();
    let (first, second) = ((1, 50, theirs), (2, 40, s.guild));
    assert_eq!(board(season, 10, Some(cleo)).await, (vec![first, second], Some(first)));
    assert_eq!(board(season, 1, Some(bert)).await, (vec![first], Some(second)), "a guild off the page still stands somewhere");
    assert_eq!(board(season, 10, None).await.1, None);

    s.db.earn_renown(bert, season, 10).await.unwrap();
    assert_eq!(board(season, 1, None).await.0, [first], "whoever got there first is ahead on a tie");
    s.db.act_on_guild((cleo, &s.who[CLEO].1), theirs, &Act::Disband, &LADDER).await.unwrap();
    assert_eq!(board(season, 10, None).await.0, [(1, 50, s.guild)]);
}

async fn the_ledger_reads_back_in_pages(s: Story) {
    for n in 1..=60 {
        s.moves(ANNA, Way::Put, chits(n % 2 + 1)).await.unwrap();
    }
    s.moves(ANNA, Way::Take, wood(1)).await.unwrap_err();
    s.moves(BERT, Way::Put, wood(3)).await.unwrap();
    let read = |before| s.db.guild_ledger(s.who[BERT].0, s.guild, before);
    let first = read(None).await.unwrap();
    assert_eq!((first.len(), first[0].kind.as_str(), first[0].amount, first[0].chits_after), (50, "wood", 3, 90));
    assert_eq!((&first[0].who, first[1].chits_after), (&s.who[BERT].1, 90));
    let rest = read(Some(first[49].id.parse().unwrap())).await.unwrap();
    assert_eq!(rest.len(), 11);
    assert_eq!(rest[10].chits_after, 2);
}

async fn two_hands_cannot_take_the_same_thing(s: Story) {
    s.moves(ANNA, Way::Put, chits(100)).await.unwrap();
    s.rank(BERT, Rank::Member).await;
    let mut went = 0;
    let mut set = tokio::task::JoinSet::new();
    for _ in 0..8 {
        let (db, me, guild) = (s.db.clone(), s.who[BERT].clone(), s.guild);
        set.spawn(async move { db.move_goods((me.0, &me.1), guild, &Move { way: Way::Take, goods: chits(20) }, &LIMITS).await });
    }
    while let Some(r) = set.join_next().await {
        went += usize::from(r.unwrap().is_ok());
    }
    assert_eq!((went, s.held().await.chits), (1, 80));
}
