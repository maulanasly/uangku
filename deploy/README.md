# Deploying Uangku on a small VPS

Target: 2 GB RAM / 2 CPU cores, Debian/Ubuntu, systemd, SQLite.

## 1. Build the single binary

```bash
# On a build machine (needs Node 22 + Rust):
(cd apps/web && npm ci && npm run build)
(cd crates/api && cargo build --release --features embed-web)

scp crates/api/target/release/uangku-api root@server:/opt/uangku/uangku-api
```

The binary embeds the SPA; no Node, Caddy, or asset directory is needed at runtime
(ADR-0004). If you prefer to serve the SPA separately, build without the feature and
use [`Caddyfile.example`](Caddyfile.example).

## 2. Create the service user and state directory

```bash
useradd --system --create-home --home-dir /var/lib/uangku --shell /usr/sbin/nologin uangku
install -d -o uangku -g uangku -m 0750 /var/lib/uangku /var/lib/uangku/backups
install -m 0755 uangku-api /opt/uangku/uangku-api
```

## 3. Install the units

```bash
cp deploy/uangku.service deploy/uangku-backup.service deploy/uangku-backup.timer /etc/systemd/system/
systemctl daemon-reload
systemctl enable --now uangku.service
systemctl enable --now uangku-backup.timer
```

Make your account. The password is typed, never passed as an argument, so it stays out of
the shell history:

```bash
systemd-ask-password "Password (10 or more characters):" | sudo -u uangku \
  env UANGKU_DATABASE_URL=sqlite:///var/lib/uangku/uangku.sqlite \
  /opt/uangku/uangku-api --add-user you@example.com
```

Everyone else joins through a group invite link. With email set up
(3a) they can reset a forgotten password themselves; without it, run the same command with
`--set-password`, which also signs them out everywhere.

To bring your data from another machine instead, copy its database over **before** the first
start, and skip `--add-user`:

```bash
# on that machine
make backup
scp backups/uangku-<newest>.sqlite root@server:/var/lib/uangku/uangku.sqlite
# on the server
chown uangku:uangku /var/lib/uangku/uangku.sqlite && chmod 0640 /var/lib/uangku/uangku.sqlite
```

Check:

```bash
systemctl status uangku
journalctl -u uangku -n 50
curl -fsS localhost:8080/health   # {"status":"ok"}
curl -fsS localhost:8080/ready    # database reachable
```

`UANGKU_BIND=127.0.0.1:8080` keeps the API off the public interface. Put Caddy in front
for TLS:

```bash
apt install caddy
# /etc/caddy/Caddyfile
uangku.example.com {
    reverse_proxy 127.0.0.1:8080
}
systemctl reload caddy
```

Set `UANGKU_CORS_ORIGIN` only if the SPA is served from a different origin; same-origin
deployments do not need it. Never set `UANGKU_SECURE_COOKIES=0` in production.

The unit sets `UANGKU_TRUST_PROXY=1` because Caddy sits in front and overwrites
`X-Forwarded-For`. If you expose the API without a proxy, remove that line: otherwise a
client can send a fake header and bypass the login rate limit.

## 3a. Email

Needed for confirming addresses and resetting passwords. Any SMTP provider works. Many VPS
hosts block ports 25 and 465, so prefer 587, or 2525 if your provider offers it.

```bash
install -d -m 0700 /etc/uangku
install -m 0600 /dev/null /etc/uangku/env
nano /etc/uangku/env
#   UANGKU_SMTP_URL=smtp://USER:PASSWORD@smtp.example.com:587?tls=required
#   UANGKU_MAIL_FROM=Uangku <uangku@example.com>
#   UANGKU_PUBLIC_URL=https://uangku.example.com
systemd-run --pipe --wait --collect -p EnvironmentFile=/etc/uangku/env \
  /opt/uangku/uangku-api --test-email you@example.com
systemctl restart uangku
```

Percent-encode symbols in the user and password (`@` is `%40`), and write each `%` twice if
you move this into the unit file itself. Set up SPF and DKIM with the provider for the
sender's domain, or messages land in spam.

Once email is on, new accounts must confirm their address. Existing ones count as confirmed.

## 3b. Receipt OCR sidecar (optional but recommended)

The API calls a local OCR service for receipt photos. It needs Python and about 300 to
500 MB of memory; the API keeps working without it when an LLM is configured.

```bash
python3 -m venv /opt/uangku/venv-ocr
/opt/uangku/venv-ocr/bin/pip install -r /opt/uangku/ocr/requirements.txt
# First run downloads the models:
sudo -u uangku /opt/uangku/venv-ocr/bin/python /opt/uangku/ocr/server.py --port 8090
cp deploy/../ocr/uangku-ocr.service /etc/systemd/system/
systemctl daemon-reload && systemctl enable --now uangku-ocr.service
curl -fsS localhost:8090/health    # {"status":"ok","engine":"rapidocr"}
```

The sidecar binds to `127.0.0.1` and has no authentication, so never expose its port. For
the vision fallback, set `UANGKU_LLM_BASE_URL`, `UANGKU_LLM_API_KEY`, and
`UANGKU_LLM_MODEL` on the API service; without them the API only uses local OCR.

### Receipt scans for training (optional)

Uncomment `UANGKU_SCAN_CAPTURE_DIR` and `UANGKU_SCAN_CAPTURE_EMAILS` in
`uangku.service` and list only your own account. Each scan from that account keeps the
image under `/var/lib/uangku/scans` (inside the service's writable state directory, but
separate from the database) and the OCR lines and draft in `receipt_scans`.

The daily backup copies new images to `/var/lib/uangku/backups/scans`. To export
them for training:

```bash
sudo -u uangku env UANGKU_DATABASE_URL=sqlite:///var/lib/uangku/uangku.sqlite \
  UANGKU_SCAN_CAPTURE_DIR=/var/lib/uangku/scans \
  /opt/uangku/uangku-api --export-scans /var/lib/uangku/export
# then, from the training machine:
rsync -av vps:/var/lib/uangku/export/ training-data/$(date -u +%Y%m%d)/
```

Delete the export directory on the VPS after copying; it duplicates every image.

## 4. Backups

`uangku-api --backup <dir> [keep]` writes a consistent snapshot with `VACUUM INTO`
(safe while the service runs) and prunes to the newest `keep` files. The timer runs it
daily at 03:15 with a randomized delay and `Persistent=true` (runs after downtime).

```bash
systemctl start uangku-backup.service
ls -lh /var/lib/uangku/backups/
```

Manual backup outside systemd:

```bash
sudo -u uangku UANGKU_DATABASE_URL=sqlite:///var/lib/uangku/uangku.sqlite \
  /opt/uangku/uangku-api --backup /var/lib/uangku/backups 14
```

Receipt photos are copied to `backups/scans`; only new ones, and none are ever removed.

**Keep a copy off the server.** A backup on the same disk does not survive losing it. From
another machine with SSH access:

```bash
make pull-backups VPS=root@your-server     # copies, then checks the newest snapshot
# every day at 07:00, from that machine's crontab:
# 0 7 * * * cd /path/to/uangku && make pull-backups VPS=root@your-server
```

Check any snapshot without touching the live data:

```bash
uangku-api --verify-backup /var/lib/uangku/backups/uangku-<timestamp>.sqlite
```

## 5. Restore drill (run before launch and after major changes)

```bash
systemctl stop uangku
cp /var/lib/uangku/uangku.sqlite /var/lib/uangku/uangku.sqlite.broken
cp /var/lib/uangku/backups/uangku-<timestamp>.sqlite /var/lib/uangku/uangku.sqlite
chown uangku:uangku /var/lib/uangku/uangku.sqlite
rm -f /var/lib/uangku/uangku.sqlite-wal /var/lib/uangku/uangku.sqlite-shm
systemctl start uangku
curl -fsS localhost:8080/ready
```

Then sign in and confirm a recent transaction is present. Record the date and result.

## 6. Upgrades

```bash
install -m 0755 uangku-api.new /opt/uangku/uangku-api
sudo -u uangku UANGKU_DATABASE_URL=sqlite:///var/lib/uangku/uangku.sqlite \
  /opt/uangku/uangku-api --backup /var/lib/uangku/backups 14   # snapshot first
systemctl restart uangku
```

Migrations run automatically at startup and need a pre-migration snapshot, which the
step above provides.

## 7. Monitoring

- `GET /health`: process is up (use for external uptime checks).
- `GET /ready`: database reachable (use for local systemd/alerting checks).
- `journalctl -u uangku`: structured logs via `tracing`; set `RUST_LOG` to tune.
- Disk: watch `/var/lib/uangku` (database, WAL, and snapshots live there) and the
  backup directory; a full disk stops writes.
- Backup freshness: alert when the newest file in `/var/lib/uangku/backups` is older
  than 48 hours.

## Known gaps

Sign-ups are by invitation (`UANGKU_REGISTRATION=invite` in the unit). To let anyone sign
up, set up email first, then change it to `open`. Nothing removes accounts that never
confirm their email, and a confirmed address cannot be changed (ADR-0011).
