use super::*;
use crate::bourso::faux_site::{self, digits, Line, COURANT, LIVRET, NUMBER, PASSWORD};
use crate::db::repo::AppErrorRow;
use crate::views::connexions::{connections_at, ConnectionStatus};

#[derive(Default)]
struct Memory(Mutex<Option<Saved>>);

impl Vault for Memory {
    fn save(&self, saved: &Saved) -> Result<(), AppError> {
        *self.0.lock().unwrap() = Some(saved.clone());
        Ok(())
    }
    fn load(&self) -> Result<Option<Saved>, AppError> {
        Ok(self.0.lock().unwrap().clone())
    }
    fn clear(&self) -> Result<(), AppError> {
        *self.0.lock().unwrap() = None;
        Ok(())
    }
}

struct Bench {
    db: Db,
    vault: Arc<Memory>,
    link: Arc<BoursoLink>,
    site: Arc<Mutex<faux_site::Site>>,
    base: String,
}

const PACE: Pace = Pace {
    pause: Duration::ZERO,
    phone_every: Duration::from_millis(1),
    phone_wait: Duration::from_secs(20),
    retry_in: Duration::from_millis(20),
};

fn link_to(base: &str, db: &Db, vault: &Arc<Memory>, pace: Pace) -> Arc<BoursoLink> {
    BoursoLink::with(
        db.clone(),
        ErrorLog::new(db.clone(), || {}),
        Arc::new(|_| {}),
        Arc::clone(vault) as Arc<dyn Vault>,
        base.to_owned(),
        digits(),
        pace,
    )
}

async fn bench(site: faux_site::Site, pace: Pace) -> Bench {
    let (base, site) = faux_site::serve(site).await;
    let db = Db::open_in_memory().unwrap();
    let vault = Arc::new(Memory::default());
    Bench {
        link: link_to(&base, &db, &vault, pace),
        db,
        vault,
        site,
        base,
    }
}

impl Bench {
    async fn login(&self) -> Result<Step, StopView> {
        self.link
            .login(Some(NUMBER.into()), PASSWORD.to_owned())
            .await
    }

    /// A connection set up on the current account.
    async fn set_up(site: faux_site::Site) -> Self {
        let bench = bench(site, PACE).await;
        assert!(matches!(bench.login().await, Ok(Step::Choose { .. })));
        bench.link.choose(&[COURANT.into()]).await.unwrap();
        bench.settled().await;
        bench
    }

    /// Waits for the reading in progress.
    async fn settled(&self) {
        drop(self.link.reading.lock().await);
    }

    async fn read_again(&self) {
        assert!(self.link.sync_now());
        self.settled().await;
    }

    async fn summary(&self, account: &'static str) -> Option<bank::Summary> {
        self.db
            .call(move |conn| bank::summary(conn, account))
            .await
            .unwrap()
    }

    fn passwords(&self) -> usize {
        self.site.lock().unwrap().count("POST /connexion/")
    }

    async fn journal(&self) -> Vec<AppErrorRow> {
        self.db
            .call(|conn| repo::app_errors_recent(conn, 20))
            .await
            .unwrap()
    }

    /// The card of the connection, when it has one.
    async fn status(&self) -> Option<(ConnectionStatus, Vec<String>)> {
        let sessions = [(BOURSOBANK_CONNECTION.to_owned(), self.link.facts())].into();
        let prices = crate::sync::PriceBoard::default();
        connections_at(&self.db, &prices, &sessions, false, now())
            .await
            .unwrap()
            .connections
            .into_iter()
            .find(|card| card.broker == BOURSOBANK)
            .map(|card| (card.status, card.accounts))
    }

    /// Nothing is kept of a login that did not end.
    async fn left_no_trace(&self) {
        assert!(self.vault.load().unwrap().is_none());
        assert_eq!(self.status().await, None);
        assert!(!self.link.is_alive());
    }
}

/// A day before today, as the base writes it.
fn before(days: u64) -> String {
    (today() - Days::new(days)).to_string()
}

fn line(days: u64, id: &'static str, amount: &'static str) -> Line {
    Line {
        day: before(days),
        amount,
        id,
        pending: false,
    }
}

/// Three booked operations on two pages, and a payment in waiting.
fn with_operations() -> faux_site::Site {
    let waiting = Line {
        pending: true,
        ..line(0, "p", "−5,00")
    };
    faux_site::Site {
        operations: vec![
            waiting,
            line(1, "3", "−1 012,50"),
            line(2, "2", "+2 410,00"),
            line(200, "1", "−3,00"),
        ],
        ..known_device()
    }
}

fn by_phone(confirms_at: usize) -> faux_site::Site {
    faux_site::Site {
        confirms_at,
        balance: 1234.56,
        ..Default::default()
    }
}

fn known_device() -> faux_site::Site {
    faux_site::Site {
        known_device: true,
        balance: 1234.56,
        ..Default::default()
    }
}

#[tokio::test]
async fn logs_in_by_the_phone_then_follows_the_accounts_chosen() {
    let bench = bench(by_phone(2), PACE).await;
    assert!(matches!(
        bench.login().await,
        Ok(Step::Phone {
            seconds_left: 15..=20
        })
    ));
    bench.left_no_trace().await;
    let Ok(Step::Choose { accounts }) = bench.link.confirm().await else {
        panic!("the accounts are to choose");
    };
    assert_eq!(
        accounts,
        [
            Choice {
                id: COURANT.into(),
                name: "Compte DUPONT".into(),
                kind: "Compte courant".into(),
                balance: Some(1234.56),
                followed: true,
            },
            Choice {
                id: LIVRET.into(),
                name: "LIVRET DUPONT".into(),
                kind: "Livret A".into(),
                balance: Some(50.0),
                followed: true,
            },
        ]
    );
    bench.left_no_trace().await;

    assert_eq!(bench.link.choose(&[]).await.unwrap_err().kind, "INPUT");
    let unknown = bench.link.choose(&["b".repeat(32)]).await;
    assert_eq!(unknown.unwrap_err().kind, "INPUT");
    bench.link.choose(&[COURANT.into()]).await.unwrap();
    assert_eq!(
        bench.status().await,
        Some((ConnectionStatus::UpToDate, vec!["Compte courant".into()]))
    );
    assert_eq!(bench.passwords(), 1);

    // What is kept names nobody, and the password is nowhere.
    let (kept, text) = bench
        .db
        .call(|conn| {
            Ok((
                kept(conn)?,
                repo::setting_get(conn, KEPT_KEY)?.unwrap_or_default(),
            ))
        })
        .await
        .unwrap();
    let followed: Vec<bool> = kept.iter().map(|one| one.followed).collect();
    assert_eq!(followed, [true, false]);
    for personal in ["DUPONT", PASSWORD, "1234.56"] {
        assert!(!text.contains(personal), "{text}");
    }
    assert_eq!(bench.vault.load().unwrap().unwrap().number, NUMBER);
    assert!(bench.journal().await.is_empty());
    // The account that was not chosen is never opened.
    bench.settled().await;
    let site = bench.site.lock().unwrap();
    assert_eq!(site.count("GET /compte/epargne"), 0);
    assert_eq!(
        site.count(&format!("GET /compte/cav/{COURANT}/mouvements")),
        1
    );
}

#[tokio::test]
async fn a_known_device_needs_no_phone() {
    let bench = Bench::set_up(known_device()).await;
    assert!(bench.link.is_alive());
    assert_eq!(bench.site.lock().unwrap().count("POST /api"), 0);
}

#[tokio::test]
async fn an_unknown_keypad_sends_nothing() {
    let bench = bench(
        faux_site::Site {
            other_keypad: true,
            ..known_device()
        },
        PACE,
    )
    .await;
    let stop = bench.login().await.unwrap_err();
    assert_eq!((stop.kind, stop.retry), ("STOP", false));
    assert!(
        stop.text.contains("n'a pas envoyé ton mot de passe"),
        "{}",
        stop.text
    );
    assert_eq!(bench.passwords(), 0);
    bench.left_no_trace().await;
}

#[tokio::test]
async fn a_refused_password_is_sent_once_and_the_journal_does_not_hold_it() {
    let bench = bench(
        faux_site::Site {
            refuses: true,
            ..Default::default()
        },
        PACE,
    )
    .await;
    let stop = bench.login().await.unwrap_err();
    assert_eq!(stop.kind, "INPUT");
    assert!(stop.text.contains("refusé"));
    assert_eq!(bench.passwords(), 1);
    bench.left_no_trace().await;
    let journal = bench.journal().await;
    assert_eq!(journal.len(), 1);
    assert_eq!(journal[0].source, SOURCE);
    assert!(!journal[0].message.contains(NUMBER) && !journal[0].message.contains(PASSWORD));
}

#[tokio::test]
async fn what_is_not_figures_never_leaves() {
    let bench = bench(known_device(), PACE).await;
    for (number, password) in [
        ("", "1230"),
        ("12ab", "1230"),
        (NUMBER, "12a0"),
        (NUMBER, ""),
    ] {
        let stop = bench.link.login(Some(number.into()), password.into()).await;
        assert_eq!(stop.unwrap_err().kind, "INPUT");
    }
    assert!(bench.site.lock().unwrap().requests.is_empty());
}

#[tokio::test]
async fn a_phone_that_does_not_confirm_ends_the_login() {
    let pace = Pace {
        phone_wait: Duration::from_millis(50),
        ..PACE
    };
    let bench = bench(by_phone(0), pace).await;
    assert!(matches!(bench.login().await, Ok(Step::Phone { .. })));
    let stop = bench.link.confirm().await.unwrap_err();
    assert_eq!(stop.title, "Connexion non confirmée à temps.");
    assert!(stop.retry);
    // Nothing is asked again without a click.
    assert_eq!(bench.link.confirm().await.unwrap_err().kind, "CANCELLED");
    assert_eq!(bench.passwords(), 1);
    bench.left_no_trace().await;
}

#[tokio::test]
async fn a_login_left_while_the_phone_is_awaited_stops_at_once() {
    let bench = bench(by_phone(0), PACE).await;
    assert!(matches!(bench.login().await, Ok(Step::Phone { .. })));
    let link = Arc::clone(&bench.link);
    let waiting = tokio::spawn(async move { link.confirm().await });
    tokio::time::sleep(Duration::from_millis(30)).await;
    bench.link.cancel();
    assert_eq!(waiting.await.unwrap().unwrap_err().kind, "CANCELLED");
    bench.left_no_trace().await;
    assert!(bench.journal().await.is_empty());
}

#[tokio::test]
async fn a_notice_is_left_to_the_person() {
    let bench = bench(
        faux_site::Site {
            notice: true,
            ..known_device()
        },
        PACE,
    )
    .await;
    let stop = bench.login().await.unwrap_err();
    assert_eq!(stop.title, "BoursoBank te demande de lire un avis.");
    assert_eq!(bench.site.lock().unwrap().count("GET /infos-profil"), 0);
    bench.left_no_trace().await;
}

#[tokio::test]
async fn a_start_opens_the_session_again_without_a_password() {
    let bench = Bench::set_up(known_device()).await;
    let again = link_to(&bench.base, &bench.db, &bench.vault, PACE);
    again.resume().await;
    assert_eq!(again.facts().state, ConnectionState::Connected);
    assert!(again.is_alive());
    assert_eq!(bench.passwords(), 1);
}

#[tokio::test]
async fn a_start_without_network_waits_for_it() {
    let bench = Bench::set_up(known_device()).await;
    bench.site.lock().unwrap().out_of_order = true;
    let again = link_to(&bench.base, &bench.db, &bench.vault, PACE);
    let link = Arc::clone(&again);
    let resuming = tokio::spawn(async move { link.resume().await });
    tokio::time::sleep(Duration::from_millis(60)).await;
    assert_eq!(again.facts().state, ConnectionState::Reconnecting);
    bench.site.lock().unwrap().out_of_order = false;
    resuming.await.unwrap();
    assert_eq!(again.facts().state, ConnectionState::Connected);
}

#[tokio::test]
async fn a_finished_session_asks_only_for_the_password() {
    let mut bench = Bench::set_up(known_device()).await;
    bench.site.lock().unwrap().end_session();
    bench.link = link_to(&bench.base, &bench.db, &bench.vault, PACE);
    bench.link.resume().await;
    assert_eq!(
        bench.status().await,
        Some((
            ConnectionStatus::Disconnected,
            vec!["Compte courant".into()]
        ))
    );
    assert!(bench.vault.load().unwrap().unwrap().cookies.is_none());
    assert_eq!(bench.passwords(), 1);
    let known = bench.link.known().await.unwrap();
    assert_eq!(known.number.as_deref(), Some("••••5678"));
    assert!(!known.connected);

    // The accounts were chosen already: nothing more is asked, and the choice stays.
    let step = bench.link.login(None, PASSWORD.into()).await.unwrap();
    assert_eq!(step, Step::Done);
    assert_eq!(
        bench.status().await,
        Some((ConnectionStatus::UpToDate, vec!["Compte courant".into()]))
    );
}

#[tokio::test]
async fn a_check_finds_the_session_finished() {
    let bench = Bench::set_up(known_device()).await;
    assert!(bench.link.sync_now());
    bench.site.lock().unwrap().end_session();
    // The first check may have been answered before the session ended.
    for _ in 0..200 {
        if !bench.link.sync_now() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    assert!(!bench.link.is_alive());
    assert_eq!(bench.link.facts().state, ConnectionState::LoggedOut);
    assert!(bench.link.facts().credentials);
    assert_eq!(bench.passwords(), 1);
}

#[tokio::test]
async fn the_accounts_followed_can_be_changed() {
    let bench = Bench::set_up(known_device()).await;
    let followed: Vec<bool> = bench
        .link
        .accounts()
        .await
        .unwrap()
        .iter()
        .map(|one| one.followed)
        .collect();
    assert_eq!(followed, [true, false]);
    bench.link.choose(&[LIVRET.into()]).await.unwrap();
    bench.settled().await;
    assert_eq!(
        bench.status().await,
        Some((ConnectionStatus::UpToDate, vec!["Livret A".into()]))
    );
    assert!(bench.link.is_alive());
}

#[tokio::test]
async fn forgetting_the_connection_erases_everything() {
    let bench = Bench::set_up(known_device()).await;
    bench.link.logout().await.unwrap();
    bench.left_no_trace().await;
    let kept = bench.db.call(|conn| kept(conn)).await.unwrap();
    assert!(kept.is_empty());
    assert!(!bench.link.sync_now());
    assert!(matches!(
        bench.link.login(None, PASSWORD.into()).await,
        Err(StopView { kind: "INPUT", .. })
    ));
}

#[tokio::test]
async fn the_balance_and_the_operations_are_read_once_the_accounts_are_chosen() {
    let bench = Bench::set_up(with_operations()).await;
    let read = bench.summary(COURANT).await.unwrap();
    assert_eq!(
        (read.balance, read.operations, read.pending),
        (1234.56, 3, 1)
    );
    assert_eq!(read.since.unwrap().to_string(), before(200));
    assert_eq!(bench.summary(LIVRET).await, None);
    let kept: Vec<(f64, String, Option<String>)> = bench
        .db
        .call(|conn| {
            let mut all = conn
                .prepare("SELECT amount, label, category FROM bank_operations ORDER BY day, id")?;
            let rows = all
                .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
                .collect::<Result<_, _>>()?;
            Ok(rows)
        })
        .await
        .unwrap();
    let amounts: Vec<f64> = kept.iter().map(|one| one.0).collect();
    assert_eq!(amounts, [-3.0, 2410.0, -1012.5, -5.0]);
    assert_eq!(kept[0].1, "ACHAT 1");
    assert_eq!(kept[0].2.as_deref(), Some("Logement"));
    assert!(bench.journal().await.is_empty());

    // The next reading asks for the last 45 days only, and adds what is new.
    {
        let mut site = bench.site.lock().unwrap();
        site.requests.clear();
        site.operations[0] = line(0, "4", "−5,00");
        site.operations.pop();
        site.balance = 1229.56;
    }
    bench.read_again().await;
    let read = bench.summary(COURANT).await.unwrap();
    assert_eq!(
        (read.balance, read.operations, read.pending),
        (1229.56, 4, 0)
    );
    let asked = (today() - Days::new(45))
        .format("%d%%2F%m%%2F%Y")
        .to_string();
    let site = bench.site.lock().unwrap();
    assert!(
        site.requests.iter().any(|(line, _)| line.contains(&asked)),
        "{:?}",
        site.requests
    );
}

#[tokio::test]
async fn a_reading_cut_half_way_changes_nothing() {
    let bench = Bench::set_up(with_operations()).await;
    let before = bench.summary(COURANT).await;
    // The failures count from the second after the last complete reading.
    let old = now() - 60;
    bench
        .db
        .call(move |conn| connections::mark_whole(conn, BOURSOBANK_CONNECTION, old))
        .await
        .unwrap();
    {
        let mut site = bench.site.lock().unwrap();
        site.cut = true;
        site.balance = 1.0;
        site.operations.insert(0, line(0, "5", "−9,00"));
    }
    bench.read_again().await;
    assert_eq!(bench.summary(COURANT).await, before);
    assert_eq!(bench.status().await.unwrap().0, ConnectionStatus::Failing);

    // A line that cannot be read stops everything too, and its words stay out of the journal.
    {
        let mut site = bench.site.lock().unwrap();
        site.cut = false;
        site.operations[0].amount = "gratuit";
    }
    bench.read_again().await;
    assert_eq!(bench.summary(COURANT).await, before);
    let journal = bench.journal().await;
    assert_eq!(journal.len(), 2);
    for error in &journal {
        assert_eq!(error.topic, "operations");
        assert!(!error.message.contains("gratuit") && !error.message.contains("ACHAT"));
        assert!(!error.message.contains(COURANT), "{}", error.message);
    }

    bench.site.lock().unwrap().operations[0].amount = "−9,00";
    bench.read_again().await;
    let after = bench.summary(COURANT).await.unwrap();
    assert_eq!((after.balance, after.operations), (1.0, 4));
}

#[tokio::test]
async fn forgetting_the_connection_erases_the_operations() {
    let bench = Bench::set_up(with_operations()).await;
    // Even with a reading in progress.
    assert!(bench.link.sync_now());
    bench.link.logout().await.unwrap();
    bench.settled().await;
    assert_eq!(bench.summary(COURANT).await, None);
    assert_eq!(bench.status().await, None);
}

#[tokio::test]
async fn someone_else_does_not_find_the_operations_of_the_one_before() {
    let bench = Bench::set_up(with_operations()).await;
    bench.link.inner().number = Some("999".into());
    assert!(matches!(bench.login().await, Ok(Step::Choose { .. })));
    bench.link.choose(&[LIVRET.into()]).await.unwrap();
    bench.settled().await;
    assert_eq!(bench.summary(COURANT).await, None);
    assert_eq!(bench.summary(LIVRET).await.unwrap().balance, 50.0);
}

#[tokio::test]
async fn a_start_reads_what_came_since() {
    let bench = Bench::set_up(with_operations()).await;
    {
        let mut site = bench.site.lock().unwrap();
        site.operations.insert(0, line(0, "6", "−1,00"));
        site.balance = 1233.56;
    }
    link_to(&bench.base, &bench.db, &bench.vault, PACE)
        .resume()
        .await;
    let read = bench.summary(COURANT).await.unwrap();
    assert_eq!((read.balance, read.operations), (1233.56, 4));
}

#[test]
fn accounts_of_the_same_kind_are_numbered() {
    let account = |id: &str, kind: &str| Account {
        id: id.into(),
        kind: kind.into(),
        name: "M DUPONT".into(),
        balance: None,
    };
    let all = [
        account("1", "cav"),
        account("2", "livret-a"),
        account("3", "cav"),
    ];
    let labels: Vec<String> = labelled(&all, |_| true)
        .into_iter()
        .map(|one| one.label)
        .collect();
    assert_eq!(labels, ["Compte courant 1", "Livret A", "Compte courant 2"]);
}
