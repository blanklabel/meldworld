//! SOC-9: materials a guild pays its members for. Posting sets the chits aside, bringing some
//! pays for exactly that many, and what nobody earned goes back when a bounty ends. A bounty is
//! gone once it is over; the guild's ledger keeps what happened.

use chrono::{DateTime, Utc};
use meld_proto::guilds::{Bounty, Deal, Entry, Rank, Right, Share, Way, BOUNTY_MOST, BOUNTY_PAY_MOST};
use sqlx::{PgConnection, Row};
use uuid::Uuid;

use super::guild_stores::{dawn, left, used, weight, write_line, Limits, Line, FULL, GONE, NOT_THERE, NOT_YOURS, TOO_FEW};
use super::guilds::{read_guild, refuse};
use super::{Backend, Db, DbError, Mem};

pub struct Terms {
    /// How many a guild may have up at once.
    pub at_once: usize,
    pub days: i64,
}

pub(super) struct Order {
    pub(super) guild: Uuid,
    id: Uuid,
    who: Uuid,
    what: Bounty,
}

const OVER: &str = "That bounty is over.";

/// The chits a new bounty sets aside.
fn post(rank: Rank, left: Option<Share>, up: usize, terms: &Terms, kind: &str, amount: i32, pay: i64) -> Result<i64, DbError> {
    if !rank.may(Right::Post) {
        return Err(refuse("Only officers can post bounties."));
    }
    if !meld_proto::materials::is_material(kind) {
        return Err(refuse("Nobody could bring that."));
    }
    if !(1..=BOUNTY_MOST).contains(&amount) || !(1..=BOUNTY_PAY_MOST).contains(&pay) {
        return Err(refuse("Choose how many, and what each is worth."));
    }
    if up >= terms.at_once {
        return Err(refuse(format!("A guild can have {} bounties up. End one first.", terms.at_once)));
    }
    let total = i64::from(amount) * pay;
    match left {
        Some(l) if l.chits < total => Err(refuse(format!("Your rank can use {} more chits today.", l.chits))),
        _ => Ok(total),
    }
}

/// The chits owed for bringing `amount`.
fn bring(rank: Rank, b: &Bounty, amount: i32) -> Result<i64, DbError> {
    if !rank.may(Right::Put) {
        return Err(refuse("Your rank can't do that."));
    }
    if !(1..=b.wanted()).contains(&amount) {
        return Err(refuse(format!("{} more are wanted.", b.wanted())));
    }
    Ok(i64::from(amount) * b.pay)
}

fn line(who: &str, way: Way, kind: &str, amount: i64, paid: i64, chits_after: i64, now: DateTime<Utc>) -> Entry {
    Entry {
        id: Uuid::now_v7().to_string(),
        who: who.into(),
        way,
        kind: kind.into(),
        name: None,
        amount,
        chits_after,
        at: now.timestamp_millis(),
        bounty: Some(paid),
    }
}

impl Order {
    fn unearned(&self) -> i64 {
        i64::from(self.what.wanted()) * self.what.pay
    }
}

impl Db {
    pub(super) async fn migrate_guild_bounties(&self) -> Result<(), DbError> {
        let Backend::Pg(pool) = &self.backend else { return Ok(()) };
        for q in [
            "CREATE TABLE IF NOT EXISTS guild_bounties (
                bounty_id UUID PRIMARY KEY,
                guild_id  UUID NOT NULL REFERENCES guilds(guild_id),
                player_id UUID NOT NULL REFERENCES players(player_id),
                username  TEXT NOT NULL,
                item_kind TEXT NOT NULL,
                amount    INTEGER NOT NULL,
                brought   INTEGER NOT NULL DEFAULT 0,
                pay       BIGINT NOT NULL,
                ends_ms   BIGINT NOT NULL
            )",
            "CREATE INDEX IF NOT EXISTS guild_bounties_guild ON guild_bounties (guild_id)",
        ] {
            sqlx::query(q).execute(pool).await?;
        }
        Ok(())
    }

    /// What a guild will pay for now, the oldest first.
    pub async fn guild_bounties(&self, guild: Uuid) -> Result<Vec<Bounty>, DbError> {
        self.settle_bounties(guild, Utc::now()).await?;
        match &self.backend {
            Backend::Pg(pool) => {
                let up = standing(&mut *pool.acquire().await?, guild).await?;
                Ok(up.into_iter().map(|o| o.what).collect())
            }
            Backend::Mem(m) => {
                let m = m.lock().unwrap();
                Ok(m.guild_bounties.iter().filter(|o| o.guild == guild).map(|o| o.what.clone()).collect())
            }
        }
    }

    /// Give back what was set aside for bounties that ran out before `now`.
    pub async fn settle_bounties(&self, guild: Uuid, now: DateTime<Utc>) -> Result<(), DbError> {
        let late = |o: &Order| o.what.ends_at <= now.timestamp_millis();
        match &self.backend {
            Backend::Pg(pool) => {
                if !standing(&mut *pool.acquire().await?, guild).await?.iter().any(late) {
                    return Ok(());
                }
                let mut tx = pool.begin().await?;
                if read_guild(&mut tx, guild, true).await?.is_some() {
                    for o in standing(&mut tx, guild).await?.iter().filter(|o| late(o)) {
                        end(&mut tx, o, (o.who, &o.what.by), now).await?;
                    }
                }
                tx.commit().await?;
            }
            Backend::Mem(m) => {
                let m = &mut *m.lock().unwrap();
                while let Some(i) = m.guild_bounties.iter().position(|o| o.guild == guild && late(o)) {
                    let o = m.guild_bounties.remove(i);
                    m.end_bounty(&o, (o.who, &o.what.by), now);
                }
            }
        }
        Ok(())
    }

    pub async fn deal(&self, by: (Uuid, &str), guild: Uuid, what: &Deal, limits: &Limits<'_>, terms: &Terms) -> Result<(), DbError> {
        let (me, my_name) = by;
        let now = Utc::now();
        self.settle_bounties(guild, now).await?;
        let new = |kind: &str, amount: i32, pay: i64| {
            let id = Uuid::now_v7();
            Order {
                guild,
                id,
                who: me,
                what: Bounty {
                    id: id.to_string(),
                    by: my_name.into(),
                    kind: kind.into(),
                    amount,
                    brought: 0,
                    pay,
                    ends_at: (now + chrono::Duration::days(terms.days)).timestamp_millis(),
                },
            }
        };
        match &self.backend {
            Backend::Pg(pool) => {
                let mut tx = pool.begin().await?;
                let g = read_guild(&mut tx, guild, true).await?.ok_or_else(|| refuse(GONE))?;
                let rank = g.member(me).ok_or_else(|| refuse(NOT_YOURS))?.rank;
                let up = standing(&mut tx, guild).await?;
                let find = |id: &str| up.iter().find(|o| o.what.id == *id).ok_or_else(|| refuse(OVER));
                match what {
                    Deal::Post { kind, amount, pay } => {
                        let left = left((limits.share)(rank), used(&mut tx, guild, me, dawn(now)).await?);
                        let total = post(rank, left, up.len(), terms, kind, *amount, *pay)?;
                        let done = sqlx::query("UPDATE guilds SET chits = chits - $2 WHERE guild_id = $1 AND chits >= $2")
                            .bind(guild)
                            .bind(total)
                            .execute(&mut *tx)
                            .await?;
                        if done.rows_affected() == 0 {
                            return Err(refuse(NOT_THERE));
                        }
                        let o = new(kind, *amount, *pay);
                        sqlx::query(
                            "INSERT INTO guild_bounties (bounty_id, guild_id, player_id, username, item_kind, amount, pay, ends_ms)
                             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
                        )
                        .bind(o.id)
                        .bind(guild)
                        .bind(me)
                        .bind(my_name)
                        .bind(kind)
                        .bind(amount)
                        .bind(pay)
                        .bind(o.what.ends_at)
                        .execute(&mut *tx)
                        .await?;
                        let (chits, _) = weight(&mut tx, guild).await?;
                        write_line(&mut tx, guild, me, &line(my_name, Way::Take, "chits", total, 0, chits, now)).await?;
                    }
                    Deal::Bring { id, amount } => {
                        let o = find(id)?;
                        let paid = bring(rank, &o.what, *amount)?;
                        let kind = &o.what.kind;
                        let (_, had) = weight(&mut tx, guild).await?;
                        let done = sqlx::query(
                            "UPDATE vault_items SET quantity = quantity - $3
                             WHERE player_id = $1 AND item_kind = $2 AND quantity >= $3",
                        )
                        .bind(me)
                        .bind(kind)
                        .bind(amount)
                        .execute(&mut *tx)
                        .await?;
                        if done.rows_affected() == 0 {
                            return Err(refuse(TOO_FEW));
                        }
                        sqlx::query("DELETE FROM vault_items WHERE player_id = $1 AND quantity <= 0").bind(me).execute(&mut *tx).await?;
                        sqlx::query(
                            "INSERT INTO guild_items (guild_id, item_kind, quantity) VALUES ($1, $2, $3)
                             ON CONFLICT (guild_id, item_kind) DO UPDATE SET quantity = guild_items.quantity + $3",
                        )
                        .bind(guild)
                        .bind(kind)
                        .bind(amount)
                        .execute(&mut *tx)
                        .await?;
                        sqlx::query(
                            "INSERT INTO vaults (player_id, chits) VALUES ($1, $2)
                             ON CONFLICT (player_id) DO UPDATE SET chits = vaults.chits + $2",
                        )
                        .bind(me)
                        .bind(paid)
                        .execute(&mut *tx)
                        .await?;
                        sqlx::query("UPDATE guild_bounties SET brought = brought + $2 WHERE bounty_id = $1")
                            .bind(o.id)
                            .bind(amount)
                            .execute(&mut *tx)
                            .await?;
                        sqlx::query("DELETE FROM guild_bounties WHERE bounty_id = $1 AND brought >= amount").bind(o.id).execute(&mut *tx).await?;
                        let (chits, places) = weight(&mut tx, guild).await?;
                        if places > had && places > limits.ladder.at(g.renown).places as i64 {
                            return Err(refuse(FULL));
                        }
                        write_line(&mut tx, guild, me, &line(my_name, Way::Put, kind, i64::from(*amount), paid, chits, now)).await?;
                    }
                    Deal::End { id } => {
                        if !rank.may(Right::Post) {
                            return Err(refuse("Only officers can end bounties."));
                        }
                        end(&mut tx, find(id)?, by, now).await?;
                    }
                }
                tx.commit().await?;
            }
            Backend::Mem(m) => {
                let m = &mut *m.lock().unwrap();
                let g = m.guilds.get(&guild).ok_or_else(|| refuse(GONE))?;
                let rank = g.member(me).ok_or_else(|| refuse(NOT_YOURS))?.rank;
                let places = limits.ladder.at(g.renown).places;
                let find = |m: &Mem, id: &str| {
                    m.guild_bounties.iter().position(|o| o.guild == guild && o.what.id == *id).ok_or_else(|| refuse(OVER))
                };
                match what {
                    Deal::Post { kind, amount, pay } => {
                        let left = left((limits.share)(rank), m.guild_used(guild, me, dawn(now)));
                        let up = m.guild_bounties.iter().filter(|o| o.guild == guild).count();
                        let total = post(rank, left, up, terms, kind, *amount, *pay)?;
                        let purse = m.chits.entry(guild).or_insert(0);
                        if *purse < total {
                            return Err(refuse(NOT_THERE));
                        }
                        *purse -= total;
                        let entry = line(my_name, Way::Take, "chits", total, 0, *purse, now);
                        m.guild_bounties.push(new(kind, *amount, *pay));
                        m.guild_ledger.push(Line { guild, who: me, entry });
                    }
                    Deal::Bring { id, amount } => {
                        let i = find(m, id)?;
                        let paid = bring(rank, &m.guild_bounties[i].what, *amount)?;
                        let kind = m.guild_bounties[i].what.kind.clone();
                        let (mine, ours) = ((me, kind.clone()), (guild, kind.clone()));
                        let have = m.vault_items.get(&mine).copied().unwrap_or(0);
                        if have < *amount {
                            return Err(refuse(TOO_FEW));
                        }
                        if !m.vault_items.contains_key(&ours) && m.guild_places(guild) >= places {
                            return Err(refuse(FULL));
                        }
                        if have == *amount {
                            m.vault_items.remove(&mine);
                        } else {
                            m.vault_items.insert(mine, have - amount);
                        }
                        *m.vault_items.entry(ours).or_insert(0) += amount;
                        *m.chits.entry(me).or_insert(0) += paid;
                        m.guild_bounties[i].what.brought += amount;
                        if m.guild_bounties[i].what.wanted() == 0 {
                            m.guild_bounties.remove(i);
                        }
                        let chits = m.chits.get(&guild).copied().unwrap_or(0);
                        let entry = line(my_name, Way::Put, &kind, i64::from(*amount), paid, chits, now);
                        m.guild_ledger.push(Line { guild, who: me, entry });
                    }
                    Deal::End { id } => {
                        if !rank.may(Right::Post) {
                            return Err(refuse("Only officers can end bounties."));
                        }
                        let i = find(m, id)?;
                        let o = m.guild_bounties.remove(i);
                        m.end_bounty(&o, by, now);
                    }
                }
            }
        }
        Ok(())
    }
}

pub(super) async fn standing(db: &mut PgConnection, guild: Uuid) -> Result<Vec<Order>, DbError> {
    let rows = sqlx::query("SELECT * FROM guild_bounties WHERE guild_id = $1 ORDER BY bounty_id").bind(guild).fetch_all(db).await?;
    Ok(rows
        .iter()
        .map(|r| {
            let id: Uuid = r.get("bounty_id");
            Order {
                guild,
                id,
                who: r.get("player_id"),
                what: Bounty {
                    id: id.to_string(),
                    by: r.get("username"),
                    kind: r.get("item_kind"),
                    amount: r.get("amount"),
                    brought: r.get("brought"),
                    pay: r.get("pay"),
                    ends_at: r.get("ends_ms"),
                },
            }
        })
        .collect())
}

async fn end(db: &mut PgConnection, o: &Order, by: (Uuid, &str), now: DateTime<Utc>) -> Result<(), DbError> {
    sqlx::query("DELETE FROM guild_bounties WHERE bounty_id = $1").bind(o.id).execute(&mut *db).await?;
    sqlx::query("UPDATE guilds SET chits = chits + $2 WHERE guild_id = $1").bind(o.guild).bind(o.unearned()).execute(&mut *db).await?;
    let (chits, _) = weight(db, o.guild).await?;
    write_line(db, o.guild, by.0, &line(by.1, Way::Put, "chits", o.unearned(), 0, chits, now)).await
}

impl Mem {
    fn end_bounty(&mut self, o: &Order, by: (Uuid, &str), now: DateTime<Utc>) {
        let purse = self.chits.entry(o.guild).or_insert(0);
        *purse += o.unearned();
        let entry = line(by.1, Way::Put, "chits", o.unearned(), 0, *purse, now);
        self.guild_ledger.push(Line { guild: o.guild, who: by.0, entry });
    }
}
