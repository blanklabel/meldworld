# Running the public server

How to put the server on a Google VM, update it, back it up and get it back (`SC-32`). Why Google, and
what it costs: [`proposals/public-server.md`](proposals/public-server.md).

One machine runs three containers: the game, Postgres, and Caddy, which encrypts every connection. The
files are in [`host/`](../host/).

> **It stays closed until you open it.** Anybody who can reach the server can make an account, so it
> turns away every address that is not in `MELD_ALLOWED`. Open it to everyone only once sign-up needs an
> invite code.

## Before you start

- The **domain name**, `meldworld.net`, is bought and is at GoDaddy. The game connects to
  `play.meldworld.net`, which leaves `meldworld.net` itself free for a web page. The name is built into
  every download, so keep paying for the domain.
- A **personal** Google Cloud account with billing on, and a project for the game. Set a budget with
  emails at $10 and $20 under Billing → Budgets. It warns you; it does not stop anything.
- On this Mac: Docker running, and `gcloud` signed in to that account. Check with `gcloud config list`
  before each session, so nothing lands in a work project.

## 1. Make the machine

Paste these one at a time. They make a fixed address, one free-size VM, and the rules for who can reach
it. `STANDARD` matters: Google's default network costs more.

```bash
gcloud compute addresses create meldworld --region=us-east1 --network-tier=STANDARD
```
```bash
gcloud compute instances create meldworld --zone=us-east1-b --machine-type=e2-micro \
  --image-family=debian-13 --image-project=debian-cloud \
  --boot-disk-type=pd-standard --boot-disk-size=30GB \
  --network-tier=STANDARD --address=meldworld --tags=meldworld \
  --shielded-secure-boot --deletion-protection --no-service-account --no-scopes
```
```bash
gcloud compute firewall-rules create meldworld-web --allow=tcp:80,tcp:443 --target-tags=meldworld
```
```bash
gcloud compute firewall-rules create meldworld-ssh --allow=tcp:22 \
  --source-ranges=35.235.240.0/20 --target-tags=meldworld
```

The last rule lets in only Google's own sign-in proxy. A new project also comes with rules that open
remote login to the whole internet. In a project used for nothing else, remove them:

```bash
gcloud compute firewall-rules delete default-allow-ssh default-allow-rdp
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

The first run installs Docker, turns on automatic security updates, and stops to ask who may connect:
`MELD_ALLOWED` in `/opt/meldworld/meld.env`. Put your own address there, and your friends', with spaces
between. Each person finds theirs at a site such as `ifconfig.me`. A phone on mobile data changes address
often, so use Wi-Fi until the server is open.

Run the same `install.sh` line again and the server starts. `https://play.meldworld.net/v1/healthz` should
answer from anywhere. A downloaded game already has the name in its **Server** box, so a name and password
are all anybody types.

## Updating

Say so in the game's chat first: **every run in progress ends.** Accounts and banked items are kept.
Repeat step 3, then the `tar` line from step 4. It backs up, saves what is waiting, stops the old server
and starts the new one.

To go back, check out the older version, and pack and install that the same way.

After changing `meld.env`, run `sudo /opt/meldworld/install.sh`.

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
