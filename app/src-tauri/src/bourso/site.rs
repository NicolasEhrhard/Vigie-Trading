//! The site of BoursoBank: the login, the confirmation on the phone and the list of the accounts.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, PoisonError};
use std::time::Duration;

use chrono::NaiveDate;
use cookie_store::CookieStore;
use regex::Regex;
use reqwest::{Method, Response, Url};
use reqwest_cookie_store::CookieStoreMutex;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tokio::time::{sleep, Instant};

use super::Stop;
use crate::db::bank::Operation;

pub const BASE: &str = "https://clients.boursobank.com";
/// Says the system, and claims no browser.
const AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64)";
const TIMEOUT: Duration = Duration::from_secs(40);
const HOPS: usize = 8;
/// Thirty operations each.
const PAGES: usize = 200;
const LOGGED_IN: &str = "href=\"/se-deconnecter\"";
const CONSENT: &str = "name=\"ConsentType\"";
const ACCOUNTS: &str = "/dashboard/liste-comptes?rumroute=dashboard.new_accounts&_hinclude=1";

/// SHA-256 of the image of each digit, 0 to 9.
pub const DIGITS: [&str; 10] = [
    "8560081e18568aba02ef3b1f7ac0e8b238cbbd21b70a5e919360ac456d45d506",
    "eadac6d6288cbd61524fd1a3078a19bf555735c7af13a2890e307263c4c7259b",
    "c54018639480788c02708b2d89651627dadf74048e029844f92006e19eadc094",
    "f3022aeced3b8f45f69c1ec001909636984c81b7e5fcdc2bc481668b1e84ae05",
    "3e3d48446781f9f337858e56d01dd9a66c6be697ba34d8f63f48e694f755a480",
    "4b16fb3592febdd9fb794dc52e4d49f5713e9af05486388f3ca259226dcd5cce",
    "9b3afcc0ceb68c70cc697330d8a609900cf330b6aef1fb102f7a1c34cd8bc3d4",
    "9e760193de1b6c5135ebe1bcad7ff65a2aacfc318973ce29ecb23ed2f86d6012",
    "64d87d9a7023788e21591679c1783390011575a189ea82bb36776a096c7ca02c",
    "1b358233ad4eb6b10bf0dadc3404261317a1b78b62f8501b70c646d654ae88f1",
];

/// The pages Vigie may read (PLAN-19 D4). Everything else is refused before it is sent. Of an
/// account, only the list of its operations.
const READABLE: [&str; 7] = [
    r"^/$",
    r"^/connexion/$",
    r"^/connexion/clavier-virtuel$",
    r"^/securisation(/validation)?/?$",
    r"^/dashboard(/liste-comptes)?/?$",
    r"^/x-domain-authentification/",
    r"^/compte/(cav|epargne/[a-z0-9-]+)/[0-9a-f]{32}/mouvements$",
];
/// The only requests that are not a reading: the login and the confirmation on the phone.
const SENDABLE: [&str; 3] = [
    r"^/connexion/saisie-mot-de-passe$",
    r"/_user_/_[^/]+_/session/challenge/(start|check)webtoapp/[^/]+$",
    r"^/securisation/validation$",
];
/// Refused even if a pattern above lets it through.
const FORBIDDEN: &str =
    r"(?i)virement|transfer|/order|passer|identite|infos-profil|deconnecter|souscri|supprim|resili";

fn re(pattern: &str) -> Regex {
    Regex::new(pattern).expect("a pattern written here")
}

fn first(pattern: &str, text: &str) -> Option<String> {
    re(pattern)
        .captures(text)
        .map(|found| found[1].trim().to_owned())
}

fn decode(text: &str) -> String {
    text.replace("&quot;", "\"")
        .replace("&#039;", "'")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

/// The text of a piece of page, without its tags.
fn plain(html: &str) -> String {
    let text = re(r"(?s)<[^>]*>").replace_all(html, " ");
    decode(&text)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// « 31 décembre 2026 » or « 31/12/2026 ».
fn date_of(text: &str) -> Option<NaiveDate> {
    if let Some(found) = re(r"\b(\d{2})/(\d{2})/(\d{4})\b").captures(text) {
        return NaiveDate::from_ymd_opt(
            found[3].parse().ok()?,
            found[2].parse().ok()?,
            found[1].parse().ok()?,
        );
    }
    let found = re(r"(?i)\b(\d{1,2})(?:er)? ([a-zéû]+)\.? (\d{4})\b").captures(text)?;
    let name = found[2].to_lowercase().replace('é', "e").replace('û', "u");
    let months = [
        "janv", "fev", "mars", "avr", "mai", "juin", "juil", "aou", "sept", "oct", "nov", "dec",
    ];
    let month = months.iter().position(|month| name.starts_with(month))?;
    NaiveDate::from_ymd_opt(
        found[3].parse().ok()?,
        u32::try_from(month).ok()? + 1,
        found[1].parse().ok()?,
    )
}

/// The category the bank gives an operation: the text of its place, else its title.
fn category(row: &str) -> Option<String> {
    let place = re(
        r#"(?s)(<[a-z]+\b[^>]*class="[^"]*list-operation-item__category(?:\s[^"]*)?"[^>]*>)(.*?)</"#,
    );
    let found = place.captures(row)?;
    let text = plain(&found[2]);
    if !text.is_empty() {
        return Some(text);
    }
    let whole = format!("{}{}", &found[1], &found[2]);
    first(r#"(?:title|aria-label)="([^"]+)""#, &whole).map(|text| decode(&text))
}

/// The operations of a page and the token of the next one. A line that cannot be read makes the
/// whole reading stop (D7).
fn operations_of(page: &str) -> Result<(Vec<Operation>, Option<String>), Stop> {
    let (mut list, mut next, mut date) = (Vec::new(), None, None);
    for row in re(r"(?s)<li\b([^>]*)>(.*?)</li>").captures_iter(page) {
        let (head, body) = (&row[1], &row[2]);
        if let Some(token) = first(r#"data-operations-next-pagination="([^"]*)""#, head) {
            next = Some(decode(&token)).filter(|token| !token.is_empty());
        } else if head.contains("date-line") {
            date = date_of(&plain(body));
        } else if let Some(id) = first(r#"data-(?:custom-)?id="([^"]+)""#, head) {
            let amount = first(
                r#"(?s)class="[^"]*list-operation-item__amount[^"]*"[^>]*>(.*?)</"#,
                body,
            )
            .and_then(|text| amount_of(&plain(&text)));
            let label = first(
                r#"(?s)class="[^"]*(?:list__movement--label-(?:initial|user)|list-operation-item__label-name)[^"]*"[^>]*>(.*?)</"#,
                body,
            )
            .map(|text| plain(&text))
            .filter(|label| !label.is_empty());
            let (Some(day), Some(amount), Some(label)) = (date, amount, label) else {
                return Err(Stop::Changed("une opération illisible"));
            };
            list.push(Operation {
                id,
                day,
                amount,
                label,
                category: category(body),
                pending: body.contains("--authorization"),
            });
        }
    }
    Ok((list, next))
}

/// An amount in euros, and nothing that only looks like one.
fn amount_of(text: &str) -> Option<f64> {
    let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    first(
        r"^([+-]?\d+(?:,\d{1,2})?)€$",
        &compact.replace(['−', '–'], "-"),
    )?
    .replace(',', ".")
    .parse()
    .ok()
}

/// « −1 234,56 € ».
fn money(text: &str) -> Option<f64> {
    text.replace(['−', '–'], "-")
        .chars()
        .filter(|c| c.is_ascii_digit() || matches!(c, '-' | ','))
        .collect::<String>()
        .replace(',', ".")
        .parse()
        .ok()
}

pub(super) fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    })
}

fn form_token(page: &str) -> Option<String> {
    first(r#"(?s)form\[_token\]".*?value="(.*?)""#, page)
}

fn multipart(fields: &[(&str, &str)]) -> (String, String) {
    let boundary = "----vigie7b1c40f2d9";
    let mut body = String::new();
    for (name, value) in fields {
        let _ = write!(
            body,
            "--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
        );
    }
    let _ = write!(body, "--{boundary}--\r\n");
    (format!("multipart/form-data; boundary={boundary}"), body)
}

pub(super) fn allowed(method: &Method, path: &str) -> bool {
    let list: &[&str] = if method == Method::GET {
        &READABLE
    } else if method == Method::POST {
        &SENDABLE
    } else {
        return false;
    };
    !re(FORBIDDEN).is_match(path) && list.iter().any(|pattern| re(pattern).is_match(path))
}

/// An account of the dashboard.
#[derive(Debug, Clone, PartialEq)]
pub struct Account {
    /// What the site calls it in its addresses: 32 figures and letters, not its number.
    pub id: String,
    /// `cav`, or the kind of savings book: `livret-a`, `ldd`…
    pub kind: String,
    /// As the site writes it; only shown, never kept (D11).
    pub name: String,
    pub balance: Option<f64>,
}

/// The accounts held at BoursoBank itself. Those of other banks the site gathers
/// (`/budget/compte/`) are left out, and so are loans, cards and securities.
pub(super) fn accounts_of(page: &str) -> Vec<Account> {
    let link = re(
        r#"(?s)<a\b[^>]*href="(?:https://clients\.boursobank\.com)?/compte/(?:(cav)|epargne/([a-z0-9-]+))/([0-9a-f]{32})/?"[^>]*>"#,
    );
    let mut accounts: Vec<Account> = Vec::new();
    for found in link.captures_iter(page) {
        let id = found[3].to_owned();
        if accounts.iter().any(|known| known.id == id) {
            continue;
        }
        let tag = decode(&found[0]);
        let kind = found
            .get(1)
            .or_else(|| found.get(2))
            .map_or(String::new(), |kind| kind.as_str().to_owned());
        accounts.push(Account {
            name: first(r#"\stitle="([^"]+)""#, &tag).unwrap_or_default(),
            balance: first(r#"(?s)Solde\s*:\s*([^"]*€)"#, &tag).and_then(|text| money(&text)),
            id,
            kind,
        });
    }
    accounts
}

struct Page {
    path: String,
    body: String,
}

/// A confirmation asked on the phone.
pub struct Phone {
    id: String,
    root: String,
    state: String,
    token: String,
    until: Instant,
}

impl Phone {
    pub fn seconds_left(&self) -> u64 {
        self.until
            .saturating_duration_since(Instant::now())
            .as_secs()
    }
}

/// What the front page says of the session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Home {
    SignedIn,
    /// The phone must confirm.
    Phone,
    SignedOut,
}

pub struct Site {
    http: reqwest::Client,
    cookies: Arc<CookieStoreMutex>,
    base: Url,
    digits: [String; 10],
    /// Between two requests.
    pause: Duration,
    sent: AtomicBool,
}

impl Site {
    /// `cookies`: a session already open.
    pub fn new(
        base: &str,
        digits: [String; 10],
        pause: Duration,
        cookies: Option<CookieStore>,
    ) -> Result<Self, Stop> {
        let own = |error: String| Stop::Own(error);
        let cookies = Arc::new(CookieStoreMutex::new(cookies.unwrap_or_default()));
        let http = reqwest::Client::builder()
            .cookie_provider(Arc::clone(&cookies))
            .redirect(reqwest::redirect::Policy::none())
            .timeout(TIMEOUT)
            .user_agent(AGENT)
            .build()
            .map_err(|error| own(error.to_string()))?;
        Ok(Self {
            http,
            cookies,
            base: Url::parse(base).map_err(|error| own(error.to_string()))?,
            digits,
            pause,
            sent: AtomicBool::new(false),
        })
    }

    /// Whether the password left.
    pub fn password_sent(&self) -> bool {
        self.sent.load(Ordering::Relaxed)
    }

    /// The session, for the vault.
    pub fn cookies(&self) -> CookieStore {
        self.cookies
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn known_host(&self, url: &Url) -> bool {
        if url.origin() == self.base.origin() {
            return true;
        }
        let host = url.host_str().unwrap_or_default();
        url.scheme() == "https"
            && (host.ends_with(".boursobank.com") || host.ends_with(".boursorama.com"))
    }

    fn url(&self, path: &str) -> Result<Url, Stop> {
        self.base
            .join(path)
            .map_err(|_| Stop::Changed("une adresse"))
    }

    async fn send(
        &self,
        method: Method,
        url: Url,
        body: Option<(&str, String)>,
    ) -> Result<Response, Stop> {
        if !self.known_host(&url) || !allowed(&method, url.path()) {
            return Err(Stop::Changed("adresse hors de la liste"));
        }
        sleep(self.pause).await;
        let mut request = self.http.request(method, url);
        if let Some((kind, body)) = body {
            request = request.header("Content-Type", kind).body(body);
        }
        // The address of an error would hold an identifier.
        let answer = request
            .send()
            .await
            .map_err(|error| Stop::Unreachable(error.without_url().to_string()))?;
        let status = answer.status().as_u16();
        if status >= 500 || status == 429 || status == 403 {
            return Err(Stop::Unreachable(format!("HTTP {status}")));
        }
        Ok(answer)
    }

    /// Reads a page and follows its redirections, each one checked against the list.
    async fn page(&self, path: &str) -> Result<Page, Stop> {
        let mut url = self.url(path)?;
        for _ in 0..HOPS {
            let answer = self.send(Method::GET, url.clone(), None).await?;
            let status = answer.status();
            if status.is_redirection() {
                let target = answer
                    .headers()
                    .get("location")
                    .and_then(|value| value.to_str().ok())
                    .ok_or(Stop::Changed("redirection"))?;
                url = url.join(target).map_err(|_| Stop::Changed("redirection"))?;
                let path = url.path();
                if path.contains("infos-profil") {
                    return Err(Stop::Notice);
                }
                if path.contains("identite") {
                    return Err(Stop::Unsupported(
                        "Ton accès a plusieurs identités, personnelle et professionnelle.",
                    ));
                }
                if path.contains("deconnecter") {
                    return Err(Stop::Ended);
                }
                continue;
            }
            if !status.is_success() {
                return Err(Stop::Changed("page absente"));
            }
            let path = url.path().to_owned();
            let body = answer
                .text()
                .await
                .map_err(|error| Stop::Unreachable(error.without_url().to_string()))?;
            if body.contains(CONSENT) {
                return Err(Stop::Notice);
            }
            return Ok(Page { path, body });
        }
        Err(Stop::Changed("trop de redirections"))
    }

    /// The login page: its token, the challenge of the keypad and the key of each digit.
    async fn keypad(&self) -> Result<(String, String, Vec<String>), Stop> {
        let page = self.page("/connexion/").await?;
        let token = match first(r#"__brs_mit=([^;"'\s]+)"#, &page.body) {
            Some(value) => {
                {
                    let mut store = self.cookies.lock().unwrap_or_else(PoisonError::into_inner);
                    for cookie in [
                        "brsDomainMigration=migrated; Path=/".to_owned(),
                        format!("__brs_mit={value}; Path=/"),
                    ] {
                        store
                            .parse(&cookie, &self.base)
                            .map_err(|_| Stop::Changed("témoin de connexion"))?;
                    }
                }
                form_token(&self.page("/connexion/").await?.body)
            }
            None => form_token(&page.body),
        }
        .ok_or(Stop::Changed("jeton du formulaire"))?;
        let pad = self
            .page("/connexion/clavier-virtuel?_hinclude=1")
            .await?
            .body;
        let challenge = first(r#"data-matrix-random-challenge\]"\)\.val\("(.*?)"\)"#, &pad)
            .ok_or(Stop::Changed("défi du clavier"))?;
        Ok((token, challenge, self.keys(&pad)?))
    }

    /// Never guesses: a wrong key would count as a wrong password.
    fn keys(&self, pad: &str) -> Result<Vec<String>, Stop> {
        let mut keys = vec![String::new(); 10];
        let button =
            re(r#"(?s)<button[^>]*data-matrix-key="([A-Z]{3})".*?base64,\s*([^"]+)".*?</button>"#);
        for found in button.captures_iter(pad) {
            let image: String = found[2].split_whitespace().collect();
            let digest = hex(&Sha256::digest(image.as_bytes()));
            let digit = self
                .digits
                .iter()
                .position(|known| *known == digest)
                .ok_or(Stop::Changed("image du clavier"))?;
            keys[digit] = found[1].to_owned();
        }
        if keys.iter().collect::<BTreeSet<_>>().len() != 10 || keys.iter().any(String::is_empty) {
            return Err(Stop::Changed("touches du clavier"));
        }
        Ok(keys)
    }

    /// Sends the password, once. `true` when signed in, `false` when the phone must confirm.
    pub async fn sign_in(&self, number: &str, password: &str) -> Result<bool, Stop> {
        let (token, challenge, keys) = self.keypad().await?;
        let typed = password
            .chars()
            .map(|c| c.to_digit(10).map(|digit| keys[digit as usize].as_str()))
            .collect::<Option<Vec<_>>>()
            .ok_or(Stop::Invalid(
                "Le mot de passe ne contient que des chiffres.",
            ))?
            .join("|");
        let (kind, body) = multipart(&[
            ("form[fakePassword]", "••••••••"),
            ("form[ajx]", "1"),
            ("form[password]", &typed),
            ("form[passwordAck]", r#"{"ry":[],"pt":[],"js":true}"#),
            ("form[platformAuthenticatorAvailable]", "1"),
            ("form[matrixRandomChallenge]", &challenge),
            ("form[_token]", &token),
            ("form[clientNumber]", number),
        ]);
        let url = self.url("/connexion/saisie-mot-de-passe")?;
        // Said before it leaves: a failure on the way does not tell whether it arrived.
        self.sent.store(true, Ordering::Relaxed);
        let answer = self.send(Method::POST, url, Some((&kind, body))).await?;
        if !answer.status().is_redirection() {
            let text = answer.text().await.unwrap_or_default();
            return Err(
                if text.contains("mot de passe invalide")
                    || text.contains("Erreur d'authentification")
                {
                    Stop::Refused
                } else {
                    Stop::Changed("réponse au mot de passe")
                },
            );
        }
        self.signed_in().await
    }

    /// After a login: whether it is over, or waits for the phone.
    async fn signed_in(&self) -> Result<bool, Stop> {
        match self.home().await? {
            Home::SignedIn => Ok(true),
            Home::Phone => Ok(false),
            Home::SignedOut => Err(Stop::Changed("page après la connexion")),
        }
    }

    /// Reads the front page, which says whether the session is open.
    pub async fn home(&self) -> Result<Home, Stop> {
        let home = self.page("/").await?;
        if home.body.contains(LOGGED_IN) {
            Ok(Home::SignedIn)
        } else if home.path.starts_with("/securisation") || home.body.contains("/securisation") {
            Ok(Home::Phone)
        } else if home.path.starts_with("/connexion") || home.body.contains("href=\"/connexion/") {
            Ok(Home::SignedOut)
        } else {
            Err(Stop::Changed("page d'accueil"))
        }
    }

    /// Sends the request of confirmation to the phone.
    pub async fn ask_phone(&self, wait: Duration) -> Result<Phone, Stop> {
        self.page("/securisation").await?;
        let page = self.page("/securisation/validation").await?.body;
        if !page.contains("brs-otp-webtoapp") {
            return Err(Stop::Unsupported(
                "BoursoBank demande un code par SMS ou par e-mail, au lieu de son application.",
            ));
        }
        let changed = Stop::Changed("demande de confirmation");
        let found = (|| {
            let url = first(r#""API_URL"\s*:\s*"([^"]+)""#, &page)?;
            let url = url.replace("\\/", "/").trim_end_matches('/').to_owned();
            let user = first(r#""USER_HASH"\s*:\s*"([^"]+)""#, &page)?;
            let token = form_token(&page)?;
            let payload = first(r#"data-strong-authentication-payload="([^"]*)""#, &page)?;
            let payload: Value = serde_json::from_str(&decode(&payload)).ok()?;
            let params = &payload["challenges"][0]["parameters"]["formScreen"]["actions"]["check"]
                ["api"]["params"];
            let id = match &params["resourceId"] {
                Value::String(text) => text.clone(),
                Value::Number(number) => number.to_string(),
                _ => return None,
            };
            let state = json!({ "formState": params["formState"] }).to_string();
            Some((url, user, token, id, state))
        })();
        let (url, user, token, id, state) = found.ok_or(changed.clone())?;
        let root = format!("_user_/_{user}_/session/challenge");
        let started = self
            .ask(
                &format!("{url}/fr-FR/{root}/startwebtoapp/{id}"),
                state.clone(),
            )
            .await?;
        if started["success"] != json!(true) {
            return Err(changed);
        }
        Ok(Phone {
            id,
            root: format!("{url}/{root}"),
            state,
            token,
            until: Instant::now() + wait,
        })
    }

    async fn ask(&self, address: &str, body: String) -> Result<Value, Stop> {
        let url = Url::parse(address).map_err(|_| Stop::Changed("adresse de confirmation"))?;
        let kind = "application/json; charset=utf-8";
        self.send(Method::POST, url, Some((kind, body)))
            .await?
            .json()
            .await
            .map_err(|_| Stop::Changed("réponse de confirmation"))
    }

    /// Waits for the confirmation, asking every `every`, until the delay is over.
    pub async fn wait_phone(&self, phone: &Phone, every: Duration) -> Result<(), Stop> {
        let check = format!("{}/checkwebtoapp/{}", phone.root, phone.id);
        loop {
            if Instant::now() >= phone.until {
                return Err(Stop::Late);
            }
            sleep(every).await;
            match self.ask(&check, phone.state.clone()).await {
                Ok(answer) if answer["success"] == json!(true) => break,
                Ok(answer) if answer["qrcode"].is_string() => {
                    return Err(Stop::Unsupported(
                        "BoursoBank demande de lire un QR code avec ton téléphone.",
                    ));
                }
                // A cut of the network while waiting: the phone may still confirm.
                Ok(_) | Err(Stop::Unreachable(_)) => {}
                Err(stop) => return Err(stop),
            }
        }
        let body = format!("form%5B_token%5D={}", urlencoding::encode(&phone.token));
        let kind = "application/x-www-form-urlencoded";
        let url = self.url("/securisation/validation")?;
        self.send(Method::POST, url, Some((kind, body))).await?;
        if self.signed_in().await? {
            Ok(())
        } else {
            Err(Stop::Unsupported(
                "Ton téléphone a confirmé, mais BoursoBank demande encore une validation.",
            ))
        }
    }

    /// The bank accounts the dashboard shows.
    pub async fn accounts(&self) -> Result<Vec<Account>, Stop> {
        Ok(accounts_of(&self.inside(ACCOUNTS).await?.body))
    }

    /// A page that only an open session shows.
    async fn inside(&self, path: &str) -> Result<Page, Stop> {
        let page = self.page(path).await?;
        if page.path.starts_with("/connexion") || page.path.starts_with("/securisation") {
            return Err(Stop::Ended);
        }
        Ok(page)
    }

    /// Every operation of an account between two days.
    pub async fn operations(
        &self,
        account: &Account,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<Vec<Operation>, Stop> {
        let kind = match account.kind.as_str() {
            "cav" => "cav".to_owned(),
            book => format!("epargne/{book}"),
        };
        let path = format!("/compte/{kind}/{}/mouvements", account.id);
        let filter = [
            (
                "movementSearch[fromDate]",
                from.format("%d/%m/%Y").to_string(),
            ),
            ("movementSearch[toDate]", to.format("%d/%m/%Y").to_string()),
            ("movementSearch[advanced]", "1".to_owned()),
        ]
        .map(|(key, value)| {
            format!(
                "{}={}",
                urlencoding::encode(key),
                urlencoding::encode(&value)
            )
        })
        .join("&");
        let mut address = format!("{path}?{filter}");
        let mut list: Vec<Operation> = Vec::new();
        let (mut ids, mut tokens) = (BTreeSet::new(), BTreeSet::new());
        for number in 0..PAGES {
            let page = self.inside(&address).await?;
            if number == 0 && !page.body.contains("list__movement") {
                return Err(Stop::Changed("la liste des opérations"));
            }
            let (found, next) = operations_of(&page.body)?;
            list.extend(found.into_iter().filter(|one| ids.insert(one.id.clone())));
            let Some(token) = next else {
                return Ok(list);
            };
            if !tokens.insert(token.clone()) {
                return Err(Stop::Changed("la suite des opérations"));
            }
            address = format!(
                "{path}?rumroute=accounts.bank.movements&continuationToken={}",
                urlencoding::encode(&token)
            );
        }
        Err(Stop::Changed("trop d'opérations"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "0123456789abcdef0123456789abcdef";

    #[test]
    fn only_the_addresses_of_the_list_are_asked() {
        for path in [
            "/",
            "/connexion/",
            "/connexion/clavier-virtuel",
            "/securisation/validation",
            "/dashboard/liste-comptes",
        ] {
            assert!(allowed(&Method::GET, path), "{path}");
        }
        for kind in ["cav", "epargne/livret-a"] {
            let path = format!("/compte/{kind}/{ID}/mouvements");
            assert!(allowed(&Method::GET, &path), "{path}");
            assert!(!allowed(&Method::POST, &path), "{path}");
        }
        for path in [
            "/connexion/saisie-mot-de-passe",
            "/api/fr-FR/_user_/_abc_/session/challenge/startwebtoapp/42",
            "/api/_user_/_abc_/session/challenge/checkwebtoapp/42",
        ] {
            assert!(allowed(&Method::POST, path), "{path}");
            assert!(!allowed(&Method::GET, path), "{path}");
        }
        for path in [
            "/se-deconnecter".to_owned(),
            "/infos-profil/".into(),
            format!("/compte/cav/{ID}/"),
            format!("/compte/cav/{ID}/rib"),
            format!("/compte/cav/{ID}/mouvements/export"),
            format!("/compte/pea/{ID}/mouvements"),
            format!("/compte/cav/{ID}/virements/nouveau"),
            format!("/compte/pea/{ID}/positions"),
            "/documents/rib".into(),
            "/dashboard/liste-comptes/virement".into(),
        ] {
            assert!(!allowed(&Method::GET, &path), "{path}");
            assert!(!allowed(&Method::POST, &path), "{path}");
        }
        assert!(!allowed(&Method::DELETE, "/"));
        assert!(!allowed(&Method::POST, "/dashboard/liste-comptes"));
    }

    #[test]
    fn the_accounts_of_the_bank_are_read_and_the_others_left_out() {
        let other = "f".repeat(32);
        let book = "a".repeat(32);
        let page = format!(
            r#"<a class="c-info-box__link-wrapper" href="/compte/cav/{ID}/"
                 aria-label="Détails du compte Mon compte &amp; moi - Solde : −1 810,50 €" title="Mon compte &amp; moi">
               <a href="/compte/cav/{ID}/">le même</a>
               <a href="/budget/compte/{other}/" title="Compte de chèques ****0102" aria-label="x - Solde : 5,00 €">
               <a href="https://clients.boursobank.com/compte/epargne/livret-a/{book}/" title="LIVRET A" aria-label="Solde : 22 950,00 €">
               <a href="/compte/pea/{other}/" title="PEA"><a href="/credit/immobilier/{other}/">"#
        );
        assert_eq!(
            accounts_of(&page),
            [
                Account {
                    id: ID.into(),
                    kind: "cav".into(),
                    name: "Mon compte & moi".into(),
                    balance: Some(-1810.5),
                },
                Account {
                    id: book,
                    kind: "livret-a".into(),
                    name: "LIVRET A".into(),
                    balance: Some(22950.0),
                },
            ]
        );
    }
}
