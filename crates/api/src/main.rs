use std::path::PathBuf;

use tokio::{net::TcpListener, signal};
use tracing_subscriber::EnvFilter;
use uangku_api::{AppState, auth, backup, config::Config, db, mail, scans};

const HELP: &str = "\
uangku-api — Uangku web API

Usage:
  uangku-api                          Start the server
  uangku-api --backup <dir> [keep]    Write a consistent SQLite snapshot and exit
                                      (default keep: 7, newest kept)
                                      Receipt photos are copied to <dir>/scans when
                                      UANGKU_SCAN_CAPTURE_DIR is set
  uangku-api --verify-backup <file>   Check that a snapshot can be restored
  uangku-api --add-user <email>       Create an account; password from standard input
  uangku-api --set-password <email>   Replace a password and sign that account out
  uangku-api --test-email <email>     Send a message to check the email settings
  uangku-api --export-scans <dir>     Write captured receipt scans as labels.jsonl
                                      plus images/ for training, then exit
  uangku-api --replay-scans           Re-parse captured scans with the current pipeline
                                      and compare with the saved drafts and labels
  uangku-api --help
  uangku-api --version

Environment:
  UANGKU_DATABASE_URL   sqlite://./data/uangku.sqlite
  UANGKU_BIND           127.0.0.1:8080
  UANGKU_CORS_ORIGIN    http://localhost:5173
  UANGKU_SECURE_COOKIES set to 0 to omit Secure from the session cookie (plain HTTP)
  UANGKU_REGISTRATION   open (default), or invite: sign-ups need a group invite
  UANGKU_SMTP_URL       smtps://user:password@host:465 or
                        smtp://user:password@host:587?tls=required
                        Without it, sign-ups cannot check an address and forgotten
                        passwords need --set-password
  UANGKU_MAIL_FROM      e.g. Uangku <uangku@example.com>
  UANGKU_PUBLIC_URL     e.g. https://uangku.example.com, for links in emails
  UANGKU_TRUST_PROXY    set to 1 behind a proxy that overwrites X-Forwarded-For
  UANGKU_OCR_PROVIDER   auto (default), local, llm, or fixture
  UANGKU_OCR_LOCAL_URL  RapidOCR sidecar, default http://127.0.0.1:8090
  UANGKU_LLM_BASE_URL   OpenAI-compatible API root, e.g. https://api.openai.com/v1
  UANGKU_LLM_API_KEY    bearer token for that API
  UANGKU_LLM_MODEL      vision model name, e.g. gpt-4o-mini
  UANGKU_SCAN_CAPTURE_DIR     keep receipt scans as training data under this directory
  UANGKU_SCAN_CAPTURE_EMAILS  comma-separated accounts to capture (both must be set)
  RUST_LOG              uangku_api=info,tower_http=info";

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("uangku_api=info,tower_http=info")),
        )
        .init();

    let config = Config::from_env();

    let mut args = std::env::args().skip(1);
    if let Some(arg) = args.next() {
        match arg.as_str() {
            "--help" | "-h" => {
                println!("{HELP}");
                return Ok(());
            }
            "--version" | "-V" => {
                println!("uangku-api {}", env!("CARGO_PKG_VERSION"));
                return Ok(());
            }
            "--backup" => {
                let dir = args
                    .next()
                    .ok_or_else(|| anyhow::anyhow!("--backup requires a destination directory"))?;
                let keep = match args.next() {
                    Some(value) => value.parse::<usize>()?,
                    None => 7,
                };
                let dir = PathBuf::from(dir);
                let path = backup::create(&config.database_url, &dir, keep).await?;
                println!("{}", path.display());
                if let Ok(photos) = std::env::var("UANGKU_SCAN_CAPTURE_DIR")
                    && !photos.trim().is_empty()
                {
                    let copied = backup::copy_photos(&PathBuf::from(photos), &dir)?;
                    println!("{copied} new receipt photos copied");
                }
                return Ok(());
            }
            "--verify-backup" => {
                let file = args
                    .next()
                    .ok_or_else(|| anyhow::anyhow!("--verify-backup requires a snapshot file"))?;
                let v = backup::verify(&PathBuf::from(&file)).await?;
                println!(
                    "{file}: ok, {} accounts, {} transactions, newest {}, {} photos missing",
                    v.accounts,
                    v.transactions,
                    v.newest.as_deref().unwrap_or("none"),
                    v.missing_photos
                );
                return Ok(());
            }
            "--add-user" | "--set-password" => {
                let email = args
                    .next()
                    .ok_or_else(|| anyhow::anyhow!("{arg} requires an email address"))?;
                let password = read_password()?;
                let pool = db::connect(&config.database_url, 1).await?;
                let result = if arg == "--add-user" {
                    let mut tx = db::write(&pool).await?;
                    let made = auth::create_user(&mut tx, &email, &password, "Rp").await;
                    if made.is_ok() {
                        tx.commit().await?;
                    }
                    made.map(|_| "account created")
                } else {
                    auth::set_password(&pool, &email, &password)
                        .await
                        .map(|()| "password replaced; signed out everywhere")
                };
                match result {
                    Ok(done) => println!("{email}: {done}"),
                    Err(error) => anyhow::bail!("{email}: {error}"),
                }
                return Ok(());
            }
            "--test-email" => {
                let to = args
                    .next()
                    .ok_or_else(|| anyhow::anyhow!("--test-email requires an email address"))?;
                let mailer = mail::Mailer::from_env()?
                    .ok_or_else(|| anyhow::anyhow!("email is not set up; set UANGKU_SMTP_URL"))?;
                mailer.send(mailer.test(&to)).await?;
                println!("sent to {to}; check that it arrived, and not as spam");
                return Ok(());
            }
            "--export-scans" => {
                let out = args.next().ok_or_else(|| {
                    anyhow::anyhow!("--export-scans requires a destination directory")
                })?;
                let root = std::env::var("UANGKU_SCAN_CAPTURE_DIR")
                    .ok()
                    .filter(|v| !v.trim().is_empty())
                    .ok_or_else(|| {
                        anyhow::anyhow!("set UANGKU_SCAN_CAPTURE_DIR to the scan image directory")
                    })?;
                let pool = db::connect(&config.database_url, 1).await?;
                let summary =
                    scans::export(&pool, &scans::ImageStore::new(root), &PathBuf::from(&out))
                        .await?;
                println!(
                    "{out}: {} scans, {} labelled, {} verified, {} missing images",
                    summary.scans, summary.labelled, summary.verified, summary.missing_images
                );
                return Ok(());
            }
            "--replay-scans" => {
                let pool = db::connect(&config.database_url, 1).await?;
                print_replay(&scans::replay(&pool).await?);
                return Ok(());
            }
            other => anyhow::bail!("unknown argument '{other}'; see --help"),
        }
    }

    let mailer = mail::Mailer::from_env()?;
    let pool = db::connect(&config.database_url, 5).await?;
    let cleaned = pool.clone();
    let mut state = AppState::from_config(pool, &config);
    match mailer {
        Some(mailer) => state = state.with_mail(mailer),
        None if state.open_registration => tracing::warn!(
            "email is not set up, so anyone who can reach this server can sign up with any \
             address; set UANGKU_REGISTRATION=invite or UANGKU_SMTP_URL on a public one"
        ),
        None => {}
    }
    let app = uangku_api::app(state, &config.cors_origin);

    tokio::spawn(async move {
        let mut hourly = tokio::time::interval(std::time::Duration::from_secs(60 * 60));
        loop {
            hourly.tick().await;
            if let Err(error) = auth::remove_expired(&cleaned).await {
                tracing::error!(%error, "expired sign-ups, links, and sessions not removed");
            }
        }
    });

    let listener = TcpListener::bind(&config.bind).await?;
    tracing::info!(bind = %config.bind, "uangku-api listening");
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<std::net::SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown_signal())
    .await?;
    Ok(())
}

fn print_replay(replays: &[scans::Replay]) {
    let money = |v: Option<f64>| v.map_or("-".to_string(), |v| format!("{v:.0}"));
    let mut recall = Vec::new();
    let mut totals_right = 0;
    for r in replays {
        println!("scan {} ({})", r.id, r.created_at);
        println!(
            "  before: {} items, total {}, merchant {:?}",
            r.before.items.len(),
            money(r.before.amount),
            r.before.merchant.as_deref().unwrap_or("-")
        );
        println!(
            "  now:    {} items, total {}, merchant {:?}",
            r.after.items.len(),
            money(r.after.amount),
            r.after.merchant.as_deref().unwrap_or("-")
        );
        for item in &r.after.items {
            println!(
                "          {} x{} = {:.0}",
                item.name, item.quantity, item.total
            );
        }
        if let Some(label) = &r.label {
            let items = label["items"].as_array().map_or(0, Vec::len);
            println!(
                "  label:  {items} items, total {}, merchant {:?}",
                money(label["amount"].as_f64()),
                label["merchant"].as_str().unwrap_or("-")
            );
            if let Some(found) = scans::item_recall(&r.after, label) {
                recall.push(found);
            }
            if r.after
                .amount
                .zip(label["amount"].as_f64())
                .is_some_and(|(a, b)| (a - b).abs() < 0.5)
            {
                totals_right += 1;
            }
        }
    }
    let labelled = replays.iter().filter(|r| r.label.is_some()).count();
    println!(
        "\n{} scans replayed, {labelled} with verified labels",
        replays.len()
    );
    if labelled > 0 {
        let mean = recall.iter().sum::<f64>() / recall.len().max(1) as f64;
        println!("  total correct: {totals_right}/{labelled}");
        println!(
            "  item recall:   {:.0}% (labelled item totals found)",
            mean * 100.0
        );
    }
}

/// One line from standard input, never an argument: those show up in `ps` and history.
fn read_password() -> anyhow::Result<String> {
    use std::io::IsTerminal;
    if std::io::stdin().is_terminal() {
        eprint!("New password (it will be visible): ");
    }
    let mut line = String::new();
    std::io::stdin().read_line(&mut line)?;
    Ok(line.trim_end_matches(['\r', '\n']).to_string())
}

async fn shutdown_signal() {
    let _ = signal::ctrl_c().await;
    tracing::info!("shutting down");
}
