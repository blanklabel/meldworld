//! SOC-2: guilds, their members, and who has been invited or has asked.
//!
//! The rules are [`Guild::act`], which knows nothing about storage: each backend reads a guild,
//! runs it and writes the result back as one step, so the two cannot come to differ on a rule.

use chrono::{DateTime, Utc};
use meld_proto::flags::Flag;
use meld_proto::guilds::{Act, Joining, Ladder, Listing, MOTTO_MAX, Rank, Right, Standing, Standings, is_valid_name, is_valid_tag, tidy_name};
use sqlx::{PgConnection, Row};
use uuid::Uuid;

use super::guild_bounties::standing;
use super::guild_stores::weight;
use super::{Backend, Db, DbError};

#[derive(Debug, Clone, PartialEq)]
pub struct Member {
    pub player_id: Uuid,
    pub username: String,
    pub rank: Rank,
    pub joined_at: DateTime<Utc>,
    /// Earned for the guild since they joined it.
    pub renown: i64,
}

/// Somebody on the way in.
#[derive(Debug, Clone, PartialEq)]
pub struct Ask {
    pub player_id: Uuid,
    pub username: String,
    /// Who invited them; `None` when they asked themself.
    pub invited_by: Option<String>,
    pub at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Guild {
    pub id: Uuid,
    pub name: String,
    pub tag: String,
    pub flag: Flag,
    pub motto: String,
    pub joining: Joining,
    pub renown: i64,
    pub members: Vec<Member>,
    pub asks: Vec<Ask>,
}

/// What a guild act came to.
#[derive(Debug, Clone, PartialEq)]
pub struct Acted {
    /// `None` when there is no guild left.
    pub guild: Option<Guild>,
    /// Everybody whose own screen it changes, members or not.
    pub touched: Vec<Uuid>,
}

type Refused = String;

fn no<T>(why: impl Into<String>) -> Result<T, Refused> {
    Err(why.into())
}

const TAKEN: &str = "You are in a guild already.";

impl Guild {
    pub(super) fn member(&self, id: Uuid) -> Option<&Member> {
        self.members.iter().find(|m| m.player_id == id)
    }

    /// Which member or applicant `username` means: whoever spells it that way, or the only one
    /// who does but for its case.
    fn called(&self, username: &str) -> Option<Uuid> {
        let members = self.members.iter().map(|m| (m.player_id, &m.username));
        let all: Vec<(Uuid, &String)> = members
            .chain(self.asks.iter().map(|a| (a.player_id, &a.username)))
            .filter(|(_, n)| n.eq_ignore_ascii_case(username))
            .collect();
        let exact = all.iter().find(|(_, n)| *n == username);
        exact.or(all.first().filter(|_| all.len() == 1)).map(|(id, _)| *id)
    }

    fn everybody(&self) -> Vec<Uuid> {
        self.members.iter().map(|m| m.player_id).chain(self.asks.iter().map(|a| a.player_id)).collect()
    }

    fn admit(&mut self, id: Uuid, username: &str, most: usize, now: DateTime<Utc>) -> Result<(), Refused> {
        if self.members.len() >= most {
            return no(format!("{} is full.", self.name));
        }
        self.asks.retain(|a| a.player_id != id);
        self.members.push(Member { player_id: id, username: username.into(), rank: Rank::Recruit, joined_at: now, renown: 0 });
        Ok(())
    }

    /// Do `act` as `by`. `found` is the player an invitation names, if there is one.
    /// `Ok(false)` means the guild is over.
    fn act(
        &mut self,
        by: (Uuid, &str),
        act: &Act,
        found: Option<(Uuid, String)>,
        most: usize,
        now: DateTime<Utc>,
    ) -> Result<bool, Refused> {
        let (me, my_name) = by;
        let mine = self.member(me).map(|m| m.rank);
        let ask = self.asks.iter().position(|a| a.player_id == me);
        match act {
            Act::Join => {
                if mine.is_some() {
                    return no(TAKEN);
                }
                let invited = ask.is_some_and(|i| self.asks[i].invited_by.is_some());
                match self.joining {
                    _ if invited => self.admit(me, my_name, most, now)?,
                    Joining::Open => self.admit(me, my_name, most, now)?,
                    Joining::Closed => return no(format!("{} takes people by invitation.", self.name)),
                    Joining::Ask if ask.is_some() => return no("You have asked already."),
                    Joining::Ask => {
                        self.asks.push(Ask { player_id: me, username: my_name.into(), invited_by: None, at: now })
                    }
                }
                return Ok(true);
            }
            Act::Leave => {
                match (mine, ask) {
                    (Some(Rank::Leader), _) if self.members.len() > 1 => {
                        return no("Hand the guild to somebody first, or end it.")
                    }
                    (Some(_), _) => self.members.retain(|m| m.player_id != me),
                    (None, Some(i)) => drop(self.asks.remove(i)),
                    (None, None) => return no("You are not in that guild."),
                }
                return Ok(!self.members.is_empty());
            }
            _ => {}
        }

        let Some(mine) = mine else { return no("You are not in that guild.") };
        let need = |right: Right| if mine.may(right) { Ok(()) } else { no("Your rank can't do that.") };
        let named = |username: &str| {
            let id = self.called(username)?;
            self.members.iter().position(|m| m.player_id == id)
        };
        let asking = |username: &str| {
            let id = self.called(username)?;
            self.asks.iter().position(|a| a.player_id == id)
        };
        let below = |i: usize| match self.members[i].rank > mine {
            true => Ok(()),
            false => no(format!("{} does not rank below you.", self.members[i].username)),
        };
        match act {
            Act::Join | Act::Leave => {}
            Act::Invite { username } => {
                need(Right::Invite)?;
                let Some((id, name)) = found else { return no(format!("There is nobody called {username}.")) };
                if self.member(id).is_some() {
                    return no(format!("{name} is in the guild already."));
                }
                match self.asks.iter().position(|a| a.player_id == id) {
                    Some(i) if self.asks[i].invited_by.is_some() => {
                        return no(format!("{name} has been invited already."))
                    }
                    Some(_) if mine.may(Right::Admit) => self.admit(id, &name, most, now)?,
                    Some(_) => return no(format!("{name} has asked to join. An officer can say yes.")),
                    None if self.asks.len() >= most => return no("Too many people are waiting to join already."),
                    None => {
                        self.asks.push(Ask { player_id: id, username: name, invited_by: Some(my_name.into()), at: now })
                    }
                }
            }
            Act::Admit { username } => {
                need(Right::Admit)?;
                match asking(username) {
                    Some(i) if self.asks[i].invited_by.is_none() => {
                        let a = self.asks[i].clone();
                        self.admit(a.player_id, &a.username, most, now)?;
                    }
                    _ => return no(format!("{username} has not asked to join.")),
                }
            }
            Act::Remove { username } => {
                need(Right::Manage)?;
                if let Some(i) = named(username) {
                    below(i)?;
                    self.members.remove(i);
                } else if let Some(i) = asking(username) {
                    self.asks.remove(i);
                } else {
                    return no(format!("{username} is not in the guild."));
                }
            }
            Act::SetRank { username, rank } => {
                need(Right::Manage)?;
                let Some(i) = named(username) else { return no(format!("{username} is not in the guild.")) };
                below(i)?;
                if *rank <= mine {
                    return no("You can only give ranks below your own.");
                }
                self.members[i].rank = *rank;
            }
            Act::HandOver { username } => {
                need(Right::Own)?;
                let Some(i) = named(username) else { return no(format!("{username} is not in the guild.")) };
                if self.members[i].player_id == me {
                    return no("You lead it already.");
                }
                for m in &mut self.members {
                    if m.player_id == me {
                        m.rank = Rank::Officer;
                    }
                }
                self.members[i].rank = Rank::Leader;
            }
            Act::Motto { text } => {
                need(Right::Motto)?;
                self.motto = text.trim().chars().filter(|c| !c.is_control()).take(MOTTO_MAX).collect();
            }
            Act::Flag { flag } => {
                need(Right::Flag)?;
                self.flag = *flag;
            }
            Act::Joining { how } => {
                need(Right::Own)?;
                self.joining = *how;
            }
            Act::Disband => {
                need(Right::Own)?;
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn listing(&self, ladder: &Ladder) -> Listing {
        let growth = ladder.at(self.renown);
        Listing {
            id: self.id.to_string(),
            name: self.name.clone(),
            tag: self.tag.clone(),
            flag: self.flag,
            motto: self.motto.clone(),
            joining: self.joining,
            members: self.members.len(),
            max_members: growth.max_members,
            level: growth.level,
            leader: self.members.iter().find(|m| m.rank == Rank::Leader).map(|m| m.username.clone()).unwrap_or_default(),
        }
    }
}

pub(super) fn refuse(why: impl Into<String>) -> DbError {
    DbError::Refused(why.into())
}

/// Most guilds the registry reads out at once.
const LISTED: usize = 100;

impl Db {
    pub(super) async fn migrate_guilds(&self) -> Result<(), DbError> {
        let Backend::Pg(pool) = &self.backend else { return Ok(()) };
        for q in [
            "CREATE TABLE IF NOT EXISTS guilds (
                guild_id   UUID PRIMARY KEY,
                name       TEXT NOT NULL,
                tag        TEXT NOT NULL,
                motto      TEXT NOT NULL DEFAULT '',
                joining    TEXT NOT NULL,
                founded_at TIMESTAMPTZ NOT NULL DEFAULT now()
            )",
            "ALTER TABLE guilds ADD COLUMN IF NOT EXISTS flag TEXT NOT NULL DEFAULT ''",
            "ALTER TABLE guilds ADD COLUMN IF NOT EXISTS renown BIGINT NOT NULL DEFAULT 0",
            "CREATE UNIQUE INDEX IF NOT EXISTS guilds_name ON guilds (lower(name))",
            "CREATE UNIQUE INDEX IF NOT EXISTS guilds_tag ON guilds (lower(tag))",
            // One guild to a player is this key and nothing else, so two joins at once cannot both land.
            "CREATE TABLE IF NOT EXISTS guild_members (
                player_id UUID PRIMARY KEY REFERENCES players(player_id),
                guild_id  UUID NOT NULL REFERENCES guilds(guild_id) ON DELETE CASCADE,
                rank      TEXT NOT NULL,
                joined_at TIMESTAMPTZ NOT NULL
            )",
            "ALTER TABLE guild_members ADD COLUMN IF NOT EXISTS renown BIGINT NOT NULL DEFAULT 0",
            "CREATE INDEX IF NOT EXISTS guild_members_guild ON guild_members (guild_id)",
            "CREATE TABLE IF NOT EXISTS guild_asks (
                guild_id   UUID NOT NULL REFERENCES guilds(guild_id) ON DELETE CASCADE,
                player_id  UUID NOT NULL REFERENCES players(player_id),
                invited_by TEXT,
                asked_at   TIMESTAMPTZ NOT NULL,
                PRIMARY KEY (guild_id, player_id)
            )",
            "CREATE INDEX IF NOT EXISTS guild_asks_player ON guild_asks (player_id)",
            "CREATE TABLE IF NOT EXISTS guild_seasons (
                season     INTEGER NOT NULL,
                guild_id   UUID NOT NULL REFERENCES guilds(guild_id) ON DELETE CASCADE,
                renown     BIGINT NOT NULL,
                reached_at TIMESTAMPTZ NOT NULL DEFAULT now(),
                PRIMARY KEY (season, guild_id)
            )",
        ] {
            sqlx::query(q).execute(pool).await?;
        }
        Ok(())
    }

    /// Found a guild led by `by`, for `cost` chits. The name, the tag and the money go together
    /// or not at all.
    pub async fn found_guild(&self, by: (Uuid, &str), name: &str, tag: &str, cost: i64) -> Result<Guild, DbError> {
        let name = tidy_name(name);
        if !is_valid_name(&name) {
            return Err(refuse("A guild's name is 3 to 24 letters, digits and spaces."));
        }
        if !is_valid_tag(tag) {
            return Err(refuse("A guild's tag is 2 to 5 letters and digits."));
        }
        let now = Utc::now();
        let (id, username) = by;
        let new = Uuid::now_v7();
        let guild = Guild {
            id: new,
            name,
            tag: tag.into(),
            flag: Flag::of(new.as_u128()),
            motto: String::new(),
            joining: Joining::default(),
            renown: 0,
            members: vec![Member {
                player_id: id,
                username: username.into(),
                rank: Rank::Leader,
                joined_at: now,
                renown: 0,
            }],
            asks: Vec::new(),
        };
        let poor = || refuse(format!("Founding a guild costs {cost} chits."));
        let name_taken = || refuse(format!("There is a guild called {} already.", guild.name));
        let tag_taken = || refuse(format!("The tag {} is taken.", guild.tag));
        match &self.backend {
            Backend::Pg(pool) => {
                let mut tx = pool.begin().await?;
                let made = sqlx::query("INSERT INTO guilds (guild_id, name, tag, joining) VALUES ($1, $2, $3, $4)")
                    .bind(guild.id)
                    .bind(&guild.name)
                    .bind(&guild.tag)
                    .bind(guild.joining.key())
                    .execute(&mut *tx)
                    .await;
                match made {
                    Err(sqlx::Error::Database(e)) if e.constraint() == Some("guilds_name") => return Err(name_taken()),
                    Err(sqlx::Error::Database(e)) if e.constraint() == Some("guilds_tag") => return Err(tag_taken()),
                    made => made?,
                };
                write_people(&mut tx, &guild, &[]).await?;
                let paid = sqlx::query("UPDATE vaults SET chits = chits - $2 WHERE player_id = $1 AND chits >= $2")
                    .bind(id)
                    .bind(cost)
                    .execute(&mut *tx)
                    .await?;
                if cost > 0 && paid.rows_affected() == 0 {
                    return Err(poor());
                }
                forget_asks(&mut tx, id, None).await?;
                tx.commit().await?;
            }
            Backend::Mem(m) => {
                let mut m = m.lock().unwrap();
                if m.guilds.values().any(|g| g.member(id).is_some()) {
                    return Err(refuse(TAKEN));
                }
                if m.guilds.values().any(|g| g.name.eq_ignore_ascii_case(&guild.name)) {
                    return Err(name_taken());
                }
                if m.guilds.values().any(|g| g.tag.eq_ignore_ascii_case(&guild.tag)) {
                    return Err(tag_taken());
                }
                let purse = m.chits.entry(id).or_insert(0);
                if *purse < cost {
                    return Err(poor());
                }
                *purse -= cost;
                for g in m.guilds.values_mut() {
                    g.asks.retain(|a| a.player_id != id);
                }
                m.guilds.insert(guild.id, guild.clone());
            }
        }
        Ok(guild)
    }

    pub async fn act_on_guild(
        &self,
        by: (Uuid, &str),
        guild: Uuid,
        act: &Act,
        ladder: &Ladder,
    ) -> Result<Acted, DbError> {
        let found = match act {
            Act::Invite { username } => self.player_called(username).await?,
            _ => None,
        };
        let gone = || refuse("That guild is no more.");
        let now = Utc::now();
        match &self.backend {
            Backend::Pg(pool) => {
                let mut tx = pool.begin().await?;
                let mut g = read_guild(&mut tx, guild, true).await?.ok_or_else(gone)?;
                let was = g.clone();
                let most = ladder.at(g.renown).max_members;
                let lives = g.act(by, act, found, most, now).map_err(DbError::Refused)?;
                if lives {
                    sqlx::query("UPDATE guilds SET motto = $2, joining = $3, flag = $4 WHERE guild_id = $1")
                        .bind(g.id)
                        .bind(&g.motto)
                        .bind(g.joining.key())
                        .bind(g.flag.code())
                        .execute(&mut *tx)
                        .await?;
                    write_people(&mut tx, &g, &was.asks).await?;
                    for m in g.members.iter().filter(|m| was.member(m.player_id).is_none()) {
                        forget_asks(&mut tx, m.player_id, Some(g.id)).await?;
                    }
                } else {
                    if weight(&mut tx, g.id).await? != (0, 0) {
                        return Err(refuse(HOLDS));
                    }
                    if !standing(&mut tx, g.id).await?.is_empty() {
                        return Err(refuse(OWES));
                    }
                    sqlx::query("DELETE FROM guilds WHERE guild_id = $1").bind(g.id).execute(&mut *tx).await?;
                }
                tx.commit().await?;
                Ok(acted(was, g, lives))
            }
            Backend::Mem(m) => {
                let mut m = m.lock().unwrap();
                let was = m.guilds.get(&guild).cloned().ok_or_else(gone)?;
                let mut g = was.clone();
                let most = ladder.at(g.renown).max_members;
                let lives = g.act(by, act, found, most, now).map_err(DbError::Refused)?;
                if !lives && (m.guild_places(guild) > 0 || m.chits.get(&guild).is_some_and(|c| *c > 0)) {
                    return Err(refuse(HOLDS));
                }
                if !lives && m.guild_bounties.iter().any(|b| b.guild == guild) {
                    return Err(refuse(OWES));
                }
                let new: Vec<Uuid> =
                    g.members.iter().map(|p| p.player_id).filter(|p| was.member(*p).is_none()).collect();
                let elsewhere = |p: &Uuid| m.guilds.values().any(|o| o.id != guild && o.member(*p).is_some());
                if new.iter().any(elsewhere) {
                    return Err(refuse(ELSEWHERE));
                }
                for o in m.guilds.values_mut() {
                    o.asks.retain(|a| !new.contains(&a.player_id));
                }
                if lives {
                    m.guilds.insert(guild, g.clone());
                } else {
                    m.guilds.remove(&guild);
                }
                Ok(acted(was, g, lives))
            }
        }
    }

    /// Add what `player` has earned to the guild they are in, for good and for `season`. `false`
    /// if they are in none.
    pub async fn earn_renown(&self, player: Uuid, season: i32, renown: i64) -> Result<bool, DbError> {
        match &self.backend {
            Backend::Pg(pool) => {
                let mut tx = pool.begin().await?;
                // The guild before the member, as an act on a guild locks them, or the two could deadlock.
                let guild: Option<Uuid> = sqlx::query_scalar(
                    "UPDATE guilds SET renown = renown + $2
                     WHERE guild_id = (SELECT guild_id FROM guild_members WHERE player_id = $1)
                     RETURNING guild_id",
                )
                .bind(player)
                .bind(renown)
                .fetch_optional(&mut *tx)
                .await?;
                let theirs =
                    sqlx::query("UPDATE guild_members SET renown = renown + $3 WHERE player_id = $1 AND guild_id = $2")
                        .bind(player)
                        .bind(guild)
                        .bind(renown)
                        .execute(&mut *tx)
                        .await?;
                if theirs.rows_affected() == 0 {
                    return Ok(false);
                }
                sqlx::query(
                    "INSERT INTO guild_seasons (season, guild_id, renown) VALUES ($1, $2, $3)
                     ON CONFLICT (season, guild_id) DO UPDATE
                       SET renown = guild_seasons.renown + $3, reached_at = now()",
                )
                .bind(season)
                .bind(guild)
                .bind(renown)
                .execute(&mut *tx)
                .await?;
                tx.commit().await?;
                Ok(true)
            }
            Backend::Mem(m) => {
                let m = &mut *m.lock().unwrap();
                for g in m.guilds.values_mut() {
                    if let Some(p) = g.members.iter_mut().find(|p| p.player_id == player) {
                        p.renown += renown;
                        g.renown += renown;
                        let earned = m.guild_seasons.entry((season, g.id)).or_insert((0, Utc::now()));
                        *earned = (earned.0 + renown, Utc::now());
                        return Ok(true);
                    }
                }
                Ok(false)
            }
        }
    }

    pub async fn guild(&self, id: Uuid) -> Result<Option<Guild>, DbError> {
        match &self.backend {
            Backend::Pg(pool) => read_guild(&mut *pool.acquire().await?, id, false).await,
            Backend::Mem(m) => Ok(m.lock().unwrap().guilds.get(&id).cloned()),
        }
    }

    /// The guild a player is in, and the ones they have been invited to or have asked to join.
    pub async fn guilds_of(&self, player: Uuid) -> Result<(Option<Uuid>, Vec<(Guild, Ask)>), DbError> {
        match &self.backend {
            Backend::Pg(pool) => {
                let mine = sqlx::query_scalar("SELECT guild_id FROM guild_members WHERE player_id = $1")
                    .bind(player)
                    .fetch_optional(pool)
                    .await?;
                let ids: Vec<Uuid> =
                    sqlx::query_scalar("SELECT guild_id FROM guild_asks WHERE player_id = $1 ORDER BY asked_at")
                        .bind(player)
                        .fetch_all(pool)
                        .await?;
                let mut asks = Vec::new();
                for id in ids {
                    let g = read_guild(&mut *pool.acquire().await?, id, false).await?;
                    asks.extend(g.and_then(|g| own_ask(&g, player)));
                }
                Ok((mine, asks))
            }
            Backend::Mem(m) => {
                let m = m.lock().unwrap();
                let mine = m.guilds.values().find(|g| g.member(player).is_some()).map(|g| g.id);
                let mut asks: Vec<_> = m.guilds.values().filter_map(|g| own_ask(g, player)).collect();
                asks.sort_by_key(|(_, a)| a.at);
                Ok((mine, asks))
            }
        }
    }

    /// The registry, the most renowned first.
    pub async fn list_guilds(&self, ladder: &Ladder) -> Result<Vec<Listing>, DbError> {
        match &self.backend {
            Backend::Pg(pool) => {
                let rows = sqlx::query(
                    "SELECT g.guild_id, g.name, g.tag, g.flag, g.motto, g.joining, g.renown, count(*) AS members,
                            max(p.username) FILTER (WHERE m.rank = 'leader') AS leader
                     FROM guilds g
                     JOIN guild_members m USING (guild_id)
                     JOIN players p ON p.player_id = m.player_id
                     GROUP BY g.guild_id
                     ORDER BY g.renown DESC, members DESC, lower(g.name)
                     LIMIT $1",
                )
                .bind(LISTED as i64)
                .fetch_all(pool)
                .await?;
                Ok(rows.iter().map(|r| listed(r, ladder)).collect())
            }
            Backend::Mem(m) => {
                let m = m.lock().unwrap();
                let mut all: Vec<&Guild> = m.guilds.values().collect();
                all.sort_by_key(|g| (std::cmp::Reverse((g.renown, g.members.len())), g.name.to_lowercase()));
                Ok(all.into_iter().take(LISTED).map(|g| g.listing(ladder)).collect())
            }
        }
    }

    /// A season's guilds by what their members earned in it, whoever got there first ahead on a
    /// tie, and where the guild `player` is in stands however far down.
    pub async fn guild_board(
        &self,
        season: i32,
        limit: i64,
        player: Option<Uuid>,
        ladder: &Ladder,
    ) -> Result<Standings, DbError> {
        let all: Vec<(Standing, bool)> = match &self.backend {
            Backend::Pg(pool) => sqlx::query(
                "SELECT g.guild_id, g.name, g.tag, g.flag, g.motto, g.joining, g.renown, count(*) AS members,
                        max(p.username) FILTER (WHERE m.rank = 'leader') AS leader,
                        s.place, s.earned, coalesce(bool_or(m.player_id = $3), false) AS yours
                 FROM (SELECT guild_id, renown AS earned,
                              row_number() OVER (ORDER BY renown DESC, reached_at, guild_id) AS place
                       FROM guild_seasons WHERE season = $1) s
                 JOIN guilds g ON g.guild_id = s.guild_id
                 JOIN guild_members m ON m.guild_id = g.guild_id
                 JOIN players p ON p.player_id = m.player_id
                 WHERE s.place <= $2 OR g.guild_id = (SELECT guild_id FROM guild_members WHERE player_id = $3)
                 GROUP BY g.guild_id, s.place, s.earned
                 ORDER BY s.place",
            )
            .bind(season)
            .bind(limit)
            .bind(player)
            .fetch_all(pool)
            .await?
            .iter()
            .map(|r| {
                let stands = Standing { rank: r.get("place"), renown: r.get("earned"), guild: listed(r, ladder) };
                (stands, r.get("yours"))
            })
            .collect(),
            Backend::Mem(m) => {
                let m = m.lock().unwrap();
                let mut rows: Vec<_> = m
                    .guild_seasons
                    .iter()
                    .filter(|((s, _), _)| *s == season)
                    .filter_map(|((_, id), (earned, at))| Some((*earned, *at, m.guilds.get(id)?)))
                    .collect();
                rows.sort_by_key(|(earned, at, g)| (std::cmp::Reverse(*earned), *at, g.id));
                rows.into_iter()
                    .zip(1..)
                    .map(|((renown, _, g), rank)| {
                        let yours = player.is_some_and(|p| g.member(p).is_some());
                        (Standing { rank, renown, guild: g.listing(ladder) }, yours)
                    })
                    .collect()
            }
        };
        Ok(Standings {
            yours: all.iter().find(|(_, yours)| *yours).map(|(s, _)| s.clone()),
            entries: all.into_iter().map(|(s, _)| s).filter(|s| s.rank <= limit).collect(),
        })
    }

    /// Whoever goes by `username`: exactly, or whatever its case if only one does.
    pub async fn player_called(&self, username: &str) -> Result<Option<(Uuid, String)>, DbError> {
        let all: Vec<(Uuid, String)> = match &self.backend {
            Backend::Pg(pool) => {
                sqlx::query_as("SELECT player_id, username FROM players WHERE lower(username) = lower($1)")
                    .bind(username)
                    .fetch_all(pool)
                    .await?
            }
            Backend::Mem(m) => m
                .lock()
                .unwrap()
                .players
                .iter()
                .filter(|(_, p)| p.username.eq_ignore_ascii_case(username))
                .map(|(id, p)| (*id, p.username.clone()))
                .collect(),
        };
        let exact = all.iter().find(|(_, n)| n == username).cloned();
        Ok(exact.or_else(|| (all.len() == 1).then(|| all[0].clone())))
    }
}

const HOLDS: &str = "Empty the guild's storage first.";
const OWES: &str = "End the guild's bounties first.";
const ELSEWHERE: &str = "They have joined another guild.";

fn kept_flag(guild: Uuid, code: &str) -> Flag {
    Flag::from_code(code).unwrap_or_else(|| Flag::of(guild.as_u128()))
}

fn listed(r: &sqlx::postgres::PgRow, ladder: &Ladder) -> Listing {
    let growth = ladder.at(r.get("renown"));
    Listing {
        id: r.get::<Uuid, _>("guild_id").to_string(),
        name: r.get("name"),
        tag: r.get("tag"),
        flag: kept_flag(r.get("guild_id"), r.get("flag")),
        motto: r.get("motto"),
        joining: Joining::from_key(r.get("joining")).unwrap_or_default(),
        members: r.get::<i64, _>("members") as usize,
        max_members: growth.max_members,
        level: growth.level,
        leader: r.get::<Option<String>, _>("leader").unwrap_or_default(),
    }
}

fn own_ask(g: &Guild, player: Uuid) -> Option<(Guild, Ask)> {
    g.asks.iter().find(|a| a.player_id == player).map(|a| (g.clone(), a.clone()))
}

fn acted(was: Guild, g: Guild, lives: bool) -> Acted {
    let mut touched = was.everybody();
    touched.extend(g.everybody());
    touched.sort();
    touched.dedup();
    Acted { guild: lives.then_some(g), touched }
}

pub(super) async fn read_guild(db: &mut PgConnection, id: Uuid, lock: bool) -> Result<Option<Guild>, DbError> {
    let q = if lock {
        "SELECT name, tag, flag, motto, joining, renown FROM guilds WHERE guild_id = $1 FOR UPDATE"
    } else {
        "SELECT name, tag, flag, motto, joining, renown FROM guilds WHERE guild_id = $1"
    };
    let Some(row) = sqlx::query(q).bind(id).fetch_optional(&mut *db).await? else { return Ok(None) };
    let members = sqlx::query(
        "SELECT m.player_id, p.username, m.rank, m.joined_at, m.renown FROM guild_members m
         JOIN players p USING (player_id) WHERE m.guild_id = $1 ORDER BY m.joined_at, p.username",
    )
    .bind(id)
    .fetch_all(&mut *db)
    .await?;
    let asks = sqlx::query(
        "SELECT a.player_id, p.username, a.invited_by, a.asked_at FROM guild_asks a
         JOIN players p USING (player_id) WHERE a.guild_id = $1 ORDER BY a.asked_at, p.username",
    )
    .bind(id)
    .fetch_all(&mut *db)
    .await?;
    Ok(Some(Guild {
        id,
        name: row.get("name"),
        tag: row.get("tag"),
        flag: kept_flag(id, row.get("flag")),
        motto: row.get("motto"),
        joining: Joining::from_key(row.get("joining")).unwrap_or_default(),
        renown: row.get("renown"),
        members: members
            .iter()
            .map(|r| Member {
                player_id: r.get("player_id"),
                username: r.get("username"),
                rank: Rank::from_key(r.get("rank")).unwrap_or(Rank::Recruit),
                joined_at: r.get("joined_at"),
                renown: r.get("renown"),
            })
            .collect(),
        asks: asks
            .iter()
            .map(|r| Ask {
                player_id: r.get("player_id"),
                username: r.get("username"),
                invited_by: r.get("invited_by"),
                at: r.get("asked_at"),
            })
            .collect(),
    }))
}

/// Make the stored members and asks the ones `g` has. Only the asks that differ from `was` are
/// touched: joining one guild takes back what was asked of the others without locking them.
async fn write_people(db: &mut PgConnection, g: &Guild, was: &[Ask]) -> Result<(), DbError> {
    let ids: Vec<Uuid> = g.members.iter().map(|m| m.player_id).collect();
    sqlx::query("DELETE FROM guild_members WHERE guild_id = $1 AND player_id <> ALL($2)")
        .bind(g.id)
        .bind(&ids)
        .execute(&mut *db)
        .await?;
    for m in &g.members {
        let kept = sqlx::query(
            "INSERT INTO guild_members (player_id, guild_id, rank, joined_at) VALUES ($1, $2, $3, $4)
             ON CONFLICT (player_id) DO UPDATE SET rank = EXCLUDED.rank
             WHERE guild_members.guild_id = EXCLUDED.guild_id",
        )
        .bind(m.player_id)
        .bind(g.id)
        .bind(m.rank.key())
        .bind(m.joined_at)
        .execute(&mut *db)
        .await?;
        if kept.rows_affected() == 0 {
            return Err(refuse(if g.members.len() == 1 { TAKEN } else { ELSEWHERE }));
        }
    }
    let here = |all: &[Ask], a: &Ask| all.iter().any(|b| b.player_id == a.player_id);
    let over: Vec<Uuid> = was.iter().filter(|a| !here(&g.asks, a)).map(|a| a.player_id).collect();
    sqlx::query("DELETE FROM guild_asks WHERE guild_id = $1 AND player_id = ANY($2)")
        .bind(g.id)
        .bind(&over)
        .execute(&mut *db)
        .await?;
    for a in g.asks.iter().filter(|a| !here(was, a)) {
        sqlx::query("INSERT INTO guild_asks (guild_id, player_id, invited_by, asked_at) VALUES ($1, $2, $3, $4)")
            .bind(g.id)
            .bind(a.player_id)
            .bind(&a.invited_by)
            .bind(a.at)
            .execute(&mut *db)
            .await?;
    }
    Ok(())
}

/// Whoever is in a guild is not on the way into another.
async fn forget_asks(db: &mut PgConnection, player: Uuid, but: Option<Uuid>) -> Result<(), DbError> {
    sqlx::query("DELETE FROM guild_asks WHERE player_id = $1 AND guild_id IS DISTINCT FROM $2")
        .bind(player)
        .bind(but)
        .execute(db)
        .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const LADDER: Ladder = Ladder { step: 9, top: 2, members: 3, members_per_level: 1, places: 3, places_per_level: 1 };

    struct Town {
        db: Db,
        who: Vec<(Uuid, String)>,
    }

    impl Town {
        async fn of(names: &[&str]) -> Town {
            let db = Db::connect("memory://guilds", 4).await.unwrap();
            let mut who = Vec::new();
            for n in names {
                let id = db.register(n, &Uuid::new_v4().to_string()).await.unwrap().player_id;
                who.push((id, n.to_string()));
            }
            Town { db, who }
        }

        fn by(&self, name: &str) -> (Uuid, &str) {
            self.who.iter().find(|(_, n)| n == name).map(|(id, n)| (*id, n.as_str())).unwrap()
        }

        async fn found(&self, name: &str, guild: &str, tag: &str) -> Result<Uuid, String> {
            self.db.found_guild(self.by(name), guild, tag, 0).await.map(|g| g.id).map_err(why)
        }

        async fn does(&self, name: &str, guild: Uuid, act: Act) -> Result<Acted, String> {
            self.db.act_on_guild(self.by(name), guild, &act, &LADDER).await.map_err(why)
        }

        async fn ranks(&self, guild: Uuid) -> Vec<(String, Rank)> {
            let g = self.db.guild(guild).await.unwrap().unwrap();
            g.members.into_iter().map(|m| (m.username, m.rank)).collect()
        }
    }

    fn why(e: DbError) -> String {
        match e {
            DbError::Refused(why) => why,
            e => panic!("{e}"),
        }
    }

    fn name(username: &str) -> String {
        username.to_string()
    }

    #[tokio::test]
    async fn founding_takes_the_money_and_the_name_together() {
        let t = Town::of(&["anna", "bert"]).await;
        let purse = t.db.get_vault(t.by("anna").0).await.unwrap().0;
        let dear = t.db.found_guild(t.by("anna"), "Ash", "ASH", purse + 1).await.map_err(why);
        assert!(dear.unwrap_err().contains("costs"));
        assert!(t.db.list_guilds(&LADDER).await.unwrap().is_empty());
        t.db.found_guild(t.by("anna"), " The  Ash ", "ASH", purse).await.unwrap();
        assert_eq!(t.db.get_vault(t.by("anna").0).await.unwrap().0, 0);
        assert_eq!(t.db.list_guilds(&LADDER).await.unwrap()[0].name, "The Ash");
        assert!(t.found("bert", "the ash", "B1").await.unwrap_err().contains("called"));
        assert!(t.found("bert", "Birch", "ash").await.unwrap_err().contains("tag"));
        assert_eq!(t.found("anna", "Second", "SEC").await.unwrap_err(), TAKEN);
        assert!(t.found("bert", "No!", "NO").await.is_err());
    }

    #[tokio::test]
    async fn each_way_in_lets_in_who_it_should() {
        let t = Town::of(&["anna", "bert", "cleo", "dan"]).await;
        let g = t.found("anna", "Ash", "ASH").await.unwrap();

        t.does("bert", g, Act::Join).await.unwrap();
        assert_eq!(t.ranks(g).await.len(), 1, "asking is not joining");
        assert!(t.does("cleo", g, Act::Admit { username: name("bert") }).await.is_err());
        t.does("anna", g, Act::Admit { username: name("BERT") }).await.unwrap();
        assert_eq!(t.ranks(g).await[1], (name("bert"), Rank::Recruit));

        t.does("anna", g, Act::Joining { how: Joining::Closed }).await.unwrap();
        assert!(t.does("cleo", g, Act::Join).await.is_err());
        assert!(t.does("bert", g, Act::Invite { username: name("cleo") }).await.is_err(), "a recruit invited");
        t.does("anna", g, Act::Invite { username: name("cleo") }).await.unwrap();
        assert!(t.does("anna", g, Act::Admit { username: name("cleo") }).await.is_err(), "admitted without a yes");
        t.does("cleo", g, Act::Join).await.unwrap();

        t.does("anna", g, Act::Joining { how: Joining::Open }).await.unwrap();
        assert!(t.does("dan", g, Act::Join).await.unwrap_err().contains("full"));
        t.does("cleo", g, Act::Leave).await.unwrap();
        t.does("dan", g, Act::Join).await.unwrap();
        assert!(t.does("anna", g, Act::Invite { username: name("nobody") }).await.is_err());
    }

    #[tokio::test]
    async fn a_rank_reaches_only_those_below_it() {
        let t = Town::of(&["anna", "bert", "cleo"]).await;
        let g = t.found("anna", "Ash", "ASH").await.unwrap();
        t.does("anna", g, Act::Joining { how: Joining::Open }).await.unwrap();
        for p in ["bert", "cleo"] {
            t.does(p, g, Act::Join).await.unwrap();
        }
        let set = |who: &str, rank| Act::SetRank { username: name(who), rank };
        t.does("anna", g, set("bert", Rank::Officer)).await.unwrap();
        assert!(t.does("bert", g, set("cleo", Rank::Officer)).await.is_err(), "made an equal");
        t.does("bert", g, set("cleo", Rank::Member)).await.unwrap();
        for act in [set("anna", Rank::Recruit), Act::Remove { username: name("anna") }, Act::Disband, Act::HandOver { username: name("bert") }] {
            assert!(t.does("bert", g, act.clone()).await.is_err(), "{act:?}");
        }
        assert!(t.does("anna", g, set("bert", Rank::Leader)).await.is_err(), "two leaders");
        assert!(t.does("anna", g, Act::Leave).await.is_err(), "a guild with nobody to lead it");

        t.does("anna", g, Act::HandOver { username: name("bert") }).await.unwrap();
        assert_eq!(t.ranks(g).await[..2], [(name("anna"), Rank::Officer), (name("bert"), Rank::Leader)]);
        t.does("bert", g, Act::Remove { username: name("anna") }).await.unwrap();
        assert!(t.does("anna", g, Act::Motto { text: name("mine") }).await.is_err());
        assert!(t.does("anna", g, Act::Flag { flag: Flag::of(3) }).await.is_err());
    }

    #[tokio::test]
    async fn joining_one_guild_answers_every_other() {
        let t = Town::of(&["anna", "bert", "cleo"]).await;
        let ash = t.found("anna", "Ash", "ASH").await.unwrap();
        let birch = t.found("bert", "Birch", "BIR").await.unwrap();
        t.does("cleo", birch, Act::Join).await.unwrap();
        t.does("anna", ash, Act::Invite { username: name("cleo") }).await.unwrap();
        let cleo = t.by("cleo").0;
        assert_eq!(t.db.guilds_of(cleo).await.unwrap().1.len(), 2);
        t.does("cleo", ash, Act::Join).await.unwrap();
        let (mine, asks) = t.db.guilds_of(cleo).await.unwrap();
        assert_eq!((mine, asks.len()), (Some(ash), 0));
        assert!(t.does("bert", birch, Act::Admit { username: name("cleo") }).await.is_err());
    }

    #[tokio::test]
    async fn an_ended_guild_gives_its_name_back_and_everybody_hears() {
        let t = Town::of(&["anna", "bert"]).await;
        let g = t.found("anna", "Ash", "ASH").await.unwrap();
        t.does("anna", g, Act::Invite { username: name("bert") }).await.unwrap();
        let end = t.does("anna", g, Act::Disband).await.unwrap();
        assert!(end.guild.is_none() && end.touched.len() == 2);
        assert!(t.does("bert", g, Act::Join).await.is_err());
        let g = t.found("bert", "Ash", "ASH").await.unwrap();
        assert!(t.does("bert", g, Act::Leave).await.unwrap().guild.is_none(), "the last one out ends it");
    }

    #[tokio::test]
    async fn a_name_means_whoever_spells_it_that_way() {
        let t = Town::of(&["anna", "Bob", "bob", "BOB"]).await;
        let g = t.found("anna", "Ash", "ASH").await.unwrap();
        t.does("anna", g, Act::Invite { username: name("Bob") }).await.unwrap();
        t.does("Bob", g, Act::Join).await.unwrap();
        t.does("bob", g, Act::Join).await.unwrap();
        t.does("anna", g, Act::Remove { username: name("bob") }).await.unwrap();
        assert_eq!(t.ranks(g).await.len(), 2, "turning bob down put Bob out");
        t.does("bob", g, Act::Join).await.unwrap();
        t.does("anna", g, Act::Admit { username: name("bob") }).await.unwrap();
        assert!(t.does("anna", g, Act::HandOver { username: name("BOB") }).await.is_err(), "it could be either");
        t.does("anna", g, Act::HandOver { username: name("bob") }).await.unwrap();
        assert_eq!(t.ranks(g).await[2], (name("bob"), Rank::Leader));
    }
}
