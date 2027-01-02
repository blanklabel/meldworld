# Running the public server

How to put the server on a Google VM, update it, back it up and get it back (`SC-32`). Why Google, and
what it costs: [`proposals/public-server.md`](proposals/public-server.md).

One machine runs three containers: the game, Postgres, and Caddy, which encrypts every connection. The
files are in [`host/`](../host/).

> **Anybody can make an account** (Don's choice, 2027-01-02). One address can make 10 a day and guess 15
> passwords in 15 minutes (`[auth]` in `balance.toml`, `SC-35`). To stop new accounts, set
> `MELD_SIGNUP=closed`. To let in only some addresses, list them in `MELD_ALLOWED`. Both are in
> `/opt/meldworld/meld.env`.

## Before you start

- The **domain name**, `meldworld.net`, is bought and is at GoDaddy. The game connects to
  `play.meldworld.net`, which leaves `meldworld.net` itself free for a web page. The name is built into
  every download, so keep paying for the domain.
- A Google Cloud project for the game alone, with billing on. Ours is `meldworld`, under
  `don@golem.team`. Set a budget with emails at $10 and $20 under Billing → Budgets. It warns you; it
  does not stop anything.
- **Two-step sign-in on that Google account**, with a passkey or a security key. Whoever holds the account
  holds the server.
- On this Mac: Docker running, and `gcloud` signed in to that account. Run this first in every terminal
  you use, so nothing lands in another project:

```bash
export CLOUDSDK_CORE_PROJECT=meldworld CLOUDSDK_CORE_ACCOUNT=don@golem.team
```

## 1. Make the machine

Paste these one at a time. They make a network for this machine alone, the rules for what may cross
it, a fixed address and one free-size VM. `STANDARD` matters: Google's default network costs more.

```bash
gcloud services enable compute.googleapis.com iap.googleapis.com oslogin.googleapis.com
```
```bash
gcloud compute networks create meldworld --subnet-mode=custom
```
```bash
gcloud compute networks subnets create meldworld --network=meldworld --region=us-east1 --range=10.10.0.0/28
```
```bash
gcloud compute firewall-rules create meldworld-web --network=meldworld --allow=tcp:80,tcp:443 --target-tags=meldworld
```
```bash
gcloud compute firewall-rules create meldworld-ssh --network=meldworld --allow=tcp:22 \
  --source-ranges=35.235.240.0/20 --target-tags=meldworld --enable-logging
```
```bash
gcloud compute firewall-rules create meldworld-out-web --network=meldworld --direction=EGRESS \
  --action=ALLOW --rules=tcp:80,tcp:443 --destination-ranges=0.0.0.0/0 --priority=1000
```
```bash
gcloud compute firewall-rules create meldworld-out-nothing-else --network=meldworld --direction=EGRESS \
  --action=DENY --rules=all --destination-ranges=0.0.0.0/0 --priority=65000 --enable-logging
```
```bash
gcloud compute addresses create meldworld --region=us-east1 --network-tier=STANDARD
```
```bash
gcloud compute instances create meldworld --zone=us-east1-b --machine-type=e2-micro \
  --image-family=debian-13 --image-project=debian-cloud \
  --boot-disk-type=pd-standard --boot-disk-size=30GB \
  --subnet=meldworld --network-tier=STANDARD --address=meldworld --tags=meldworld \
  --shielded-secure-boot --shielded-vtpm --shielded-integrity-monitoring \
  --deletion-protection --no-service-account --no-scopes \
  --metadata=enable-oslogin=TRUE,block-project-ssh-keys=TRUE,serial-port-enable=FALSE,enable-guest-attributes=FALSE
```

Remote login is let in only from Google's own sign-in proxy, and only for a Google account with access to
the project. The machine has no Google permissions of its own, so breaking into it opens nothing else, and
it may only reach out to the web. A new project also comes with a network called `default` that lets remote
login in from everywhere. Nothing uses it, so remove it:

```bash
gcloud compute firewall-rules delete $(gcloud compute firewall-rules list --filter=network:default --format='value(name)')
```
```bash
gcloud compute networks delete default
```

Then a daily copy of the whole disk, kept for a week:

```bash
gcloud compute resource-policies create snapshot-schedule meldworld-daily --region=us-east1 \
  --daily-schedule --start-time=10:00 --max-retention-days=7
```
```bash
gcloud compute disks add-resource-policies meldworld --zone=us-east1-b --resource-policies=meldworld-daily
```

## 2. Point the name at it

This prints the address. At GoDaddy, in the DNS settings of `meldworld.net`, add a record of type **A**
with the name `play` and that address. Do it before step 4: the certificate needs it.

```bash
gcloud compute addresses describe meldworld --region=us-east1 --format='value(address)'
```

## 3. Build the server and send it

The VM is too small to compile the game, so this Mac does it.

```bash
make host-package
```
```bash
gcloud compute scp dist/meldworld-server-amd64.tar.gz meldworld: --zone=us-east1-b --tunnel-through-iap
```

## 4. Install it

Sign in to the VM:

```bash
gcloud compute ssh meldworld --zone=us-east1-b --tunnel-through-iap
```

Then, on the VM:

```bash
tar xzf meldworld-server-amd64.tar.gz && sudo meldworld-server/install.sh
```

It installs Docker, turns on automatic security updates and starts the server.
`https://play.meldworld.net/v1/healthz` should answer from anywhere. A downloaded game already has the name in its **Server** box, so a name and password
are all anybody types.

## Updating

Say so in the game's chat first: **every run in progress ends.** Accounts and banked items are kept.
Repeat step 3, then the `tar` line from step 4. It backs up, saves what is waiting, stops the old server
and starts the new one.

**Games already downloaded have to keep working, or be told they are too old.** `make host-package` says
when the messages have changed since the last release. If that release could not play on the new server,
raise `PROTOCOL` in `shared/meld-proto/src/lib.rs`, and release the game and update the server together:
older games are then told to download the new one.

To go back, check out the older version, and pack and install that the same way.

After changing `meld.env`, run `sudo /opt/meldworld/install.sh`.

**Run that same line once a month too.** Debian updates itself, and restarts at 09:30 UTC on a day an
update needs it, which ends every run in progress. The web server and the database are updated only by
that line.

## Backups

The database is saved to `/opt/meldworld/backups` every day at 09:00 UTC, before every update and before
every restore. The newest 14 are kept. The disk copies from step 1 cover losing the machine.

Neither covers losing the Google account, so take a copy home each week. On the VM:

```bash
sudo sh -c 'cat $(ls -t /opt/meldworld/backups/*.dump | head -1)' > latest.dump
```

And on the Mac:

```bash
gcloud compute scp meldworld:latest.dump . --zone=us-east1-b --tunnel-through-iap
```

A backup holds every account's name and scrambled password, so keep it somewhere private.

**To put one back**, on the VM. It saves what is there now first, and the server is down for about
a minute:

```bash
sudo /opt/meldworld/restore.sh /opt/meldworld/backups/<file>
```

On a brand new machine, do steps 1 to 4, copy the backup over, then restore it.

## When something is wrong

On the VM:

| Look at | With |
|---|---|
| What is running | `sudo docker ps` |
| The game's own messages | `sudo docker logs --tail 100 meld-server` |
| Certificate trouble | `sudo docker logs --tail 100 meld-caddy` |
| Memory | `free -m` and `sudo docker stats --no-stream` |
| When the next backup is due | `systemctl list-timers meld-backup` |

A free uptime checker can watch `https://play.meldworld.net/v1/healthz` and email you when it stops.

Tried on Don's Mac with the machine held to 1 GB and a quarter of a core: a dozen bots each in a delve
used 257 MB in all. Google's core is slower and the bots were not in groups, so watch the real one.

If memory runs short, `e2-small` doubles it for about $12 a month more. Turn the VM off, change its
machine type, and turn it on again.
