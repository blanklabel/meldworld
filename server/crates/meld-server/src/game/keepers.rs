//! The people who work a delve's shop floors, and what each of them sells (DG-142).

use super::*;
use meld_proto::keepers::{eye_of, whose_eye, Keeper};

/// Insured gear a hero wears that has worn down, as of the last read of the Vault.
#[derive(Clone, Debug)]
pub(super) struct WornPiece {
    pub(super) gear: LootGear,
    pub(super) hero: usize,
}

impl WornPiece {
    fn missing(&self) -> i32 {
        self.gear.base_max_durability - self.gear.max_durability
    }
}

/// A bounty taken for one floor.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Job {
    pub(super) what: Task,
    /// The floor's number, from 1.
    pub(super) floor: usize,
    pub(super) want: u32,
    pub(super) got: u32,
    pub(super) pay: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Task {
    Elites,
    Packs,
    NobodyFalls,
}

impl Task {
    const ALL: [Task; 3] = [Task::Elites, Task::Packs, Task::NobodyFalls];

    fn key(self) -> &'static str {
        match self {
            Task::Elites => "job:elites",
            Task::Packs => "job:packs",
            Task::NobodyFalls => "job:nobody_falls",
        }
    }

    fn name(self, want: u32) -> String {
        match (self, want) {
            (Task::Elites, 1) => "Fell the elite".into(),
            (Task::Elites, n) => format!("Fell {n} elites"),
            (Task::Packs, n) => format!("Beat {n} packs"),
            (Task::NobodyFalls, _) => "Nobody falls".into(),
        }
    }
}

/// What a player has pulled from the Meld this dive (DG-146).
#[derive(Clone, Debug, Default)]
pub(super) struct Pulls {
    made: u32,
    /// Pulls since the last epic or better.
    dry: u32,
    vendor: String,
    /// What came out at `vendor`, the newest first.
    got: Vec<LootGear>,
}

impl Pulls {
    fn luck(&self, b: &Balance) -> f64 {
        1.0 + b.delve_keepers.trader_luck_per_pull * f64::from(self.dry)
    }
}

enum Ware {
    Rest,
    Raise(usize),
    Supplies,
    Piece(usize),
    /// Each piece and the points it gets back.
    Mend(Vec<(String, i32)>),
    Edge { hero: usize, atk: i32 },
    Bounty(Job),
    Pull(i32),
    SellPiece(String),
    SellStock(String),
}

fn row(kind: impl Into<String>, verb: &str, price: i64) -> wr::ShopRow {
    wr::ShopRow { item_kind: kind.into(), verb: verb.into(), price, ..Default::default() }
}

/// Whether whoever keeps `vendor` is there this run. Only the red trader comes and goes.
pub(super) fn is_in(d: &DungeonInstance, balance: &Balance, vendor: &str) -> bool {
    match d.def().objects.get(vendor) {
        Some(ObjectKind::Vendor(Keeper::Trader)) => {
            let roll = (d.chest_seed(vendor, "") % 10_000) as f64 / 10_000.0;
            roll < balance.delve_keepers.trader_chance
        }
        Some(ObjectKind::Vendor(_)) => true,
        _ => false,
    }
}

/// What an elite of `kind` leaves (DG-144).
pub(super) fn eye(kind: &str, quantity: i32) -> ItemStack {
    ItemStack { item_id: new_id(), item_kind: eye_of(kind), quantity, insurance: None }
}

/// What the Broker would give for `g`, before anybody haggles.
fn sells_for(b: &Balance, g: &LootGear) -> i64 {
    let left = f64::from(g.max_durability) / f64::from(g.base_max_durability.max(1));
    let worth = b.gear_sale.worth(g.atk_bonus + g.def_bonus + g.spd_bonus, g.affixes.len());
    b.gear_sale.price(worth, left, &b.material, 1)
}

fn is_eye(kind: &str) -> bool {
    whose_eye(kind).is_some()
}

fn carried(r: &meld_run::PlayerRun, what: impl Fn(&str) -> bool) -> i32 {
    r.backpack.iter().filter(|s| what(&s.item_kind)).map(|s| s.quantity).sum()
}

fn run_chits(run: &InstanceRun, pid: &str) -> i64 {
    run.runs.iter().find(|r| r.player_id == pid).map_or(0, |r| r.chits)
}

fn take(r: &mut meld_run::PlayerRun, what: impl Fn(&str) -> bool, mut n: i32) -> Vec<wr::BackpackChange> {
    let mut changes = Vec::new();
    for s in r.backpack.iter_mut().filter(|s| what(&s.item_kind)) {
        let from = s.quantity.min(n);
        if from > 0 {
            s.quantity -= from;
            n -= from;
            let item = ItemStack { quantity: from, ..s.clone() };
            changes.push(wr::BackpackChange { item, delta: "removed".into(), cause: "shop".into() });
        }
    }
    r.backpack.retain(|s| s.quantity > 0);
    changes
}

impl WorldActor {
    pub(super) fn dungeon_shop(&mut self, pid: &str, req: wr::Shop, seq: u32) -> Vec<Outgoing> {
        let refuse = |why: &str| vec![error(pid, ErrorCode::InvalidState, why, Some(seq))];
        let vendor = req.entity_id.strip_prefix("dvendor-").unwrap_or(&req.entity_id).to_string();
        let radius = self.balance.world.interaction_radius_tiles;
        let Some((key, _)) = self.dungeon_of(pid) else { return refuse("Not in a dungeon.") };
        if self.battle_of_player(pid).is_some() {
            return refuse("Resolve the battle first.");
        }
        let Some(d) = self.dungeons.get(&key) else { return refuse("Not in a dungeon.") };
        let at = d.def().placements.iter().find(|p| p.id == vendor && is_in(d, &self.balance, &vendor));
        let near = |p: &meld_dungeon_content::Placement| {
            d.occupant(pid).is_some_and(|o| {
                o.floor == p.floor && o.pos.distance_to(&meld_dungeon_run::cell_center(p.x, p.y)) <= radius
            })
        };
        let (Some(p), Some(ObjectKind::Vendor(keeper))) = (at.filter(|p| near(p)), d.def().objects.get(&vendor)) else {
            return vec![error(pid, ErrorCode::OutOfRange, "No vendor in reach.", Some(seq))];
        };
        let (keeper, floor) = (*keeper, p.floor);
        if keeper == Keeper::Vault {
            let want = req.item_kind.map(|kind| (kind, req.quantity));
            self.at_the_vault.push(AtTheVault { pid: pid.to_string(), entity_id: req.entity_id, want, seq });
            return Vec::new();
        }
        let mut wares = self.wares(pid, d, keeper, &vendor, floor);
        let (mut out, mut pulled, mut slept) = (Vec::new(), None, false);
        if let Some(kind) = req.item_kind {
            let Some(i) = wares.iter().position(|(r, _)| r.item_kind == kind) else {
                return vec![error(pid, ErrorCode::NotFound, "Not for sale here.", Some(seq))];
            };
            let (row, ware) = &wares[i];
            let most = if matches!(ware, Ware::Supplies) { 99 } else { 1 };
            if !(1..=most).contains(&req.quantity) {
                return vec![error(pid, ErrorCode::ValidationError, "Buy between 1 and 99.", Some(seq))];
            }
            if !row.blocked.is_empty() {
                return refuse(&row.blocked);
            }
            let (cost, trophies) = (row.price * i64::from(req.quantity), row.trophies);
            if let Ware::Pull(n) = ware {
                pulled = self.pull(pid, d, &vendor, floor, *n);
                if pulled.is_none() {
                    return refuse("The Meld has nothing for you.");
                }
            }
            let Some(r) = self.run.run_mut(pid) else { return refuse("Not in a run.") };
            if r.chits < cost {
                return refuse("Not enough chits.");
            }
            if carried(r, is_eye) < trophies {
                return refuse("Not enough eyes of elites.");
            }
            r.chits -= cost;
            let mut bought = wr::BackpackUpdate { changes: take(r, is_eye, trophies), chits_delta: -cost, gear_added: Vec::new() };
            let mut after = Vec::new();
            let (row, ware) = wares.swap_remove(i);
            match ware {
                Ware::Supplies => {
                    let item = ItemStack { item_id: new_id(), item_kind: kind, quantity: req.quantity, insurance: None };
                    r.backpack.push(item.clone());
                    bought.changes.push(wr::BackpackChange { item, delta: "added".into(), cause: "shop".into() });
                }
                Ware::Piece(n) => {
                    let piece = *row.gear.expect("a piece on a row of gear");
                    r.looted_gear.push(piece.clone());
                    bought.gear_added.push(piece);
                    after.push(out_msg(pid, &wr::RunGear { gear: r.looted_gear.clone() }));
                    self.mark_sold(key, &vendor, pid, n);
                }
                Ware::Rest => {
                    slept = true;
                    after.push(self.rest_party(pid));
                }
                Ware::Raise(hero) => after.push(self.raise_hero(pid, hero)),
                Ware::Mend(pieces) => {
                    for (gear_id, points) in pieces {
                        if let Some(worn) = self.worn_down.get_mut(pid) {
                            worn.retain(|w| w.gear.gear_id != gear_id);
                        }
                        let _ = self.db_writes.send(DbWrite::MendGear(pid.to_string(), gear_id, points));
                    }
                }
                Ware::Edge { hero, atk } => {
                    let edges = self.edges.entry(pid.to_string()).or_default();
                    if edges.len() <= hero {
                        edges.resize(hero + 1, Edge::default());
                    }
                    edges[hero].atk += atk;
                    self.mark_sold(key, &vendor, pid, hero);
                }
                Ware::Pull(n) => {
                    let pulls = pulled.take().unwrap_or_default();
                    let new = pulls.got.iter().take(n as usize).cloned();
                    bought.gear_added.extend(new);
                    r.looted_gear.extend(bought.gear_added.clone());
                    after.push(out_msg(pid, &wr::RunGear { gear: r.looted_gear.clone() }));
                    self.pulls.insert(pid.to_string(), pulls);
                }
                Ware::SellPiece(gear_id) => {
                    r.looted_gear.retain(|g| g.gear_id != gear_id);
                    r.chits += row.pays;
                    bought.chits_delta = row.pays;
                    after.push(out_msg(pid, &wr::RunGear { gear: r.looted_gear.clone() }));
                }
                Ware::SellStock(material) => {
                    bought.changes = take(r, |k| k == material, row.count);
                    r.chits += row.pays;
                    bought.chits_delta = row.pays;
                }
                Ware::Bounty(job) => {
                    self.floor_jobs.insert(pid.to_string(), job);
                }
            }
            out.push(out_msg(pid, &bought));
            out.extend(after);
            wares = self.dungeons.get(&key).map(|d| self.wares(pid, d, keeper, &vendor, floor)).unwrap_or_default();
        }
        let (chits, trophies) =
            self.run.runs.iter().find(|r| r.player_id == pid).map_or((0, 0), |r| (r.chits, carried(r, is_eye)));
        let mut rows: Vec<_> = wares.into_iter().map(|(r, _)| r).collect();
        let mut luck = 0;
        if keeper == Keeper::Trader {
            let pulls = self.pulls.get(pid).cloned().unwrap_or_default();
            luck = ((pulls.luck(&self.balance) - 1.0) * 100.0).round() as i32;
            rows.extend(pulls.got.into_iter().filter(|_| pulls.vendor == vendor).map(|g| {
                let mut r = row(format!("pulled:{}", g.gear_id), "", 0);
                r.gear = Some(Box::new(g));
                r.blocked = "It is yours. Put it on from the menu.".into();
                r
            }));
        }
        out.push(out_msg(pid, &wr::ShopStock { entity_id: req.entity_id, keeper: keeper.wire().into(), rows, chits, trophies, luck, slept }));
        out
    }

    fn mark_sold(&mut self, key: u64, vendor: &str, pid: &str, n: usize) {
        if let Some(d) = self.dungeons.get_mut(&key) {
            d.sell(vendor, pid, n);
        }
    }

    fn wares(&self, pid: &str, d: &DungeonInstance, keeper: Keeper, vendor: &str, floor: usize) -> Vec<(wr::ShopRow, Ware)> {
        let (b, w, k) = (&self.balance, &self.balance.worldgen, &self.balance.delve_keepers);
        let deepest = d.def().grids[..floor].iter().rev().find_map(|g| g.levels).map_or(1, |[_, hi]| hi);
        let a_level = |chits: f64| (chits * f64::from(deepest)).round().max(1.0) as i64;
        let markup = 1.0 + w.delve_shop_markup_per_depth * d.depth_of_shop(floor) as f64;
        let hp = self.hero_hp.get(pid).cloned().unwrap_or_default();
        let party = self.party_views(pid);
        let keys = party_keys(&self.party_classes, pid);
        let above = d.distance_for_level(deepest);
        match keeper {
            Keeper::Innkeeper => {
                let mut rest = row(wr::INN_REST, "Rest", a_level(w.delve_inn_chits_per_level));
                rest.about = "Everybody standing is back to full health, and whatever ails them is gone.".into();
                let well = party.iter().zip(&hp).all(|(v, h)| *h <= 0 || *h >= v.max_hp)
                    && self.hero_afflictions.get(pid).is_none_or(|a| a.iter().all(Vec::is_empty));
                if well {
                    rest.blocked = "Nobody standing needs it.".into();
                }
                let fallen = party.iter().enumerate().filter(|(i, _)| hp.get(*i).is_some_and(|h| *h <= 0));
                let raise = fallen.map(|(i, v)| {
                    let mut r = row(format!("raise:{i}"), "Raise", a_level(k.raise_chits_per_level));
                    r.name = format!("Raise {}", v.name);
                    r.icon = "waking_salt".into();
                    r.whose = keys.get(i).copied().unwrap_or_default().to_string();
                    r.about = format!("{} is back on their feet, at full health.", v.name);
                    (r, Ware::Raise(i))
                });
                std::iter::once((rest, Ware::Rest)).chain(raise).collect()
            }
            Keeper::Apothecary => w
                .delve_shop_stock
                .iter()
                .filter_map(|kind| {
                    let price = (b.consumable.price(kind)? as f64 * markup).round() as i64;
                    Some((row(kind.clone(), "Buy", price), Ware::Supplies))
                })
                .collect(),
            Keeper::Shopkeeper => {
                let gear = meld_world::shopkeepers_gear(b, above, d.chest_seed(vendor, pid), &keys);
                let gear = gear.iter().enumerate().filter(|(n, _)| !d.is_sold(vendor, pid, *n));
                gear.map(|(n, g)| {
                    let worth = b.gear_rarity.mult(&g.rarity);
                    let mut r = row(format!("gear:{n}"), "Buy", a_level(w.delve_shop_gear_chits_per_level * worth));
                    r.gear = Some(Box::new(loot_gear(g)));
                    (r, Ware::Piece(n))
                })
                .chain(self.for_the_shopkeeper(pid))
                .collect()
            }
            Keeper::Trader => [(1, "pull"), (k.trader_handful, "pull_handful")]
                .into_iter()
                .map(|(n, key)| {
                    let mut r = row(key, "Pull", 0);
                    r.name = if n == 1 { "Pull from the Meld".into() } else { format!("Pull {n} at once") };
                    r.icon = "red_draw".into();
                    r.about = "Something red comes out, always for one of your heroes. The Meld takes it back when \
                               you see the city, however you get there, or when whoever wears it falls."
                        .into();
                    (r.count, r.trophies) = (n, k.trader_eyes * n);
                    (r, Ware::Pull(n))
                })
                .collect(),
            Keeper::Smith => {
                let worn = self.worn_down.get(pid).map_or(&[][..], Vec::as_slice);
                let class_of = |hero: usize| keys.get(hero).copied().unwrap_or_default().to_string();
                let mend: Vec<_> = worn
                    .iter()
                    .map(|w| {
                        let price = (b.forge.repair_chit_cost_per_point as f64 * f64::from(w.missing()) * markup).round() as i64;
                        let mut r = row(format!("mend:{}", w.gear.gear_id), "Mend", price.max(1));
                        let name = party.get(w.hero).map_or("A hero", |v| v.name.as_str());
                        r.name = format!("Mend {}", w.gear.name);
                        r.about = format!("{name} is wearing it. It gets back all {} of the durability it has lost.", w.missing());
                        (r.whose, r.gear) = (class_of(w.hero), Some(Box::new(w.gear.clone())));
                        (r, Ware::Mend(vec![(w.gear.gear_id.clone(), w.missing())]))
                    })
                    .collect();
                let all = (mend.len() > 1).then(|| {
                    let mut left = run_chits(&self.run, pid);
                    let mut now: Vec<usize> = (0..mend.len()).collect();
                    now.sort_by_key(|&i| std::cmp::Reverse(worn[i].missing()));
                    now.retain(|&i| {
                        let can = mend[i].0.price <= left;
                        left -= if can { mend[i].0.price } else { 0 };
                        can
                    });
                    let every = now.is_empty() || now.len() == mend.len();
                    if now.is_empty() {
                        now = (0..mend.len()).collect();
                    }
                    let price = |of: &[usize]| of.iter().map(|&i| mend[i].0.price).sum::<i64>();
                    let whole = price(&(0..mend.len()).collect::<Vec<_>>());
                    let mut r = row("mend:all", if every { "Mend all" } else { "Mend these" }, price(&now));
                    r.name = "Mend everything worn".into();
                    r.icon = "hammer".into();
                    r.about = format!("The {} worn pieces: {whole} chits for all of them.", mend.len());
                    if !every {
                        r.about += &format!(" What you have mends {} of them, the worst first.", now.len());
                    }
                    (r, Ware::Mend(now.iter().map(|&i| (worn[i].gear.gear_id.clone(), worn[i].missing())).collect()))
                });
                let atk = (k.edge_attack_per_level * f64::from(deepest)).round().max(1.0) as i32;
                let edge = party.iter().enumerate().map(|(hero, v)| {
                    let mut r = row(format!("edge:{hero}"), "Sharpen", a_level(k.edge_chits_per_level));
                    r.name = format!("Sharpen for {}", v.name);
                    let held = self.gear_bonuses.get(pid).and_then(|g| g.get(hero)).and_then(|g| g.main_hand.clone());
                    r.icon = held.unwrap_or_else(|| "main_hand".into());
                    r.whose = class_of(hero);
                    r.about = format!("{} has {atk} more attack until this dive is over.", v.name);
                    if d.is_sold(vendor, pid, hero) {
                        r.blocked = "As sharp as it gets here.".into();
                    }
                    (r, Ware::Edge { hero, atk })
                });
                all.into_iter().chain(mend).chain(edge).collect()
            }
            Keeper::Bounties => self.jobs_on_offer(pid, d, floor).into_iter().map(|(r, job)| (r, Ware::Bounty(job))).collect(),
            Keeper::Vault => Vec::new(),
        }
    }

    /// What `pid` found that the shopkeeper would buy (DG-143), at the Broker's prices before
    /// anybody haggles.
    fn for_the_shopkeeper(&self, pid: &str) -> Vec<(wr::ShopRow, Ware)> {
        let material = &self.balance.material;
        let Some(run) = self.run.runs.iter().find(|r| r.player_id == pid) else { return Vec::new() };
        let brought = self.brought.get(pid).map_or(&[][..], Vec::as_slice);
        let gear = run.looted_gear.iter().filter(|g| g.equipped_hero_slot.is_none()).map(|g| {
            let mut r = row(format!("sell:{}", g.gear_id), "Sell", 0);
            r.pays = sells_for(&self.balance, g);
            r.gear = Some(Box::new(g.clone()));
            (r, Ware::SellPiece(g.gear_id.clone()))
        });
        let stock = meld_proto::materials::MATERIALS.iter().filter_map(|m| {
            let banked = brought.iter().filter(|(k, _)| k == m.key).map(|(_, n)| n).sum::<i32>();
            let count = carried(run, |k| k == m.key) - banked;
            let mut r = row(format!("sell:{}", m.key), "Sell", 0);
            (r.name, r.icon, r.about) = (m.name.into(), m.key.into(), format!("{} Sells all {count}.", m.description));
            (r.count, r.pays) = (count, material.sale_price(m.tier, m.class.wire(), 1) * i64::from(count));
            (count > 0).then_some((r, Ware::SellStock(m.key.into())))
        });
        gear.chain(stock).collect()
    }

    /// `n` more pulls for `pid`, and what they have pulled after them. Every pull with nothing
    /// better than a rare makes the next one luckier, here and at the next trader.
    fn pull(&self, pid: &str, d: &DungeonInstance, vendor: &str, floor: usize, n: i32) -> Option<Pulls> {
        let deepest = d.def().grids[..floor].iter().rev().find_map(|g| g.levels).map_or(1, |[_, hi]| hi);
        let (distance, keys) = (d.distance_for_level(deepest), party_keys(&self.party_classes, pid));
        let mut p = self.pulls.get(pid).cloned().unwrap_or_default();
        if p.vendor != vendor {
            p.got.clear();
            p.vendor = vendor.to_string();
        }
        for _ in 0..n {
            let seed = d.chest_seed(vendor, &format!("{pid}:{}", p.made));
            let piece = meld_world::traders_pull(&self.balance, distance, seed, p.luck(&self.balance), &keys)?;
            p.made += 1;
            p.dry = if matches!(piece.rarity.as_str(), "epic" | "legendary") { 0 } else { p.dry + 1 };
            p.got.insert(0, loot_gear(&piece));
        }
        Some(p)
    }

    /// What there is to be paid for on the floor under shop floor `shop`.
    fn jobs_on_offer(&self, pid: &str, d: &DungeonInstance, shop: usize) -> Vec<(wr::ShopRow, Job)> {
        let (def, k) = (d.def(), &self.balance.delve_keepers);
        let next = shop + 1;
        let Some([_, deepest]) = def.grids.get(next).and_then(|g| g.levels) else { return Vec::new() };
        let last = def.last_level(next);
        let packs = || {
            def.placements.iter().filter(|p| {
                def.last_level(p.floor) == last
                    && d.is_present(&p.id)
                    && matches!(def.objects.get(&p.id), Some(ObjectKind::Spawn { .. } | ObjectKind::Boss { .. }))
            })
        };
        let elites = packs().filter(|p| d.has_elite(&p.id)).count() as u32;
        let taken = self.floor_jobs.get(pid);
        Task::ALL
            .into_iter()
            .filter_map(|what| {
                let (want, a_level) = match what {
                    // The floor asks for them already.
                    Task::Elites if def.floor_goals(last).hunt_elites => return None,
                    Task::Elites => (elites.min(k.job_most_elites), k.job_elites_chits_per_level),
                    Task::Packs => {
                        let share = (packs().count() as f64 * k.job_packs_share).ceil() as u32;
                        (share.min(k.job_most_packs), k.job_packs_chits_per_level)
                    }
                    Task::NobodyFalls => (1, k.job_nobody_falls_chits_per_level),
                };
                if want == 0 {
                    return None;
                }
                let pay = (a_level * f64::from(deepest)).round() as i64;
                let floor = def.place_of(next).0;
                let mut r = row(what.key(), "Take it", 0);
                r.name = what.name(want);
                r.icon = "ui_skull".into();
                let all = match what {
                    Task::NobodyFalls => format!("Finish floor {floor} without one hero falling"),
                    _ => format!("{} before you leave floor {floor}", what.name(want)),
                };
                r.about = format!("{all}, and it pays {pay} chits as you go down. One bounty at a time.");
                r.pays = pay;
                match taken {
                    Some(t) if t.what == what => r.blocked = "This one is yours.".into(),
                    Some(_) => r.blocked = "You have taken another.".into(),
                    None => {}
                }
                Some((r, Job { what, floor, want, got: 0, pay }))
            })
            .collect()
    }

    /// Everybody standing back to full, and whatever had hold of them gone. Not the fallen.
    fn rest_party(&mut self, pid: &str) -> Outgoing {
        let full: Vec<i32> = self.party_views(pid).iter().map(|h| h.max_hp).collect();
        if let Some(hp) = self.hero_hp.get_mut(pid) {
            for (h, full) in hp.iter_mut().zip(full).filter(|(h, _)| **h > 0) {
                *h = full;
            }
        }
        self.hero_afflictions.remove(pid);
        self.tell_party(pid)
    }

    fn raise_hero(&mut self, pid: &str, hero: usize) -> Outgoing {
        let full = self.party_views(pid).get(hero).map_or(1, |h| h.max_hp);
        if let Some(h) = self.hero_hp.get_mut(pid).and_then(|hp| hp.get_mut(hero)) {
            *h = full;
        }
        if let Some(a) = self.hero_afflictions.get_mut(pid).and_then(|a| a.get_mut(hero)) {
            a.clear();
        }
        self.tell_party(pid)
    }

    /// `packs` and `elites` beaten, for whoever has a bounty on them.
    pub(super) fn note_job(&mut self, pid: &str, packs: usize, elites: usize) -> Option<Outgoing> {
        let job = self.floor_jobs.get_mut(pid)?;
        let more = match job.what {
            Task::Elites => elites,
            Task::Packs => packs,
            Task::NobodyFalls => 0,
        } as u32;
        if more == 0 || job.got >= job.want {
            return None;
        }
        job.got = (job.got + more).min(job.want);
        let (name, progress, target) = (format!("Bounty: {}", job.what.name(job.want)), job.got as i32, job.want as i32);
        Some(out_msg(pid, &wr::HuntProgress { key: job.what.key().into(), name, progress, target, complete: false }))
    }

    /// Settle whatever bounty `pid` had on the floor `sheet` is for: the pay is theirs, or it is not.
    pub(super) fn settle_job(&mut self, pid: &str, sheet: &mut wr::FloorBeaten) -> Option<Outgoing> {
        let job = self.floor_jobs.remove(pid).filter(|j| j.floor as u32 == sheet.floor)?;
        let done = match job.what {
            Task::NobodyFalls => sheet.falls == 0,
            _ => job.got >= job.want,
        };
        sheet.bounty = Some(if done { job.pay } else { 0 });
        let r = self.run.run_mut(pid).filter(|_| done)?;
        r.chits += job.pay;
        Some(out_msg(pid, &wr::BackpackUpdate { changes: Vec::new(), chits_delta: job.pay, gear_added: Vec::new() }))
    }
}

/// Somebody at a Vault clerk's counter (DG-152). The Router serves them, since it has the database.
pub(super) struct AtTheVault {
    pid: String,
    entity_id: String,
    /// Which row, and how many of it. `None` only asks what there is.
    want: Option<(String, i32)>,
    seq: u32,
}

#[derive(Clone, Debug, PartialEq)]
enum Move {
    PutPiece(String),
    PutStock(String),
    TakePiece(Uuid),
    TakeStock(String),
}

/// What the clerk asks to carry one of `kind` either way.
fn stock_fee(b: &Balance, kind: &str) -> i64 {
    let k = &b.delve_keepers;
    let material = || meld_proto::materials::material(kind).map(|m| b.material.sale_price(m.tier, m.class.wire(), 1));
    let worth = b.consumable.price(kind).or_else(material).unwrap_or(k.vault_other_worth);
    ((worth as f64 * k.vault_stock_fee).round() as i64).max(1)
}

fn gear_fee(b: &Balance, g: &LootGear) -> i64 {
    ((sells_for(b, g) as f64 * b.delve_keepers.vault_gear_fee).round() as i64).max(1)
}

/// A stored piece, as a shelf shows one.
fn on_the_shelf(g: &meld_db::GearRow) -> LootGear {
    let first = g.name.split(' ').next().unwrap_or_default().to_lowercase();
    let known = ["common", "rare", "epic", "legendary"].contains(&first.as_str());
    LootGear {
        gear_id: g.gear_id.to_string(),
        name: g.name.clone(),
        rarity: if known { first } else { String::new() },
        slot: g.slot.clone(),
        class_key: g.class_key.clone(),
        insurance: meld_proto::enums::Insurance::from_wire(&g.insurance).unwrap_or(meld_proto::enums::Insurance::Insured),
        tier: g.tier,
        atk_bonus: g.atk_bonus,
        def_bonus: g.def_bonus,
        spd_bonus: g.spd_bonus,
        base_max_durability: g.base_max_durability,
        max_durability: g.max_durability,
        equipped_hero_slot: None,
        damage_modifiers: Vec::new(),
        family: g.family.clone(),
        armor_weight: g.armor_weight.clone(),
        affixes: meld_proto::affixes::from_json(&g.affixes),
        unique_key: g.unique_key.clone(),
        set_key: g.set_key.clone(),
    }
}

impl WorldActor {
    /// Everything `pid` could put in the Vault from here, then everything they could take out.
    fn vault_rows(&self, pid: &str, stored: &[(String, i32)], gear: &[meld_db::GearRow]) -> Vec<(wr::ShopRow, Move)> {
        let b = &self.balance;
        let Some(run) = self.run.runs.iter().find(|r| r.player_id == pid) else { return Vec::new() };
        // A new player has nothing in the Vault to take out.
        let (stored, gear) = if self.replays.contains(pid) { (&[][..], &[][..]) } else { (stored, gear) };
        let pieces = run.looted_gear.iter().filter(|g| g.equipped_hero_slot.is_none()).map(|g| {
            let mut r = row(format!("put:{}", g.gear_id), "Put in", gear_fee(b, g));
            if g.insurance == meld_proto::enums::Insurance::Ephemeral {
                r.blocked = "Red gear goes back to the Meld. The Vault cannot keep it.".into();
            }
            r.gear = Some(Box::new(g.clone()));
            (r, Move::PutPiece(g.gear_id.clone()))
        });
        let mut bag = std::collections::BTreeMap::<&str, i32>::new();
        for s in &run.backpack {
            *bag.entry(&s.item_kind).or_default() += s.quantity;
        }
        let stock = |way: &str, verb: &str, kind: &str, n: i32| {
            let mut r = row(format!("{way}:{kind}"), verb, stock_fee(b, kind));
            r.count = n;
            r
        };
        let bag = bag.into_iter().map(|(k, n)| (stock("put", "Put in", k, n), Move::PutStock(k.into())));
        let with = self.carried.get(pid);
        let left = gear.iter().filter(|g| g.equipped_hero_slot.is_none() && with.is_some_and(|w| !w.contains(&g.gear_id)));
        let left = left.map(|g| {
            let shown = on_the_shelf(g);
            let mut r = row(format!("take:{}", g.gear_id), "Take out", gear_fee(b, &shown));
            r.gear = Some(Box::new(shown));
            (r, Move::TakePiece(g.gear_id))
        });
        let kept = stored.iter().map(|(k, n)| (stock("take", "Take out", k, *n), Move::TakeStock(k.clone())));
        pieces.chain(bag).chain(left).chain(kept).collect()
    }

    /// Do the run's half of `what`, and say what the Vault is to be given.
    fn through_the_vault(&mut self, pid: &str, what: Move, n: i32, fee: i64) -> (Vec<Outgoing>, Option<meld_db::Haul>) {
        let Some(r) = self.run.run_mut(pid) else { return (Vec::new(), None) };
        r.chits -= fee;
        let mut told = wr::BackpackUpdate { changes: Vec::new(), chits_delta: -fee, gear_added: Vec::new() };
        let (mut items, mut gear, mut after) = (Vec::new(), Vec::new(), None);
        let brought = self.brought.entry(pid.to_string()).or_default();
        match what {
            Move::PutPiece(id) => {
                gear.extend(r.looted_gear.iter().find(|g| g.gear_id == id).and_then(to_store));
                if !gear.is_empty() {
                    r.looted_gear.retain(|g| g.gear_id != id);
                }
                after = Some(out_msg(pid, &wr::RunGear { gear: r.looted_gear.clone() }));
            }
            Move::PutStock(kind) => {
                told.changes = take(r, |k| k == kind, n);
                let mut left = n;
                for (_, had) in brought.iter_mut().filter(|(k, _)| *k == kind) {
                    let from = left.min(*had);
                    (*had, left) = (*had - from, left - from);
                }
                items.push((kind, n));
            }
            Move::TakePiece(id) => {
                Arc::make_mut(self.carried.entry(pid.to_string()).or_default()).insert(id);
            }
            Move::TakeStock(kind) => {
                let item = ItemStack { item_id: new_id(), item_kind: kind.clone(), quantity: n, insurance: None };
                r.backpack.push(item.clone());
                told.changes.push(wr::BackpackChange { item, delta: "added".into(), cause: "shop".into() });
                brought.push((kind, n));
            }
        }
        let player_id = Uuid::parse_str(pid).ok().filter(|_| !(items.is_empty() && gear.is_empty()));
        let haul = player_id.map(|player_id| meld_db::Haul { haul_id: Uuid::now_v7(), player_id, items, chits: 0, gear, alchemy_xp: 0 });
        (std::iter::once(out_msg(pid, &told)).chain(after).collect(), haul)
    }
}

impl GameState {
    /// Tell the API which stored gear everybody in a delve has with them.
    pub(super) fn publish_carried(&self) {
        let with = self.sessions.keys().filter_map(|pid| {
            let with = self.world_of(pid)?.carried.get(pid)?;
            Some((Uuid::parse_str(pid).ok()?, with.clone()))
        });
        let anew = self.sessions.iter().filter(|(_, s)| s.replaying.is_some());
        self.carried.publish(with.collect(), anew.filter_map(|(pid, _)| Uuid::parse_str(pid).ok()).collect());
    }

    pub(super) async fn serve_vaults(&mut self) -> Vec<Outgoing> {
        let asks: Vec<_> = self.worlds.values_mut().flat_map(|w| std::mem::take(&mut w.at_the_vault)).collect();
        let mut out = Vec::new();
        for ask in asks {
            out.extend(self.serve_at_the_vault(ask).await.unwrap_or_else(|refused| vec![refused]));
        }
        out
    }

    async fn serve_at_the_vault(&mut self, ask: AtTheVault) -> Result<Vec<Outgoing>, Outgoing> {
        let AtTheVault { pid, entity_id, want, seq } = ask;
        let no = |code, why: &str| error(&pid, code, why, Some(seq));
        let shut = |e: meld_db::DbError| {
            tracing::error!("the vault did not answer for {pid}: {e}");
            no(ErrorCode::InvalidState, "The Vault does not answer. Try again in a moment.")
        };
        let gone = || no(ErrorCode::InvalidState, "Not in a run.");
        let uid = Uuid::parse_str(&pid).map_err(|_| gone())?;
        let db = self.db.clone();
        let (_, mut stored) = db.get_vault(uid).await.map_err(shut)?;
        let mut gear = db.get_gear(uid).await.map_err(shut)?;
        let mut out = Vec::new();
        if let Some((kind, n)) = want {
            let w = self.world_of(&pid).ok_or_else(gone)?;
            let rows = w.vault_rows(&pid, &stored, &gear);
            let (row, what) = rows
                .into_iter()
                .find(|(r, _)| r.item_kind == kind)
                .ok_or_else(|| no(ErrorCode::NotFound, "There is none of that here."))?;
            if !(1..=row.count.max(1)).contains(&n) {
                return Err(no(ErrorCode::ValidationError, "There is not that much of it."));
            }
            if !row.blocked.is_empty() {
                return Err(no(ErrorCode::InvalidState, &row.blocked));
            }
            let fee = row.price * i64::from(n);
            if w.run.runs.iter().find(|r| r.player_id == pid).is_none_or(|r| r.chits < fee) {
                return Err(no(ErrorCode::InvalidState, "Not enough chits."));
            }
            if let Move::TakeStock(kind) = &what {
                if !db.take_from_vault(uid, kind, n).await.map_err(shut)? {
                    return Err(no(ErrorCode::InvalidState, "That is no longer in the Vault."));
                }
            }
            let (told, haul) = self.world_of_mut(&pid).ok_or_else(gone)?.through_the_vault(&pid, what, n, fee);
            out.extend(told);
            if let Some(haul) = haul {
                let to = db.clone();
                land(format!("a deposit of {uid}"), haul, move |haul| {
                    let db = to.clone();
                    async move { db.bank_haul(&haul).await }
                })
                .await;
            }
            // The thing has changed hands, so what was said about it goes out whatever comes next.
            (stored, gear) = match (db.get_vault(uid).await, db.get_gear(uid).await) {
                (Ok((_, stored)), Ok(gear)) => (stored, gear),
                (Err(e), _) | (_, Err(e)) => {
                    out.push(shut(e));
                    return Ok(out);
                }
            };
        }
        let w = self.world_of(&pid).ok_or_else(gone)?;
        let rows = w.vault_rows(&pid, &stored, &gear).into_iter().map(|(r, _)| r).collect();
        let chits = w.run.runs.iter().find(|r| r.player_id == pid).map_or(0, |r| r.chits);
        out.push(out_msg(&pid, &wr::ShopStock { entity_id, keeper: Keeper::Vault.wire().into(), rows, chits, trophies: 0, luck: 0, slept: false }));
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::delve_tests::descend;

    /// Everybody on one shop floor, with a floor of three packs under it.
    fn at(keeper: Keeper) -> (WorldActor, u64) {
        over_a_floor_that_asks(keeper, "")
    }

    fn over_a_floor_that_asks(keeper: Keeper, goal: &str) -> (WorldActor, u64) {
        let (mut w, key) = descend();
        let src = r#"
name = "shoptest"
biome = "forest"
delve = true
[legend]
A = "stair S1 down"
J = "stair S1 up"
B = "stair S2 down"
K = "stair S2 up"
w = "spawn * 2"
i = "vendor innkeeper innkeeper"
a = "vendor apothecary apothecary"
g = "vendor shopkeeper shopkeeper"
s = "vendor smith smith"
b = "vendor bounties bounties"
t = "vendor trader trader"
v = "vendor vault vault"
[[floor]]
levels = [1, 10]
grid = """
#######
#>..A.#
#######
"""
[[floor]]
shop = true
grid = """
##################################
#J..i...a...g...s...b...t...v...B#
##################################
"""
[[floor]]
levels = [11, 20]
GOAL
grid = """
##############
#K..w..w..w.<#
##############
"""
"#
        .replace("GOAL", goal);
        let def: &'static meld_dungeon_content::DungeonDef =
            Box::leak(Box::new(meld_dungeon_content::parse_and_validate(&src).expect("valid")));
        let mut d = DungeonInstance::new(key, def, 0, 0).with_elites(20);
        d.enter("p1");
        let p = def.placements.iter().find(|p| p.id == keeper.wire()).expect("on the floor");
        d.set_pos("p1", 1, meld_dungeon_run::cell_center(p.x, p.y));
        w.dungeons.insert(key, d);
        w.location.insert("p1".into(), Location::InDungeon { key, floor: 1 });
        let mut b = (*w.balance).clone();
        b.delve_keepers.trader_chance = 1.0;
        w.balance = Arc::new(b);
        (w, key)
    }

    fn ask(w: &mut WorldActor, keeper: Keeper, kind: Option<&str>, quantity: i32) -> Option<wr::ShopStock> {
        let req = wr::Shop { entity_id: format!("dvendor-{}", keeper.wire()), item_kind: kind.map(str::to_string), quantity };
        let out = w.dungeon_shop("p1", req, 1);
        let o = out.iter().find(|o| o.msg_type == wr::ShopStock::TYPE)?;
        Some(serde_json::from_str(o.payload.get()).expect("a shop stock"))
    }

    fn purse(w: &mut WorldActor, chits: i64) {
        w.run.run_mut("p1").expect("run").chits = chits;
    }

    fn chits(w: &mut WorldActor) -> i64 {
        w.run.run_mut("p1").expect("run").chits
    }

    #[test]
    fn everybody_answers_for_themselves_and_only_from_close_by() {
        for k in Keeper::ALL.into_iter().filter(|k| *k != Keeper::Vault) {
            let (mut w, key) = at(k);
            let stock = ask(&mut w, k, None, 1).expect("a counter");
            assert_eq!(stock.keeper, k.wire());
            assert!(k == Keeper::Smith || !stock.rows.is_empty(), "{k:?} has nothing");
            assert!(stock.rows.iter().all(|r| !r.verb.is_empty()), "{k:?}");
            w.dungeons.get_mut(&key).unwrap().set_pos("p1", 1, meld_dungeon_run::cell_center(1, 1));
            assert!(ask(&mut w, Keeper::Trader, None, 1).is_none(), "out of reach");
        }
    }

    #[test]
    fn a_rest_leaves_the_fallen_down_and_raising_each_costs_its_own_chits() {
        let (mut w, _) = at(Keeper::Innkeeper);
        let full: Vec<i32> = w.party_views("p1").iter().map(|h| h.max_hp).collect();
        let mut hurt = vec![1; full.len()];
        hurt[0] = 0;
        w.hero_hp.insert("p1".into(), hurt.clone());
        w.hero_afflictions.insert("p1".into(), vec![vec!["poison".into()]; full.len()]);
        let stock = ask(&mut w, Keeper::Innkeeper, None, 1).unwrap();
        let [rest, raise] = &stock.rows[..] else { panic!("a rest, and one to raise: {:?}", stock.rows) };
        assert!(raise.price > 0 && raise.name.starts_with("Raise "));
        purse(&mut w, rest.price - 1);
        assert!(ask(&mut w, Keeper::Innkeeper, Some(wr::INN_REST), 1).is_none(), "no rest on credit");
        assert_eq!(w.hero_hp["p1"], hurt);

        purse(&mut w, rest.price + raise.price + 5);
        let after = ask(&mut w, Keeper::Innkeeper, Some(wr::INN_REST), 1).unwrap();
        assert!(after.slept && !ask(&mut w, Keeper::Innkeeper, None, 1).unwrap().slept);
        assert_eq!(w.hero_hp["p1"][0], 0, "a bed does not raise the dead");
        assert_eq!(w.hero_hp["p1"][1..], full[1..]);
        assert!(!w.hero_afflictions.contains_key("p1"));
        assert!(!after.rows[0].blocked.is_empty(), "nobody standing needs another");
        ask(&mut w, Keeper::Innkeeper, Some("raise:0"), 1).unwrap();
        assert_eq!((w.hero_hp["p1"].clone(), chits(&mut w)), (full, 5));
        assert!(ask(&mut w, Keeper::Innkeeper, Some("raise:0"), 1).is_none(), "nobody left to raise");
    }

    #[test]
    fn potions_cost_what_is_carried_and_more_than_in_town() {
        let (mut w, _) = at(Keeper::Apothecary);
        purse(&mut w, 100);
        let stock = ask(&mut w, Keeper::Apothecary, None, 1).unwrap();
        assert_eq!(stock.rows.len(), w.balance.worldgen.delve_shop_stock.len());
        let salve = stock.rows.iter().find(|r| r.item_kind == "bloom_salve").expect("salve");
        assert!(salve.price > w.balance.consumable.price("bloom_salve").unwrap(), "a floor down is dearer");
        let left = 100 - 2 * salve.price;
        assert_eq!(ask(&mut w, Keeper::Apothecary, Some("bloom_salve"), 2).unwrap().chits, left);
        assert!(w.run.run_mut("p1").unwrap().backpack.iter().any(|i| i.item_kind == "bloom_salve" && i.quantity == 2));
        assert!(ask(&mut w, Keeper::Apothecary, Some("bloom_salve"), 99).is_none(), "refused");
        assert_eq!(chits(&mut w), left, "nothing spent on a refusal");
    }

    #[test]
    fn a_piece_of_gear_is_sold_once() {
        let (mut w, _) = at(Keeper::Shopkeeper);
        let shelf = ask(&mut w, Keeper::Shopkeeper, None, 1).unwrap().rows;
        let want = shelf[0].clone();
        purse(&mut w, want.price - 1);
        assert!(ask(&mut w, Keeper::Shopkeeper, Some(&want.item_kind), 1).is_none(), "no gear on credit");
        purse(&mut w, want.price * 2);
        let left = ask(&mut w, Keeper::Shopkeeper, Some(&want.item_kind), 1).unwrap().rows;
        let left: Vec<_> = left.iter().filter(|r| r.verb == "Buy").collect();
        assert_eq!(left.len(), shelf.len() - 1, "it is off the shelf");
        assert!(ask(&mut w, Keeper::Shopkeeper, Some(&want.item_kind), 1).is_none(), "and cannot be bought twice");
        let r = w.run.run_mut("p1").unwrap();
        assert_eq!((r.looted_gear.len(), r.chits), (1, want.price));
        assert_eq!(r.looted_gear[0].name, want.gear.unwrap().name);
    }

    #[test]
    fn the_red_trader_takes_eyes_and_lets_you_keep_pulling() {
        let (mut w, _) = at(Keeper::Trader);
        purse(&mut w, 1_000_000);
        let k = w.balance.delve_keepers.clone();
        let rows = ask(&mut w, Keeper::Trader, None, 1).unwrap().rows;
        assert_eq!(rows.iter().map(|r| (r.price, r.trophies)).collect::<Vec<_>>(), [(0, k.trader_eyes), (0, k.trader_eyes * k.trader_handful)]);
        assert!(ask(&mut w, Keeper::Trader, Some("pull"), 1).is_none(), "no eyes, however rich");
        let eyes = k.trader_eyes * (30 + k.trader_handful);
        w.run.run_mut("p1").unwrap().backpack.extend([eye("bog_stinger", 1), eye("dune_wyrm", eyes - 1)]);

        let (mut names, mut dry) = (std::collections::HashSet::new(), 0);
        for go in 1..=30usize {
            let after = ask(&mut w, Keeper::Trader, Some("pull"), 1).expect("a pull");
            assert_eq!((after.trophies, after.chits), (eyes - k.trader_eyes * go as i32, 1_000_000));
            let out = after.rows[2].gear.as_ref().expect("the newest piece comes first");
            assert_eq!(out.insurance, meld_proto::enums::Insurance::Ephemeral);
            let mine = &w.run.run_mut("p1").unwrap().looted_gear;
            assert_eq!((mine.len(), after.rows.len() - 2), (go, go));
            assert_eq!(mine.last().unwrap().gear_id, out.gear_id);
            dry = if out.rarity == "rare" { dry + 1 } else { 0 };
            assert_eq!(after.luck, (k.trader_luck_per_pull * 100.0 * f64::from(dry)).round() as i32);
            names.insert(out.name.clone());
        }
        assert!(names.len() > 8, "the same few pieces again and again: {names:?}");
        let after = ask(&mut w, Keeper::Trader, Some("pull_handful"), 1).expect("a handful");
        assert_eq!((after.trophies, after.rows.len() as i32), (0, 2 + 30 + k.trader_handful));
        assert!(ask(&mut w, Keeper::Trader, Some("pull"), 1).is_none(), "out of eyes");
    }

    #[test]
    fn the_shopkeeper_buys_what_was_found_and_nothing_anybody_is_wearing() {
        let (mut w, _) = at(Keeper::Shopkeeper);
        let shelf = ask(&mut w, Keeper::Shopkeeper, None, 1).unwrap().rows;
        assert!(shelf.iter().all(|r| r.verb == "Buy"), "nothing found, nothing to sell");
        let spent = shelf[0].price;
        purse(&mut w, spent);
        ask(&mut w, Keeper::Shopkeeper, Some(&shelf[0].item_kind), 1).unwrap();
        let herbs = |n| ItemStack { item_id: new_id(), item_kind: "bloom_herb".into(), quantity: n, insurance: None };
        let r = w.run.run_mut("p1").unwrap();
        r.backpack.extend([herbs(1), herbs(7), eye("dune_wyrm", 2)]);
        r.looted_gear[0].equipped_hero_slot = Some(0);
        w.brought.insert("p1".into(), vec![("bloom_herb".into(), 3)]);
        let selling = |s: wr::ShopStock| s.rows.into_iter().filter(|r| r.verb == "Sell").collect::<Vec<_>>();
        let worn = selling(ask(&mut w, Keeper::Shopkeeper, None, 1).unwrap());
        let [stock] = &worn[..] else { panic!("only the herbs: {worn:?}") };
        assert_eq!((stock.count, stock.name.as_str()), (5, "Bloom Herb"));

        w.run.run_mut("p1").unwrap().looted_gear[0].equipped_hero_slot = None;
        let both = selling(ask(&mut w, Keeper::Shopkeeper, None, 1).unwrap());
        let piece = both.iter().find(|r| r.gear.is_some()).expect("the piece");
        assert!(piece.pays > 0 && piece.pays * 2 < spent, "sold back for {} of {spent}", piece.pays);
        for r in [stock, piece] {
            let had = chits(&mut w);
            ask(&mut w, Keeper::Shopkeeper, Some(&r.item_kind), 1).expect("sold");
            assert_eq!(chits(&mut w), had + r.pays);
            assert!(ask(&mut w, Keeper::Shopkeeper, Some(&r.item_kind), 1).is_none(), "sold twice");
        }
        let r = w.run.run_mut("p1").unwrap();
        assert!(r.looted_gear.is_empty());
        assert_eq!((carried(r, is_eye), carried(r, |k| k == "bloom_herb")), (2, 3), "what came from the Vault stays");
    }

    #[test]
    fn the_red_trader_is_there_only_some_of_the_time() {
        let b = Balance::load_default().unwrap();
        let def = meld_dungeon_content::by_name("underfold").unwrap();
        let who = |k| def.objects.iter().find(|(_, o)| **o == ObjectKind::Vendor(k)).unwrap().0;
        let there = |k| {
            let mut d = DungeonInstance::new(1, def, 0, 0);
            let mut on = |seed| {
                d.descent_seed = seed;
                is_in(&d, &b, who(k))
            };
            (0..400).filter(|s| on(*s)).count()
        };
        assert_eq!(there(Keeper::Smith), 400);
        let share = there(Keeper::Trader) as f64 / 400.0;
        assert!((share - b.delve_keepers.trader_chance).abs() < 0.08, "{share}");
    }

    #[test]
    fn the_smith_mends_what_is_worn_down_and_sharpens_each_weapon_once() {
        let (mut w, _) = at(Keeper::Smith);
        let worn = |name: &str| {
            let mut gear = loot_gear(&meld_world::shopkeepers_gear(&w.balance, 100, 1, &["explorer"])[0]);
            (gear.name, gear.base_max_durability, gear.max_durability) = (name.into(), 40, 28);
            WornPiece { gear, hero: 0 }
        };
        let (one, two, three) = (worn("Old Cuirass"), worn("Old Helm"), worn("Old Boots"));
        w.worn_down.insert("p1".into(), vec![one, two, three]);
        purse(&mut w, 1_000_000);
        let stock = ask(&mut w, Keeper::Smith, None, 1).unwrap();
        let heroes = w.party_views("p1").len();
        assert_eq!(stock.rows.len(), 1 + 3 + heroes);
        let (all, mend) = (stock.rows[0].clone(), stock.rows[1].clone());
        purse(&mut w, mend.price * 2);
        let some = ask(&mut w, Keeper::Smith, None, 1).unwrap().rows[0].clone();
        assert_eq!((some.price, some.verb.as_str()), (mend.price * 2, "Mend these"), "two of the three");
        assert!(some.about.contains(&(mend.price * 3).to_string()), "the whole bill too: {}", some.about);
        purse(&mut w, 1_000_000);
        assert!(mend.name == "Mend Old Cuirass" && mend.price > 0 && mend.gear.is_some());
        assert_eq!((mend.whose.as_str(), all.price), (party_keys(&w.party_classes, "p1")[0], mend.price * 3));
        let after = ask(&mut w, Keeper::Smith, Some(&mend.item_kind), 1).unwrap();
        assert!(after.rows.iter().all(|r| r.item_kind != mend.item_kind), "it is mended");
        let left = ask(&mut w, Keeper::Smith, Some("mend:all"), 1).expect("the other two at once");
        assert_eq!(left.rows.len(), heroes, "{:?}", left.rows);
        assert!(w.worn_down["p1"].is_empty());
        ask(&mut w, Keeper::Smith, Some("edge:0"), 1).expect("sharpened");
        let atk = w.edges["p1"][0].atk;
        assert!(atk > 0);
        assert!(ask(&mut w, Keeper::Smith, Some("edge:0"), 1).is_none(), "once");
        assert_eq!(w.edges["p1"][0].atk, atk);
    }

    #[test]
    fn a_bounty_never_asks_for_more_packs_than_anybody_would_beat() {
        let (mut w, _) = at(Keeper::Bounties);
        let b = std::sync::Arc::make_mut(&mut w.balance);
        (b.delve_keepers.job_most_packs, b.delve_keepers.job_packs_share) = (2, 1.0);
        let offer = ask(&mut w, Keeper::Bounties, None, 1).unwrap().rows;
        let packs = offer.iter().find(|r| r.item_kind == "job:packs").expect("on offer");
        assert_eq!(packs.name, "Beat 2 packs");
    }

    #[test]
    fn nobody_is_paid_twice_for_the_elites_a_floor_asks_for() {
        for (goal, offered) in [("", true), ("hunt_elites = true", false)] {
            let (mut w, _) = over_a_floor_that_asks(Keeper::Bounties, goal);
            let offer = ask(&mut w, Keeper::Bounties, None, 1).unwrap().rows;
            assert_eq!(offer.iter().any(|r| r.item_kind == "job:elites"), offered, "{goal}");
            assert!(offer.iter().any(|r| r.item_kind == "job:packs"), "{goal}");
        }
    }

    #[test]
    fn a_bounty_pays_when_it_is_done_and_not_otherwise() {
        for (kind, packs, falls, done) in [
            ("job:packs", 3, 0, true),
            ("job:packs", 1, 0, false),
            ("job:nobody_falls", 0, 0, true),
            ("job:nobody_falls", 3, 1, false),
        ] {
            let (mut w, key) = at(Keeper::Bounties);
            purse(&mut w, 0);
            let offer = ask(&mut w, Keeper::Bounties, None, 1).unwrap().rows;
            let pays = offer.iter().find(|r| r.item_kind == kind).expect("on offer").pays;
            let taken = ask(&mut w, Keeper::Bounties, Some(kind), 1).unwrap().rows;
            assert!(taken.iter().all(|r| !r.blocked.is_empty()), "one at a time");
            w.begin_floor("p1");
            for _ in 0..packs {
                w.note_job("p1", 1, 0);
            }
            w.note_hurt("p1", 1, falls);
            let (mut sheet, _) = w.floor_sheet("p1", key, 2);
            w.settle_job("p1", &mut sheet);
            let due = if done { pays } else { 0 };
            assert_eq!((sheet.bounty, chits(&mut w)), (Some(due), due), "{kind} {packs} {falls}");
            assert!(pays > 0 && w.settle_job("p1", &mut sheet).is_none(), "paid once");
        }
    }

    /// A party at the Vault clerk's counter, with an account behind it.
    async fn at_the_clerk(chits: i64) -> (GameState, String, Uuid) {
        let (mut w, key) = at(Keeper::Vault);
        let (mut g, _rx, _) = super::super::sharding_tests::router(1).await;
        let uid = g.db.register("keeper_of_things", "hunter2hunter2").await.expect("an account").player_id;
        let pid = uid.to_string();
        let r = w.run.run_mut("p1").expect("run");
        (r.player_id, r.chits) = (pid.clone(), chits);
        r.backpack.clear();
        r.looted_gear.clear();
        let d = w.dungeons.get_mut(&key).unwrap();
        let p = d.def().placements.iter().find(|p| p.id == "vault").expect("on the floor");
        let by = meld_dungeon_run::cell_center(p.x, p.y);
        d.enter(&pid);
        d.set_pos(&pid, 1, by);
        w.location.insert(pid.clone(), Location::InDungeon { key, floor: 1 });
        w.key = "delve:test".into();
        let mut s = g.sessions.remove("p0").expect("a session");
        s.world = Some(w.key.clone());
        g.sessions.insert(pid.clone(), s);
        g.worlds.insert(w.key.clone(), w);
        (g, pid, uid)
    }

    /// Ask the clerk, and the counter as it is afterwards. `Err` is why not.
    async fn clerk(g: &mut GameState, pid: &str, want: Option<(&str, i32)>) -> Result<wr::ShopStock, String> {
        let (kind, quantity) = want.map_or((None, 1), |(k, n)| (Some(k.to_string()), n));
        let req = wr::Shop { entity_id: "dvendor-vault".into(), item_kind: kind, quantity };
        let mut out = g.world_of_mut(pid).expect("in a world").dungeon_shop(pid, req, 1);
        out.extend(g.serve_vaults().await);
        match out.iter().find(|o| o.msg_type == wr::ShopStock::TYPE) {
            Some(o) => Ok(serde_json::from_str(o.payload.get()).expect("a shop stock")),
            None => Err(out.iter().map(|o| o.payload.get().to_string()).collect()),
        }
    }

    fn found(rarity: &str, insurance: meld_proto::enums::Insurance, atk: i32) -> LootGear {
        let row = meld_db::GearRow {
            gear_id: Uuid::now_v7(),
            name: format!("{rarity} Bow"),
            slot: "main_hand".into(),
            class_key: "hunter".into(),
            insurance: insurance.wire().into(),
            tier: 2,
            atk_bonus: atk,
            def_bonus: 0,
            spd_bonus: 0,
            base_max_durability: 50,
            max_durability: 50,
            equipped_hero_slot: None,
            damage_modifiers: "{}".into(),
            family: "bow".into(),
            armor_weight: String::new(),
            affixes: "[]".into(),
            unique_key: String::new(),
            set_key: String::new(),
        };
        on_the_shelf(&row)
    }

    fn run<'a>(g: &'a mut GameState, pid: &str) -> &'a mut meld_run::PlayerRun {
        g.world_of_mut(pid).expect("world").run.run_mut(pid).expect("run")
    }

    #[tokio::test]
    async fn a_found_piece_put_in_the_vault_is_paid_for_and_out_of_the_runs_reach() {
        use meld_proto::enums::Insurance;
        let (mut g, pid, uid) = at_the_clerk(0).await;
        let (blue, red) = (found("Rare", Insurance::Insured, 20), found("Epic", Insurance::Ephemeral, 30));
        run(&mut g, &pid).looted_gear = vec![blue.clone(), red.clone()];
        let stock = clerk(&mut g, &pid, None).await.expect("a counter");
        let fee_of = |id: &str| stock.rows.iter().find(|r| r.item_kind == format!("put:{id}")).expect("listed").clone();
        let fee = fee_of(&blue.gear_id).price;
        assert!(fee > 0 && !fee_of(&red.gear_id).blocked.is_empty());

        let put = format!("put:{}", blue.gear_id);
        run(&mut g, &pid).chits = fee - 1;
        assert!(clerk(&mut g, &pid, Some((&put, 1))).await.is_err(), "no credit");
        run(&mut g, &pid).chits = fee * 10;
        assert!(clerk(&mut g, &pid, Some((&format!("put:{}", red.gear_id), 1))).await.is_err(), "red gear got into the Vault");
        assert_eq!(g.db.get_gear(uid).await.unwrap().iter().filter(|g| g.tier == 2).count(), 0);

        clerk(&mut g, &pid, Some((&put, 1))).await.expect("put in");
        assert_eq!(run(&mut g, &pid).chits, fee * 9);
        assert_eq!(run(&mut g, &pid).looted_gear.iter().map(|g| &g.gear_id).collect::<Vec<_>>(), [&red.gear_id]);
        let kept = g.db.get_gear(uid).await.unwrap();
        assert_eq!(kept.iter().filter(|g| g.gear_id.to_string() == blue.gear_id && g.atk_bonus == 20).count(), 1);
        assert!(clerk(&mut g, &pid, Some((&put, 1))).await.is_err(), "the same piece twice");
    }

    #[tokio::test]
    async fn stock_goes_both_ways_and_none_is_made_or_lost() {
        let (mut g, pid, uid) = at_the_clerk(10_000).await;
        g.db.bank_extraction(uid, &[("bloom_herb".into(), 5)], 0).await.unwrap();
        run(&mut g, &pid).backpack =
            vec![2, 1].into_iter().map(|n| ItemStack { item_id: new_id(), item_kind: "bloom_herb".into(), quantity: n, insurance: None }).collect();
        let held = |g: &mut GameState| carried(run(g, &pid), |k| k == "bloom_herb");
        assert!(clerk(&mut g, &pid, Some(("take:bloom_herb", 6))).await.is_err(), "more than there is");
        assert!(clerk(&mut g, &pid, Some(("take:bloom_herb", 0))).await.is_err());
        assert!(clerk(&mut g, &pid, Some(("take:bloom_herb", -3))).await.is_err());
        assert_eq!((held(&mut g), run(&mut g, &pid).chits), (3, 10_000));

        let stock = clerk(&mut g, &pid, Some(("take:bloom_herb", 4))).await.expect("taken out");
        let each = stock.rows.iter().find(|r| r.item_kind == "take:bloom_herb").expect("one left").price;
        assert_eq!((held(&mut g), run(&mut g, &pid).chits), (7, 10_000 - 4 * each));
        assert_eq!(g.db.get_vault(uid).await.unwrap().1, vec![("bloom_herb".to_string(), 1)]);
        let sold = g.world_of(&pid).unwrap().for_the_shopkeeper(&pid);
        assert_eq!(sold.iter().map(|(r, _)| r.count).sum::<i32>(), 3, "only what was found is for sale");

        clerk(&mut g, &pid, Some(("put:bloom_herb", 7))).await.expect("put in");
        assert_eq!(held(&mut g), 0);
        assert_eq!(g.db.get_vault(uid).await.unwrap().1, vec![("bloom_herb".to_string(), 8)]);
        assert_eq!(run(&mut g, &pid).chits, 10_000 - 11 * each);
    }

    #[tokio::test]
    async fn stored_gear_cannot_be_worn_in_a_delve_until_the_clerk_fetches_it() {
        let (mut g, pid, uid) = at_the_clerk(10_000).await;
        let stored = to_store(&found("Rare", meld_proto::enums::Insurance::Insured, 20)).unwrap();
        g.db.insert_looted_gear(uid, std::slice::from_ref(&stored)).await.unwrap();
        g.db.ensure_starter_gear(uid, 4).await.unwrap();
        let worn = g.db.get_gear(uid).await.unwrap().into_iter().find(|g| g.equipped_hero_slot.is_some()).expect("a starting kit");
        g.publish_carried();
        assert!(!g.carried.left_behind(&uid, &stored.gear_id), "held back before anybody knows what they wear");

        g.pending_gear_load.push(pid.clone());
        g.flush_gear_loads().await;
        g.publish_carried();
        assert!(g.carried.left_behind(&uid, &stored.gear_id));
        assert!(!g.carried.left_behind(&uid, &worn.gear_id));

        let take = format!("take:{}", stored.gear_id);
        let after = clerk(&mut g, &pid, Some((&take, 1))).await.expect("fetched");
        assert!(after.rows.iter().all(|r| r.item_kind != take) && after.chits < 10_000);
        g.publish_carried();
        assert!(!g.carried.left_behind(&uid, &stored.gear_id));
        assert!(g.db.get_gear(uid).await.unwrap().iter().any(|p| p.gear_id == stored.gear_id), "it is still theirs");

        g.sessions.get_mut(&pid).unwrap().world = None;
        g.publish_carried();
        assert!(g.carried.of(&uid).is_none(), "home again, and still held to what came down");
    }

    #[test]
    fn the_better_a_thing_is_the_more_it_costs_to_store() {
        let b = Balance::load_default().unwrap();
        let blue = |atk| found("Rare", meld_proto::enums::Insurance::Insured, atk);
        assert!(gear_fee(&b, &blue(200)) > gear_fee(&b, &blue(20)));
        let mut worn_out = blue(200);
        worn_out.max_durability = 5;
        assert!(gear_fee(&b, &worn_out) < gear_fee(&b, &blue(200)));
        let of = |tier| meld_proto::materials::MATERIALS.iter().find(|m| m.tier == tier && m.class.wire() == "ore").expect("an ore").key;
        assert!(stock_fee(&b, of(3)) > stock_fee(&b, of(0)));
        assert!(stock_fee(&b, "waking_salt") > stock_fee(&b, "bloom_salve"));
        assert!(stock_fee(&b, &eye_of("bog_stinger")) > 0);
    }
}
