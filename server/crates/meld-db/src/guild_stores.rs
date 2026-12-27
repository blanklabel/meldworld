//! SOC-2: what a guild owns together. Everything in here moves between one member's Vault and
//! the guild's, in one step with the line it writes in the guild's ledger.
//!
//! A guild's gear stays in `gear` with nobody for an owner, so whatever asks for a player's gear
//! cannot find it. In memory the guild is the owner.

use chrono::{DateTime, Utc};
use meld_proto::guilds::{Entry, Goods, Ladder, Move, Rank, Right, Share, Way, LEDGER_PAGE};
use sqlx::{PgConnection, Row};
use uuid::Uuid;

use super::guilds::{read_guild, refuse};
use super::{row_to_gear, Backend, Db, DbError, GearRow, Mem};

/// How much a guild may hold, and what each rank may take from it in a day.
pub struct Limits<'a> {
    pub ladder: Ladder,
    pub share: &'a (dyn Fn(Rank) -> Option<Share> + Sync),
}

pub struct Held {
    pub places: usize,
    pub chits: i64,
    pub items: Vec<(String, i32)>,
    pub gear: Vec<GearRow>,
    pub left: Option<Share>,
}

pub(super) struct Line {
    pub(super) guild: Uuid,
    pub(super) who: Uuid,
    pub(super) entry: Entry,
}

pub(super) const GONE: &str = "That guild is no more.";
pub(super) const NOT_YOURS: &str = "You are not in that guild.";
pub(super) const FULL: &str = "The guild's storage is full.";
pub(super) const NOT_THERE: &str = "There is not that much in the guild's storage.";
pub(super) const TOO_FEW: &str = "You have not got that many.";

/// The day `at` is in, for a limit that starts again each day.
pub(super) fn dawn(at: DateTime<Utc>) -> i64 {
    at.date_naive().and_hms_opt(0, 0, 0).map_or(0, |d| d.and_utc().timestamp_millis())
}

pub(super) fn left(share: Option<Share>, used: Share) -> Option<Share> {
    share.map(|s| Share { chits: (s.chits - used.chits).max(0), items: (s.items - used.items).max(0) })
}

/// Whether somebody of `rank` with `left` still to take today may do this at all.
fn may(rank: Rank, what: &Move, left: Option<Share>) -> Result<(), DbError> {
    let amount = match &what.goods {
        Goods::Chits { amount } => *amount,
        Goods::Item { amount, .. } => i64::from(*amount),
        Goods::Gear { .. } => 1,
    };
    if amount <= 0 {
        return Err(refuse("Choose how many."));
    }
    let right = if what.way == Way::Put { Right::Put } else { Right::Take };
    if !rank.may(right) {
        return Err(refuse("Your rank can't take things out."));
    }
    let (Way::Take, Some(left)) = (what.way, left) else { return Ok(()) };
    let (most, of) = match what.goods {
        Goods::Chits { .. } => (left.chits, "chits"),
        _ => (left.items, "things"),
    };
    if amount > most {
        return Err(refuse(format!("Your rank can take {most} more {of} today.")));
    }
    Ok(())
}

/// Why a piece cannot be shared, if it cannot.
fn kept(g: &GearRow) -> Option<&'static str> {
    if g.equipped_hero_slot.is_some() {
        Some("Somebody is wearing that. Take it off first.")
    } else if g.insurance == "red" {
        Some("That will not last. It can't be stored.")
    } else if g.tier == 0 && g.class_key.is_empty() {
        // Whoever is short of a starting piece is given another, so these would never run out.
        Some("Starting gear can't be shared.")
    } else {
        None
    }
}

impl Db {
    pub(super) async fn migrate_guild_stores(&self) -> Result<(), DbError> {
        let Backend::Pg(pool) = &self.backend else { return Ok(()) };
        for q in [
            "ALTER TABLE guilds ADD COLUMN IF NOT EXISTS chits BIGINT NOT NULL DEFAULT 0",
            "CREATE TABLE IF NOT EXISTS guild_items (
                guild_id  UUID NOT NULL REFERENCES guilds(guild_id),
                item_kind TEXT NOT NULL,
                quantity  INTEGER NOT NULL,
                PRIMARY KEY (guild_id, item_kind)
            )",
            "ALTER TABLE gear ADD COLUMN IF NOT EXISTS guild_id UUID REFERENCES guilds(guild_id)",
            "ALTER TABLE gear ALTER COLUMN owner_player_id DROP NOT NULL",
            "CREATE INDEX IF NOT EXISTS gear_guild ON gear (guild_id) WHERE guild_id IS NOT NULL",
            "CREATE TABLE IF NOT EXISTS guild_ledger (
                entry_id    UUID PRIMARY KEY,
                guild_id    UUID NOT NULL REFERENCES guilds(guild_id) ON DELETE CASCADE,
                player_id   UUID NOT NULL REFERENCES players(player_id),
                username    TEXT NOT NULL,
                taken       BOOLEAN NOT NULL,
                kind        TEXT NOT NULL,
                name        TEXT,
                amount      BIGINT NOT NULL,
                chits_after BIGINT NOT NULL,
                at_ms       BIGINT NOT NULL
            )",
            "ALTER TABLE guild_ledger ADD COLUMN IF NOT EXISTS bounty BIGINT",
            "CREATE INDEX IF NOT EXISTS guild_ledger_guild ON guild_ledger (guild_id, entry_id DESC)",
        ] {
            sqlx::query(q).execute(pool).await?;
        }
        Ok(())
    }

    /// Move one thing between `by`'s Vault and their guild's.
    pub async fn move_goods(&self, by: (Uuid, &str), guild: Uuid, what: &Move, limits: &Limits<'_>) -> Result<(), DbError> {
        let (me, my_name) = by;
        let now = Utc::now();
        let put = what.way == Way::Put;
        let piece = match &what.goods {
            Goods::Gear { id } => Some(Uuid::parse_str(id).map_err(|_| refuse("There is no such piece."))?),
            _ => None,
        };
        let entry = |kind: &str, name: Option<String>, amount: i64, chits_after: i64| Entry {
            id: Uuid::now_v7().to_string(),
            who: my_name.into(),
            way: what.way,
            kind: kind.into(),
            name,
            amount,
            chits_after,
            at: now.timestamp_millis(),
            bounty: None,
        };
        match &self.backend {
            Backend::Pg(pool) => {
                let mut tx = pool.begin().await?;
                let g = read_guild(&mut tx, guild, true).await?.ok_or_else(|| refuse(GONE))?;
                let rank = g.member(me).ok_or_else(|| refuse(NOT_YOURS))?.rank;
                may(rank, what, left((limits.share)(rank), used(&mut tx, guild, me, dawn(now)).await?))?;
                let short = || refuse(if put { TOO_FEW } else { NOT_THERE });
                let (_, had) = weight(&mut tx, guild).await?;
                let (kind, name, amount) = match &what.goods {
                    Goods::Chits { amount } => {
                        let (from, to) = (
                            "UPDATE vaults SET chits = chits - $2 WHERE player_id = $1 AND chits >= $2",
                            "UPDATE guilds SET chits = chits + $2 WHERE guild_id = $1",
                        );
                        let (back_from, back_to) = (
                            "UPDATE guilds SET chits = chits - $2 WHERE guild_id = $1 AND chits >= $2",
                            "INSERT INTO vaults (player_id, chits) VALUES ($1, $2)
                             ON CONFLICT (player_id) DO UPDATE SET chits = vaults.chits + $2",
                        );
                        let steps = if put { [(from, me), (to, guild)] } else { [(back_from, guild), (back_to, me)] };
                        for (q, whose) in steps {
                            let done = sqlx::query(q).bind(whose).bind(amount).execute(&mut *tx).await?;
                            if done.rows_affected() == 0 {
                                return Err(short());
                            }
                        }
                        ("chits", None, *amount)
                    }
                    Goods::Item { kind, amount } => {
                        let (less, clear, more) = if put {
                            (
                                "UPDATE vault_items SET quantity = quantity - $3
                                 WHERE player_id = $1 AND item_kind = $2 AND quantity >= $3",
                                "DELETE FROM vault_items WHERE player_id = $1 AND quantity <= 0",
                                "INSERT INTO guild_items (guild_id, item_kind, quantity) VALUES ($1, $2, $3)
                                 ON CONFLICT (guild_id, item_kind) DO UPDATE SET quantity = guild_items.quantity + $3",
                            )
                        } else {
                            (
                                "UPDATE guild_items SET quantity = quantity - $3
                                 WHERE guild_id = $1 AND item_kind = $2 AND quantity >= $3",
                                "DELETE FROM guild_items WHERE guild_id = $1 AND quantity <= 0",
                                "INSERT INTO vault_items (player_id, item_kind, quantity) VALUES ($1, $2, $3)
                                 ON CONFLICT (player_id, item_kind) DO UPDATE SET quantity = vault_items.quantity + $3",
                            )
                        };
                        let (from, to) = if put { (me, guild) } else { (guild, me) };
                        let done = sqlx::query(less).bind(from).bind(kind).bind(amount).execute(&mut *tx).await?;
                        if done.rows_affected() == 0 {
                            return Err(short());
                        }
                        sqlx::query(clear).bind(from).execute(&mut *tx).await?;
                        sqlx::query(more).bind(to).bind(kind).bind(amount).execute(&mut *tx).await?;
                        (kind.as_str(), None, i64::from(*amount))
                    }
                    Goods::Gear { .. } => {
                        let q = if put {
                            "SELECT * FROM gear WHERE gear_id = $1 AND owner_player_id = $2 FOR UPDATE"
                        } else {
                            "SELECT * FROM gear WHERE gear_id = $1 AND guild_id = $2 FOR UPDATE"
                        };
                        let from = if put { me } else { guild };
                        let row = sqlx::query(q).bind(piece).bind(from).fetch_optional(&mut *tx).await?;
                        let g = row_to_gear(&row.ok_or_else(|| refuse("That piece is not there any more."))?);
                        if let (true, Some(why)) = (put, kept(&g)) {
                            return Err(refuse(why));
                        }
                        sqlx::query(
                            "UPDATE gear SET owner_player_id = $2, guild_id = $3, equipped_hero_slot = NULL
                             WHERE gear_id = $1",
                        )
                        .bind(piece)
                        .bind((!put).then_some(me))
                        .bind(put.then_some(guild))
                        .execute(&mut *tx)
                        .await?;
                        ("gear", Some(g.name), 1)
                    }
                };
                let (chits, places) = weight(&mut tx, guild).await?;
                if put && places > had && places > limits.ladder.at(g.renown).places as i64 {
                    return Err(refuse(FULL));
                }
                write_line(&mut tx, guild, me, &entry(kind, name, amount, chits)).await?;
                tx.commit().await?;
            }
            Backend::Mem(m) => {
                let m = &mut *m.lock().unwrap();
                let g = m.guilds.get(&guild).ok_or_else(|| refuse(GONE))?;
                let rank = g.member(me).ok_or_else(|| refuse(NOT_YOURS))?.rank;
                may(rank, what, left((limits.share)(rank), m.guild_used(guild, me, dawn(now))))?;
                let (from, to) = if put { (me, guild) } else { (guild, me) };
                let short = || refuse(if put { TOO_FEW } else { NOT_THERE });
                let room = !put || m.guild_places(guild) < limits.ladder.at(g.renown).places;
                let (kind, name, amount) = match &what.goods {
                    Goods::Chits { amount } => {
                        let purse = m.chits.entry(from).or_insert(0);
                        if *purse < *amount {
                            return Err(short());
                        }
                        *purse -= amount;
                        *m.chits.entry(to).or_insert(0) += amount;
                        ("chits".to_string(), None, *amount)
                    }
                    Goods::Item { kind, amount } => {
                        let (from, to) = ((from, kind.clone()), (to, kind.clone()));
                        let have = m.vault_items.get(&from).copied().unwrap_or(0);
                        if have < *amount {
                            return Err(short());
                        }
                        if !room && !m.vault_items.contains_key(&to) {
                            return Err(refuse(FULL));
                        }
                        if have == *amount {
                            m.vault_items.remove(&from);
                        } else {
                            m.vault_items.insert(from, have - amount);
                        }
                        *m.vault_items.entry(to).or_insert(0) += amount;
                        (kind.clone(), None, i64::from(*amount))
                    }
                    Goods::Gear { .. } => {
                        let g = piece.and_then(|id| m.gear.get_mut(&id)).filter(|g| g.owner_player_id == from);
                        let g = g.ok_or_else(|| refuse("That piece is not there any more."))?;
                        if let (true, Some(why)) = (put, kept(&g.to_row())) {
                            return Err(refuse(why));
                        }
                        if !room {
                            return Err(refuse(FULL));
                        }
                        g.owner_player_id = to;
                        g.equipped_hero_slot = None;
                        ("gear".to_string(), Some(g.name.clone()), 1)
                    }
                };
                let entry = entry(&kind, name, amount, m.chits.get(&guild).copied().unwrap_or(0));
                m.guild_ledger.push(Line { guild, who: me, entry });
            }
        }
        Ok(())
    }

    /// What a guild holds, and what `me` may still take today.
    pub async fn guild_stores(&self, me: Uuid, guild: Uuid, limits: &Limits<'_>) -> Result<Held, DbError> {
        self.settle_bounties(guild, Utc::now()).await?;
        let g = self.guild(guild).await?.ok_or_else(|| refuse(GONE))?;
        let rank = g.member(me).ok_or_else(|| refuse(NOT_YOURS))?.rank;
        let today = dawn(Utc::now());
        let (chits, items, gear, used) = match &self.backend {
            Backend::Pg(pool) => {
                let db = &mut *pool.acquire().await?;
                let items = sqlx::query_as("SELECT item_kind, quantity FROM guild_items WHERE guild_id = $1 ORDER BY item_kind")
                    .bind(guild)
                    .fetch_all(&mut *db)
                    .await?;
                let gear = sqlx::query("SELECT * FROM gear WHERE guild_id = $1 ORDER BY name, gear_id")
                    .bind(guild)
                    .fetch_all(&mut *db)
                    .await?;
                (weight(db, guild).await?.0, items, gear.iter().map(row_to_gear).collect(), used(db, guild, me, today).await?)
            }
            Backend::Mem(m) => {
                let used = m.lock().unwrap().guild_used(guild, me, today);
                let (chits, items) = self.get_vault(guild).await?;
                (chits, items, self.get_gear(guild).await?, used)
            }
        };
        Ok(Held { places: limits.ladder.at(g.renown).places, chits, items, gear, left: left((limits.share)(rank), used) })
    }

    /// A page of a guild's ledger, newest first: the lines older than `before`.
    pub async fn guild_ledger(&self, me: Uuid, guild: Uuid, before: Option<Uuid>) -> Result<Vec<Entry>, DbError> {
        let g = self.guild(guild).await?.ok_or_else(|| refuse(GONE))?;
        g.member(me).ok_or_else(|| refuse(NOT_YOURS))?;
        match &self.backend {
            Backend::Pg(pool) => {
                let rows = sqlx::query(
                    "SELECT * FROM guild_ledger WHERE guild_id = $1 AND ($2::uuid IS NULL OR entry_id < $2)
                     ORDER BY entry_id DESC LIMIT $3",
                )
                .bind(guild)
                .bind(before)
                .bind(LEDGER_PAGE as i64)
                .fetch_all(pool)
                .await?;
                Ok(rows
                    .iter()
                    .map(|r| Entry {
                        id: r.get::<Uuid, _>("entry_id").to_string(),
                        who: r.get("username"),
                        way: if r.get("taken") { Way::Take } else { Way::Put },
                        kind: r.get("kind"),
                        name: r.get("name"),
                        amount: r.get("amount"),
                        chits_after: r.get("chits_after"),
                        at: r.get("at_ms"),
                        bounty: r.get("bounty"),
                    })
                    .collect())
            }
            Backend::Mem(m) => {
                let before = before.map(|b| b.to_string());
                let m = m.lock().unwrap();
                let mine = m.guild_ledger.iter().rev().filter(|l| l.guild == guild).map(|l| &l.entry);
                let older = mine.filter(|e| before.as_ref().is_none_or(|b| e.id < *b));
                Ok(older.take(LEDGER_PAGE).cloned().collect())
            }
        }
    }
}

pub(super) async fn write_line(db: &mut PgConnection, guild: Uuid, who: Uuid, e: &Entry) -> Result<(), DbError> {
    sqlx::query(
        "INSERT INTO guild_ledger
           (entry_id, guild_id, player_id, username, taken, kind, name, amount, chits_after, at_ms, bounty)
         VALUES ($1::uuid, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
    )
    .bind(&e.id)
    .bind(guild)
    .bind(who)
    .bind(&e.who)
    .bind(e.way == Way::Take)
    .bind(&e.kind)
    .bind(&e.name)
    .bind(e.amount)
    .bind(e.chits_after)
    .bind(e.at)
    .bind(e.bounty)
    .execute(db)
    .await?;
    Ok(())
}

/// What `who` has taken since `since`. Read from the ledger, so leaving and coming back does not
/// start a day again.
pub(super) async fn used(db: &mut PgConnection, guild: Uuid, who: Uuid, since: i64) -> Result<Share, DbError> {
    let (chits, items) = sqlx::query_as(
        "SELECT coalesce(sum(amount) FILTER (WHERE kind = 'chits'), 0)::bigint,
                coalesce(sum(amount) FILTER (WHERE kind <> 'chits'), 0)::bigint
         FROM guild_ledger WHERE guild_id = $1 AND player_id = $2 AND taken AND at_ms >= $3",
    )
    .bind(guild)
    .bind(who)
    .bind(since)
    .fetch_one(db)
    .await?;
    Ok(Share { chits, items })
}

/// A guild's chits, and how many places are in use.
pub(super) async fn weight(db: &mut PgConnection, guild: Uuid) -> Result<(i64, i64), DbError> {
    Ok(sqlx::query_as(
        "SELECT chits, (SELECT count(*) FROM guild_items i WHERE i.guild_id = g.guild_id)
                     + (SELECT count(*) FROM gear e WHERE e.guild_id = g.guild_id)
         FROM guilds g WHERE guild_id = $1",
    )
    .bind(guild)
    .fetch_one(db)
    .await?)
}

impl Mem {
    pub(super) fn guild_places(&self, guild: Uuid) -> usize {
        self.vault_items.keys().filter(|(p, _)| *p == guild).count()
            + self.gear.values().filter(|g| g.owner_player_id == guild).count()
    }

    pub(super) fn guild_used(&self, guild: Uuid, who: Uuid, since: i64) -> Share {
        let mine = self.guild_ledger.iter().filter(|l| l.guild == guild && l.who == who);
        let mut used = Share::default();
        for e in mine.map(|l| &l.entry).filter(|e| e.way == Way::Take && e.at >= since) {
            *if e.kind == "chits" { &mut used.chits } else { &mut used.items } += e.amount;
        }
        used
    }
}
