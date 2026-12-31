# A public server

> **Status: proposal (SC-21).** Nothing here is bought or signed up for. The server is packed for a
> Google VM ([`hosting.md`](../hosting.md)). It needs four choices from Don, listed next. Prices were read from each host's own page on
> 2026-12-30, in US dollars before tax.

## What to choose

| # | Question | Recommended |
|---|---|---|
| 1 | Where does it run? | **A Google VM** (option B), which is what Don leans toward |
| 2 | What may it cost? | About $4 a month to begin with, with budget emails at $10 and **$20** |
| 3 | Who may sign up? | **People with an invite code**, until it has run for a while without trouble |
| 4 | Where in the world? | One server in `us-east1` (South Carolina), where the small VM is free |

Until it exists, friends can play on Don's Mac over Tailscale for nothing (option A).

## What the server needs

Measured on 2026-12-30 with the release build on Don's Mac. Simulated players in groups of four
went down the first delve together with four heroes each. That makes the largest fights a group
can have, so real play should use less.

| Players | Memory | Processor time, whole run | Longest gap between ticks (100 ms is on time) |
|---|---|---|---|
| 4 | 37 MB | 6 s | 102 ms |
| 16 | 61 MB | 19 s | 109 ms |
| 40 | 99 MB | 44 s | 137 ms |

- **It is small.** Each run was two minutes of play plus startup and sign-in, so a player costs at
  most about 1% of one of this Mac's cores. A rented core is slower. Postgres needs memory of its own.
- **Bandwidth is the real cost: about 45 KB a second for each player, or 160 MB an hour.** Four
  fifths of it is `battle.gauge_update`, which sends every fighter's whole state ten times a second.
  Sending only what changed, as the map already does, would cut both the bill and a phone's data use.
- **There can be only one copy running.** One process holds every run in memory, so an update means
  a restart, and a restart ends the runs in progress. Accounts and banked items are safe.

Not measured: players far apart, slow phone networks, more than 40 players, or a rented machine.

## The options

A player-hour is one person playing for an hour. Ten friends playing ten hours a month is 100.

| | 100 player-hours a month | 1,000 | 5,000 | Who looks after the machine |
|---|---|---|---|---|
| **A. Don's Mac and Tailscale** | $0 | – | – | Don; it is up when the Mac is |
| **B. Google VM, free size** | about $4 | about $4 | about $51 | Don |
| **B. Google VM, next size up** | about $16 | about $16 | about $64 | Don |
| **C. Railway** | $5 | about $12 | about $45 | Railway |
| **D. Fly.io** | about $9 | about $12 | about $24 | Fly.io |
| **E. DigitalOcean machine** | $15.60 | $15.60 | $15.60 | Don |

**A. Don's Mac and Tailscale.** Tailscale is a private network, so nothing is open to the internet
and the traffic is encrypted. The free plan covers [6 people](https://tailscale.com/pricing). Good for
a test with friends this week. Not a public server.

**B. A Google VM (recommended).** The game server, Postgres and a small web server for encryption, all
on one machine.
- **The smallest one is free.** Google gives each billing account
  [one `e2-micro` and a 30 GB standard disk](https://cloud.google.com/free/docs/free-cloud-features) in
  three US regions. It has 1 GB of memory, and the server used 99 MB with 40 players. The $4 is
  [its public address](https://cloud.google.com/vpc/network-pricing), $3.65, and backups.
- **Choose the Standard network tier when making it.** The first
  [200 GB sent each month is then free](https://cloud.google.com/vpc/network-pricing), about 1,300
  player-hours, and $0.085 a GB after. Google's default is the Premium tier, which charges $0.12 almost
  from the start: about $18 for 1,000 player-hours.
- It may use [a quarter of a processor core for as long as it likes](https://cloud.google.com/compute/docs/general-purpose-machines),
  and more in short bursts. That should suit 10 to 20 players at once, which is a guess until tried. The next
  size, `e2-small`, doubles both that and the memory for [about $12 more](https://cloud.google.com/products/compute/pricing/general-purpose).
  Changing size takes a restart.
- **Google has no simple spending limit.** [A budget sends email and does not stop anything](https://cloud.google.com/billing/docs/how-to/budgets).
- Don owns security updates, Postgres and fixing it when it breaks.

**C. Railway.** [$5 a month, which includes $5 of use](https://railway.com/pricing);
then $10 per GB of memory, $20 per processor and $0.05 per GB sent.
- It provides encryption and a web address, and runs Postgres beside the server.
- It has a hard spending limit. Reaching it takes the server offline rather than running up a bill.
- [Game connections may stay open as long as they like](https://docs.railway.com/networking/public-networking/specs-and-limits).
- Daily backups are [kept for 6 days and can be restored into a separate copy](https://docs.railway.com/volumes/backups).
  They are off until switched on, on this plan, and Railway calls the feature still under development.
- Every GB sent counts, so the bill grows with play from the start.

**D. Fly.io.** A small server at [$4.39 and their smallest Postgres at $4](https://fly.io/pricing/),
then $0.02 per GB sent.
- Cheaper bandwidth, and a standby copy of the database.
- Small machines are [held to a slice of a processor](https://fly.io/docs/machines/cpu-performance/): one
  eighth of a core at this size, after a short burst. That suits perhaps ten players at once.
- That Postgres plan launched in November and allows [20 connections](https://fly.io/changelog/highly-available-managed-postgres-for-4-a-month/).
  Our server opens up to 32, so that would have to change first.

**E. A DigitalOcean machine.** DigitalOcean's [2 GB machine is $12](https://www.digitalocean.com/pricing/droplets),
and [daily backups add 30%](https://docs.digitalocean.com/products/backups/details/pricing/).
- One flat price. The 2,000 GB it includes is about 12,000 player-hours.
- The same upkeep as the Google VM, and the cheapest of all once people play a lot.
- Hetzner used to be the cheap answer. Its 2 GB machine in the US is now [€17.99](https://www.hetzner.com/cloud/regular-performance/).

**Why Google.** It costs least up to about 2,200 player-hours a month, and it is a place Don is happy to
run. The price of that is looking after the machine; Railway is the choice if that becomes a chore.
Everything would be packed as ordinary containers with an ordinary Postgres, so moving to any of the others
is copying a database and pointing an address at the new place.

**That is why a domain name of our own matters.** Released games will have the server's address in
them. With our own name, changing hosts does not strand anybody's download. It is a small yearly fee,
not included above.

## How the costs were worked out

- Sent: player-hours × 0.16 GB.
- Google: $3.65 for the address and under $1 for disk snapshots, plus $0.085 for each GB sent past 200.
  `e2-small` adds $12.23.
- Railway: 0.3 GB of memory for the server and Postgres ($3) and a small share of a processor ($0.60
  to $2), plus what is sent. The memory for Postgres is an estimate.
- Fly.io: $8.39, plus what is sent.
- DigitalOcean: $12 and 30%.

## Before anybody is let in

In order. The first three are needed for any option but A.

1. **The game can reach it** (SC-20, done). Every connection the game makes can be encrypted. The login
   screen has a Server box, which a downloaded game remembers. A phone has no way to type in it yet, so its
   server is set when it is built (`MELD_DEFAULT_SERVER`), and it plays there under a made-up name
   each time. Phones need a way to type a name and password before their progress can be kept.
2. **Pack the server** (SC-32, done): [`hosting.md`](../hosting.md). An update stops the old copy before
   the new one starts, and strangers are turned away until step 3 is built.
3. **Close the open doors.** Today anybody who can reach the server can make accounts, and nothing
   slows down password guessing. Add invite codes and a limit on attempts.
4. **A dropped connection keeps its run** (SC-18). Without it, a phone that loses signal loses the dive.
5. **Turn away an old game politely.** Nothing compares versions today, so an old download would
   connect and misbehave after an update. It should be told to update.
6. **Practice a restore.** Updating, backing up and restoring are written down and were each done in a
   stand-in machine on Don's Mac (SC-32). Do a restore once more on the real one.

Worth doing soon after: send less during a fight, and find a way to reset a forgotten password.
Accounts have no email address, so today only somebody with the database could help.

## Running it

- **Setting up the Google VM:** use a personal Google account and billing, not a work one. Open only ports 80
  and 443 to the internet, keep Postgres reachable from the machine alone, and turn on automatic security
  updates. Build the server elsewhere and copy it over; the free size is too small to compile it.
- **Updating:** say so in the game's chat, wait for a quiet hour, then deploy. Runs in progress are lost.
- **Backups:** daily on the host, and a copy kept somewhere else each week, so that losing the host
  account does not lose everybody's progress.
- **Watching it:** `GET /v1/healthz` already answers when the server is up. A free checker can call it and
  email Don when it stops.

## When this should be looked at again

- People play more than about 1,300 hours a month. Google starts charging for traffic there,
  and past about 2,200 other hosts are cheaper. Cutting what a fight sends moves both a long way off.
- More than about 10 people play at once on the free size. Measure on the real host before then.
- World mode opens. It costs the server more than delves do, and none of these numbers cover it.
