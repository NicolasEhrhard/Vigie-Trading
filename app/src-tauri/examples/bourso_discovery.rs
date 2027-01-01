//! The survey of BoursoBank (PLAN-18, lot 169): signs in, reads the PEA and the securities account,
//! and writes what the site gives. Reads only; nothing of Vigie's database is touched.
//!
//! `cargo run --example bourso_discovery`            the survey; the credentials are typed here
//! `cargo run --example bourso_discovery -- banque`  the bank accounts instead (balances, operations)
//! `cargo run --example bourso_discovery -- virements`  the transfers to the brokers (PLAN-19, lot 176)
//! `cargo run --example bourso_discovery -- clavier` the login page alone, without credentials
//!
//! The files `rapport*.txt` hold no name, amount or identifier: what has one is only on the screen. `brut/` holds the real pages: personal data,
//! kept out of the repository (`Documents\Essai BoursoBank`) and never to be copied here.
//!
//! The steps of the login come from bourso-api, MIT License, Copyright (c) 2023 Azerpas,
//! https://github.com/azerpas/bourso-api.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use chrono::{Days, NaiveDate, Utc};
use regex::Regex;
use reqwest::{Method, Response, Url};
use reqwest_cookie_store::CookieStoreMutex;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tokio::time::sleep;

const BASE: &str = "https://clients.boursobank.com";
/// Says the system, and claims no browser.
const AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64)";
const LOGGED_IN: &str = "href=\"/se-deconnecter\"";
const ACCOUNTS: &str = "/dashboard/liste-comptes?rumroute=dashboard.new_accounts&_hinclude=1";
const PHONE_WAIT: Duration = Duration::from_secs(120);
/// A search of documents over more than two years is refused.
const WINDOW_DAYS: u64 = 700;
const DOCUMENT_PAGES: usize = 15;
const MOVEMENT_PAGES: usize = 40;
const PDF_KEPT: usize = 8;
/// Minutes without a request before each check of the session.
const IDLE_MINUTES: [u64; 5] = [5, 15, 30, 60, 120];

/// SHA-256 of the image of each digit, 0 to 9.
const DIGITS: [&str; 10] = [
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

/// The pages the survey may ask for. Everything else is refused before it is sent.
const READABLE: [&str; 9] = [
    r"^/$",
    r"^/connexion/$",
    r"^/connexion/clavier-virtuel$",
    r"^/securisation(/validation)?/?$",
    r"^/dashboard(/liste-comptes)?/?$",
    r"^/x-domain-authentification/",
    r"^/compte/(0%(25)?pea|pea|pea-pme|ord)/[0-9a-f]{32}/(positions|mouvements)?$",
    r"/_user_/_[^/]+_/trading/accounts/summary/[0-9a-f]{32}$",
    r"^/documents/|/files/download",
];
/// The bank accounts, asked for only when the survey is of the bank.
const BANK: &str =
    r"^(/compte/cav|/compte/epargne/[a-z0-9-]+|/budget/compte)/[0-9a-f]{32}(/|/mouvements)?$";
/// The only requests that are not a reading: the login and the confirmation on the phone.
const SENDABLE: [&str; 3] = [
    r"^/connexion/saisie-mot-de-passe$",
    r"/_user_/_[^/]+_/session/challenge/(start|check)webtoapp/[^/]+$",
    r"^/securisation/validation$",
];
const FORBIDDEN: &str =
    r"(?i)virement|transfer|/order|passer|identite|infos-profil|deconnecter|souscri|supprim|resili";

/// The words of an operation that may be written in the report; the others become `…`.
const OPERATION_WORDS: &str = "ACHAT VENTE COMPTANT ETR SRD VIREMENT VERSEMENT RETRAIT COUPON \
    COUPONS DIVIDENDE DIVIDENDES DROIT DROITS GARDE COMMISSION FRAIS COURTAGE TAXE TTF IMPOT \
    PRELEVEMENT SOCIAUX REMBOURSEMENT SOUSCRIPTION RACHAT ATTRIBUTION DETACHEMENT OST FUSION \
    DIVISION TRANSFERT TITRES ESPECES INTERETS REGULARISATION SUR DE DES DU EN ACTIONS OPC";

type Res<T> = Result<T, String>;

fn re(pattern: &str) -> Regex {
    Regex::new(pattern).expect("pattern")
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

/// Identifiers and figures out of a path or a label.
fn masked(text: &str) -> String {
    let text = re(r"[0-9a-fA-F]{16,}").replace_all(text, "<id>");
    re(r"\d").replace_all(&text, "#").into_owned()
}

fn operation_shape(label: &str) -> String {
    let known: BTreeSet<&str> = OPERATION_WORDS.split_whitespace().collect();
    let mut words: Vec<String> = Vec::new();
    for word in label.split_whitespace() {
        let upper = word.to_uppercase().replace(['É', 'È', 'Ê'], "E");
        let word = if known.contains(upper.as_str()) {
            upper
        } else {
            "…".to_owned()
        };
        if words.last() != Some(&word) || word != "…" {
            words.push(word);
        }
    }
    words.join(" ")
}

fn allowed(method: &Method, url: &Url, bank: bool) -> bool {
    let path = url.path();
    if re(FORBIDDEN).is_match(path) {
        return false;
    }
    let list: &[&str] = if method == Method::GET {
        &READABLE
    } else if method == Method::POST {
        &SENDABLE
    } else {
        return false;
    };
    list.iter().any(|pattern| re(pattern).is_match(path))
        || (bank && method == Method::GET && re(BANK).is_match(path))
}

struct Site {
    http: reqwest::Client,
    cookies: Arc<CookieStoreMutex>,
    base: Url,
    digits: [String; 10],
    pause: Duration,
    /// Whether the bank accounts may be read.
    bank: bool,
}

struct Page {
    path: String,
    status: u16,
    body: String,
}

/// What the page of a signed in customer says of the service behind it.
struct Service {
    url: String,
    user: String,
}

impl Site {
    fn new(base: &str, digits: [String; 10], pause: Duration) -> Res<Self> {
        let cookies = Arc::new(CookieStoreMutex::default());
        let http = reqwest::Client::builder()
            .cookie_provider(Arc::clone(&cookies))
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(40))
            .user_agent(AGENT)
            .build()
            .map_err(|e| e.to_string())?;
        let base = Url::parse(base).map_err(|e| e.to_string())?;
        Ok(Self {
            http,
            cookies,
            base,
            digits,
            pause,
            bank: false,
        })
    }

    fn known_host(&self, url: &Url) -> bool {
        if url.origin() == self.base.origin() {
            return true;
        }
        let host = url.host_str().unwrap_or_default();
        url.scheme() == "https"
            && (host.ends_with(".boursobank.com") || host.ends_with(".boursorama.com"))
    }

    async fn send(&self, method: Method, url: Url, body: Option<(&str, String)>) -> Res<Response> {
        if !self.known_host(&url) || !allowed(&method, &url, self.bank) {
            return Err(format!(
                "adresse hors de la liste, rien envoyé : {method} {}",
                masked(url.path())
            ));
        }
        sleep(self.pause).await;
        let mut request = self.http.request(method, url);
        if let Some((kind, body)) = body {
            request = request.header("Content-Type", kind).body(body);
        }
        // The address of an error would hold an identifier.
        request
            .send()
            .await
            .map_err(|e| format!("réseau : {}", e.without_url()))
    }

    fn url(&self, path: &str) -> Res<Url> {
        self.base.join(path).map_err(|e| e.to_string())
    }

    /// Reads a page and follows its redirections, each one checked against the list.
    async fn page(&self, path: &str) -> Res<Page> {
        let mut url = self.url(path)?;
        for _ in 0..8 {
            let answer = self.send(Method::GET, url.clone(), None).await?;
            let status = answer.status();
            if status.is_redirection() {
                let target = answer
                    .headers()
                    .get("location")
                    .and_then(|value| value.to_str().ok())
                    .ok_or("redirection sans adresse")?;
                url = url.join(target).map_err(|e| e.to_string())?;
                if url.path().contains("infos-profil") {
                    return Err(NOTICE.into());
                }
                if url.path().contains("identite") {
                    return Err(
                        "l'accès a plusieurs identités (personnelle et professionnelle) : pas prévu"
                            .into(),
                    );
                }
                if url.path().contains("deconnecter") {
                    return Err("session finie".into());
                }
                continue;
            }
            let path = url.path().to_owned();
            let body = answer
                .text()
                .await
                .map_err(|e| e.without_url().to_string())?;
            return Ok(Page {
                path,
                status: status.as_u16(),
                body,
            });
        }
        Err("trop de redirections".into())
    }

    /// The login page: its token, the challenge of the keypad and the key of each digit.
    async fn keypad(&self) -> Res<(String, String, Vec<String>)> {
        let page = self.page("/connexion/").await?;
        let token = match first(r#"__brs_mit=([^;"'\s]+)"#, &page.body) {
            Some(value) => {
                {
                    let mut store = self.cookies.lock().map_err(|e| e.to_string())?;
                    for cookie in [
                        "brsDomainMigration=migrated; Path=/".to_owned(),
                        format!("__brs_mit={value}; Path=/"),
                    ] {
                        store
                            .parse(&cookie, &self.base)
                            .map_err(|e| e.to_string())?;
                    }
                }
                form_token(&self.page("/connexion/").await?.body)
            }
            None => form_token(&page.body),
        }
        .ok_or("page de connexion différente : jeton du formulaire absent")?;
        let pad = self
            .page("/connexion/clavier-virtuel?_hinclude=1")
            .await?
            .body;
        let challenge = first(r#"data-matrix-random-challenge\]"\)\.val\("(.*?)"\)"#, &pad)
            .ok_or("clavier différent : défi absent")?;
        Ok((token, challenge, self.keys(&pad)?))
    }

    /// Never guesses: a wrong key would count as a wrong password.
    fn keys(&self, pad: &str) -> Res<Vec<String>> {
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
                .ok_or("clavier différent : image inconnue")?;
            keys[digit] = found[1].to_owned();
        }
        if keys.iter().collect::<BTreeSet<_>>().len() != 10 || keys.iter().any(String::is_empty) {
            return Err("clavier différent : dix chiffres attendus".into());
        }
        Ok(keys)
    }

    /// Sends the password once. `true` when signed in, `false` when the phone must confirm.
    async fn sign_in(&self, number: &str, password: &str) -> Res<bool> {
        let (token, challenge, keys) = self.keypad().await?;
        let typed = password
            .chars()
            .map(|c| c.to_digit(10).map(|digit| keys[digit as usize].as_str()))
            .collect::<Option<Vec<_>>>()
            .ok_or("le mot de passe ne contient que des chiffres")?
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
        let answer = self.send(Method::POST, url, Some((&kind, body))).await?;
        let status = answer.status().as_u16();
        if status != 302 {
            let text = answer.text().await.unwrap_or_default();
            return Err(
                if text.contains("mot de passe invalide")
                    || text.contains("Erreur d'authentification")
                {
                    "numéro client ou mot de passe refusé. Vérifie-les sur le site avant de \
                     relancer : trop d'erreurs bloquent l'accès"
                        .into()
                } else {
                    format!("connexion refusée, réponse {status} inattendue")
                },
            );
        }
        self.signed_in().await
    }

    async fn signed_in(&self) -> Res<bool> {
        let home = self.page("/").await?;
        if home.body.contains("name=\"ConsentType\"") {
            return Err(NOTICE.into());
        }
        if home.body.contains(LOGGED_IN) {
            return Ok(true);
        }
        if home.path.starts_with("/securisation") || home.body.contains("/securisation") {
            return Ok(false);
        }
        Err(format!(
            "page inattendue après la connexion : {} {}",
            home.status,
            masked(&home.path)
        ))
    }

    async fn confirm_on_phone(&self, every: Duration) -> Res<()> {
        self.page("/securisation").await?;
        let page = self.page("/securisation/validation").await?.body;
        if page.contains("name=\"ConsentType\"") {
            return Err(NOTICE.into());
        }
        if !page.contains("brs-otp-webtoapp") {
            return Err(
                "BoursoBank demande un code par SMS ou e-mail, pas l'application : pas prévu"
                    .into(),
            );
        }
        let service = service(&page)?;
        let token = form_token(&page).ok_or("jeton de validation absent")?;
        let payload = first(r#"data-strong-authentication-payload="([^"]*)""#, &page)
            .ok_or("demande de validation illisible")?;
        let payload: Value = serde_json::from_str(&decode(&payload))
            .map_err(|_| "demande de validation illisible")?;
        let params = &payload["challenges"][0]["parameters"]["formScreen"]["actions"]["check"]
            ["api"]["params"];
        let id = match &params["resourceId"] {
            Value::String(text) => text.clone(),
            Value::Number(number) => number.to_string(),
            _ => return Err("demande de validation sans numéro".into()),
        };
        let state = json!({ "formState": params["formState"] }).to_string();
        let ask = |path: String| {
            let body = state.clone();
            async move {
                let url = Url::parse(&path).map_err(|e| e.to_string())?;
                let kind = "application/json; charset=utf-8";
                let answer = self.send(Method::POST, url, Some((kind, body))).await?;
                let status = answer.status().as_u16();
                answer
                    .json::<Value>()
                    .await
                    .map_err(|_| format!("validation : réponse {status} illisible"))
            }
        };
        let root = format!("_user_/_{}_/session/challenge", service.user);
        let started = ask(format!("{}/fr-FR/{root}/startwebtoapp/{id}", service.url)).await?;
        if started["success"] != json!(true) {
            return Err("la demande de confirmation n'est pas partie".into());
        }
        println!("Confirme la connexion dans l'application BoursoBank sur ton téléphone (2 min).");
        let start = tokio::time::Instant::now();
        loop {
            sleep(every).await;
            let answer = ask(format!("{}/{root}/checkwebtoapp/{id}", service.url)).await?;
            if answer["success"] == json!(true) {
                break;
            }
            if answer["qrcode"].is_string() {
                return Err("BoursoBank demande de lire un QR code : pas prévu".into());
            }
            if start.elapsed() > PHONE_WAIT {
                return Err("connexion non confirmée à temps".into());
            }
        }
        let body = format!("form%5B_token%5D={}", urlencoding::encode(&token));
        let kind = "application/x-www-form-urlencoded";
        let url = self.url("/securisation/validation")?;
        self.send(Method::POST, url, Some((kind, body))).await?;
        if self.signed_in().await? {
            Ok(())
        } else {
            Err("confirmée sur le téléphone, mais BoursoBank demande encore une validation".into())
        }
    }
}

const NOTICE: &str = "BoursoBank affiche un avis à lire (fraude, par exemple). Ouvre son site, \
    valide l'avis, puis relance l'outil";

fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    })
}

fn form_token(page: &str) -> Option<String> {
    first(r#"(?s)form\[_token\]".*?value="(.*?)""#, page)
}

fn service(page: &str) -> Res<Service> {
    let url = first(r#""API_URL"\s*:\s*"([^"]+)""#, page).ok_or("adresse du service absente")?;
    let user = first(r#""USER_HASH"\s*:\s*"([^"]+)""#, page).ok_or("session non reconnue")?;
    Ok(Service {
        url: url.replace("\\/", "/").trim_end_matches('/').to_owned(),
        user,
    })
}

fn multipart(fields: &[(&str, &str)]) -> (String, String) {
    let boundary = "----essai7b1c40f2d9";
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

/// The accounts of the stock exchange part of the dashboard: `(kind, identifier)`. The accounts of
/// the bank are neither read nor counted by name.
fn trading_accounts(page: &str) -> Vec<(String, String)> {
    let link = re(r#"/compte/(0%(?:25)?pea|pea-pme|pea|ord)/([0-9a-f]{32})"#);
    let mut accounts = Vec::new();
    for found in link.captures_iter(page) {
        let account = (found[1].to_owned(), found[2].to_owned());
        if !accounts.contains(&account) {
            accounts.push(account);
        }
    }
    accounts
}

/// The kind of each account shown and the parts of the dashboard, without name, amount or identifier.
fn dashboard_shape(page: &str) -> (BTreeMap<String, usize>, BTreeSet<String>) {
    let mut links = BTreeMap::new();
    for found in re(r#"href="([^"]*/compte/[^"]*)""#).captures_iter(page) {
        let link = decode(&found[1]);
        let path = link.split(['?', '#']).next().unwrap_or_default();
        *links.entry(masked(path)).or_default() += 1;
    }
    let parts = re(r"data-summary-([a-z-]+)")
        .captures_iter(page)
        .map(|found| found[1].to_owned())
        .collect();
    (links, parts)
}

struct Table {
    headers: Vec<String>,
    rows: Vec<Vec<String>>,
}

fn tables(page: &str) -> Vec<Table> {
    let cells = |html: &str, tag: &str| -> Vec<String> {
        re(&format!(r"(?s)<{tag}\b[^>]*>(.*?)</{tag}>"))
            .captures_iter(html)
            .map(|found| plain(&found[1]))
            .collect()
    };
    re(r"(?s)<table\b.*?</table>")
        .find_iter(page)
        .map(|table| Table {
            headers: cells(table.as_str(), "th"),
            rows: re(r"(?s)<tr\b.*?</tr>")
                .find_iter(table.as_str())
                .map(|row| cells(row.as_str(), "td"))
                .filter(|row| !row.is_empty())
                .collect(),
        })
        .collect()
}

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
    let month = months.iter().position(|month| name.starts_with(month))? as u32 + 1;
    NaiveDate::from_ymd_opt(found[3].parse().ok()?, month, found[1].parse().ok()?)
}

fn has_isin(text: &str) -> bool {
    re(r"\b[A-Z]{2}[A-Z0-9]{9}\d\b").is_match(text)
}

/// The keys of an answer with the type of each value, and no value.
fn shape(value: &Value, name: &str, into: &mut BTreeSet<String>) {
    match value {
        Value::Object(map) => {
            for (key, value) in map {
                shape(value, &format!("{name}.{key}"), into);
            }
        }
        Value::Array(list) => {
            for value in list {
                shape(value, &format!("{name}[]"), into);
            }
        }
        other => {
            let kind = match other {
                Value::Null => "null",
                Value::Bool(_) => "bool",
                Value::Number(_) => "nombre",
                _ => "texte",
            };
            into.insert(format!("{name} : {kind}"));
        }
    }
}

fn amount(value: &Value) -> Option<f64> {
    value.as_f64().or_else(|| value["value"].as_f64())
}

/// Writes the report after each step, so that a failure leaves what was learnt.
struct Report {
    folder: PathBuf,
    file: &'static str,
    text: String,
}

impl Report {
    fn new(folder: PathBuf, file: &'static str) -> Res<Self> {
        std::fs::create_dir_all(folder.join("brut")).map_err(|e| e.to_string())?;
        Ok(Self {
            folder,
            file,
            text: format!(
                "Essai BoursoBank, lot 169, {}\n",
                Utc::now().format("%d/%m/%Y")
            ),
        })
    }

    fn line(&mut self, text: impl AsRef<str>) {
        println!("{}", text.as_ref());
        self.text.push_str(text.as_ref());
        self.text.push('\n');
        if let Err(e) = std::fs::write(self.folder.join(self.file), &self.text) {
            eprintln!("rapport non écrit : {e}");
        }
    }

    fn raw(&self, name: &str, bytes: &[u8]) {
        if let Err(e) = std::fs::write(self.folder.join("brut").join(name), bytes) {
            eprintln!("{name} non écrit : {e}");
        }
    }
}

async fn survey(site: &Site, report: &mut Report) -> Res<()> {
    let home = site.page("/").await?;
    let service = service(&home.body)?;
    let dashboard = site.page(ACCOUNTS).await?;
    let (links, parts) = dashboard_shape(&dashboard.body);
    report.line(format!("Comptes affichés : {links:?}"));
    report.line(format!("Parties du tableau de bord : {parts:?}"));
    let accounts = trading_accounts(&dashboard.body);
    if accounts.is_empty() {
        return Err(format!(
            "aucun PEA ni compte-titres trouvé (page {}, {} liens de comptes)",
            dashboard.status,
            dashboard.body.matches("/compte/").count()
        ));
    }
    report.line(format!("Comptes de bourse : {}", accounts.len()));
    for (index, (kind, id)) in accounts.iter().enumerate() {
        let name = format!("{}-{kind}", index + 1).replace('%', "");
        report.line(format!("\n== Compte {name}"));
        let mut opened = None;
        match summary(site, &service, id, &name, report).await {
            Ok(date) => opened = date,
            Err(e) => report.line(format!("Résumé : ÉCHEC, {e}")),
        }
        if let Err(e) = positions(site, kind, id, &name, report).await {
            report.line(format!("Page des positions : ÉCHEC, {e}"));
        }
        if let Err(e) = movements(site, kind, id, &name, report).await {
            report.line(format!("Mouvements : ÉCHEC, {e}"));
        }
        if let Err(e) = documents(site, id, opened, &name, report).await {
            report.line(format!("Documents : ÉCHEC, {e}"));
        }
    }
    Ok(())
}

/// The summary; returns the date the account was opened.
async fn summary(
    site: &Site,
    service: &Service,
    id: &str,
    name: &str,
    report: &mut Report,
) -> Res<Option<NaiveDate>> {
    let url = Url::parse(&format!(
        "{}/_user_/_{}_/trading/accounts/summary/{id}\
         ?_host=tradingboard.boursobank.com&position=ACCOUNTING&responseFormat=true",
        service.url, service.user
    ))
    .map_err(|e| e.to_string())?;
    let answer = site.send(Method::GET, url, None).await?;
    let status = answer.status();
    let bytes = answer
        .bytes()
        .await
        .map_err(|e| e.without_url().to_string())?;
    report.raw(&format!("{name}-resume.json"), &bytes);
    let value: Value =
        serde_json::from_slice(&bytes).map_err(|_| format!("réponse {status} illisible"))?;
    let sections = value.as_array().cloned().unwrap_or_default();
    let account = sections
        .iter()
        .map(|section| &section["account"])
        .find(|account| account.is_object())
        .cloned()
        .unwrap_or_default();
    let lines = sections
        .iter()
        .flat_map(|section| [&section["positions"], &section["funds"]])
        .filter_map(Value::as_array)
        .max_by_key(|list| list.len())
        .cloned()
        .unwrap_or_default();
    report.line(format!("Résumé : {status}, {} positions", lines.len()));
    let with_isin = lines
        .iter()
        .filter(|line| line["isin"].as_str().is_some_and(has_isin))
        .count();
    report.line(format!("  avec ISIN : {with_isin}"));
    let sum: f64 = lines
        .iter()
        .filter_map(|line| amount(&line["amount"]))
        .sum();
    let near = |a: Option<f64>, b: Option<f64>| match (a, b) {
        (Some(a), Some(b)) if (a - b).abs() <= 0.05 => "oui",
        (Some(_), Some(_)) => "NON",
        _ => "inconnu",
    };
    let (cash, valuation, total) = (
        amount(&account["cash"]),
        amount(&account["valuation"]),
        amount(&account["total"]),
    );
    report.line(format!(
        "  positions = valeur des titres : {} ; titres + espèces = total : {}",
        near(Some(sum), valuation),
        near(valuation.zip(cash).map(|(a, b)| a + b), total)
    ));
    report.line(format!(
        "  versements annoncés : {}",
        match amount(&account["contribution"]) {
            Some(0.0) => "zéro",
            Some(_) => "oui",
            None => "non",
        }
    ));
    let mut keys = BTreeSet::new();
    shape(&value, "", &mut keys);
    report.line(format!(
        "  champs :\n    {}",
        keys.into_iter().collect::<Vec<_>>().join("\n    ")
    ));
    Ok(account["activationDate"]
        .as_str()
        .and_then(|text| text.get(..10)?.parse().ok()))
}

async fn positions(site: &Site, kind: &str, id: &str, name: &str, report: &mut Report) -> Res<()> {
    let page = site.page(&format!("/compte/{kind}/{id}/positions")).await?;
    report.raw(&format!("{name}-positions.html"), page.body.as_bytes());
    for table in tables(&page.body) {
        report.line(format!(
            "Page des positions : {} lignes, colonnes {:?}",
            table.rows.len(),
            table.headers
        ));
    }
    Ok(())
}

async fn movements(site: &Site, kind: &str, id: &str, name: &str, report: &mut Report) -> Res<()> {
    let mut next = Some(format!("/compte/{kind}/{id}/mouvements"));
    let (mut pages, mut rows, mut isins) = (0, 0, 0);
    let mut dates = BTreeSet::new();
    let mut labels: BTreeMap<String, usize> = BTreeMap::new();
    let mut seen = BTreeSet::new();
    while let Some(path) = next.take() {
        if pages == MOVEMENT_PAGES || !seen.insert(path.clone()) {
            break;
        }
        let page = site.page(&path).await?;
        pages += 1;
        report.raw(
            &format!("{name}-mouvements-{pages}.html"),
            page.body.as_bytes(),
        );
        for table in tables(&page.body) {
            if pages == 1 {
                report.line(format!("Mouvements : colonnes {:?}", table.headers));
                let widths: BTreeSet<usize> = table.rows.iter().map(Vec::len).collect();
                report.line(format!("  cellules par ligne : {widths:?}"));
            }
            for row in &table.rows {
                rows += 1;
                dates.extend(row.first().and_then(|cell| date_of(cell)));
                isins += usize::from(row.iter().any(|cell| has_isin(cell)));
                let label = row.get(2).map(|cell| operation_shape(cell));
                *labels.entry(label.unwrap_or_default()).or_default() += 1;
            }
        }
        if pages == 1 {
            // The period and the export of the page: what a longer history would need.
            let fields: BTreeSet<String> = re(r#"<(?:select|input)\b[^>]*\bname="([^"]+)""#)
                .captures_iter(&page.body)
                .map(|found| masked(&found[1]))
                .collect();
            report.line(format!("  champs du formulaire : {fields:?}"));
            let periods: BTreeSet<String> = re(r"(?s)<option\b[^>]*>(.*?)</option>")
                .captures_iter(&page.body)
                .map(|found| plain(&found[1]))
                .filter(|text| re(r"(?i)\b(mois|ans?|jours?|semaines?)\b").is_match(text))
                .collect();
            report.line(format!("  périodes proposées : {periods:?}"));
            for found in re(r#"href="([^"]*(?i:export)[^"]*)""#).captures_iter(&page.body) {
                let link = decode(&found[1]);
                let (path, query) = link.split_once('?').unwrap_or((&link, ""));
                let names: Vec<&str> = query
                    .split('&')
                    .map(|pair| pair.split('=').next().unwrap_or_default())
                    .collect();
                report.line(format!("  lien d'export : {} {names:?}", masked(path)));
            }
        }
        next = re(r#"(?s)pagination__next.*?href="([^"]+)""#)
            .captures(&page.body)
            .map(|found| decode(&found[1]))
            .filter(|link| !link.starts_with('#'));
    }
    let month = |date: Option<&NaiveDate>| {
        date.map_or("inconnu".to_owned(), |date| {
            date.format("%m/%Y").to_string()
        })
    };
    report.line(format!(
        "  {rows} lignes en {pages} pages, {isins} avec ISIN, de {} à {}",
        month(dates.first()),
        month(dates.last())
    ));
    report.line(format!("  opérations : {labels:?}"));
    Ok(())
}

/// An operation of a bank account, kept in memory only.
struct Operation {
    id: String,
    date: NaiveDate,
    amount: f64,
    label: String,
    /// Not booked yet: a card payment the bank only authorised.
    pending: bool,
    category: Option<String>,
}

fn money(text: &str) -> Option<f64> {
    let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    let compact = compact.replace(['−', '–'], "-");
    first(r"([+-]?\d+(?:,\d{1,2})?)€", &compact)?
        .replace(',', ".")
        .parse()
        .ok()
}

/// The bank accounts of the dashboard: the path of each one, and its balance.
fn bank_accounts(page: &str, base: &Url) -> Vec<(String, Option<f64>)> {
    let mut accounts: Vec<(String, Option<f64>)> = Vec::new();
    for tag in re(r#"(?s)<a\b[^>]*href="([^"]*/compte/[^"]*)"[^>]*>"#).captures_iter(page) {
        let Ok(url) = base.join(&decode(&tag[1])) else {
            continue;
        };
        let path = url.path().trim_end_matches('/').to_owned();
        if re(BANK).is_match(&path) && !accounts.iter().any(|(known, _)| *known == path) {
            let balance = first(r#"(?s)Solde\s*:\s*([^"]*€)"#, &decode(&tag[0]));
            accounts.push((path, balance.and_then(|text| money(&text))));
        }
    }
    accounts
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

/// The tags around the category of an operation, without any text, icon or value.
fn category_shape(page: &str) -> String {
    let Some(start) = page.find("list-operation-item__category") else {
        return "absente".into();
    };
    let start = page[..start].rfind('<').unwrap_or(start);
    re(r"<(/?[a-z]+)\b([^>]*)>")
        .captures_iter(&page[start..])
        .take(8)
        .map(|tag| {
            let classes: Vec<String> = first(r#"class="([^"]*)""#, &tag[2])
                .unwrap_or_default()
                .split_whitespace()
                .filter(|class| !class.starts_with("fa-"))
                .map(masked)
                .collect();
            let names: Vec<String> = re(r"\s([a-z-]+)=")
                .captures_iter(&tag[2])
                .map(|name| name[1].to_owned())
                .filter(|name| name != "class")
                .collect();
            format!("<{} .{} {}>", &tag[1], classes.join("."), names.join(" "))
        })
        .collect()
}

/// The operations of a page, the lines it could not read, and the token of the next page.
fn operations(page: &str) -> (Vec<Operation>, usize, Option<String>) {
    let (mut list, mut unread, mut next, mut date) = (Vec::new(), 0, None, None);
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
            .and_then(|text| money(&plain(&text)));
            let label = first(
                r#"(?s)class="[^"]*(?:list__movement--label-(?:initial|user)|list-operation-item__label-name)[^"]*"[^>]*>(.*?)</"#,
                body,
            )
            .map(|text| plain(&text));
            match (date, amount, label) {
                (Some(date), Some(amount), Some(label)) if !label.is_empty() => {
                    list.push(Operation {
                        id,
                        date,
                        amount,
                        label,
                        pending: body.contains("--authorization"),
                        category: category(body),
                    });
                }
                _ => unread += 1,
            }
        }
    }
    (list, unread, next)
}

fn operation_kind(label: &str) -> &'static str {
    let label = label.to_uppercase().replace(['É', 'È'], "E");
    let starts = |words: &[&str]| words.iter().any(|word| label.starts_with(word));
    if label.contains("CARTE") || starts(&["CB ", "PAIEMENT "]) {
        "carte"
    } else if starts(&["VIR"]) {
        "virement"
    } else if starts(&["PRLV", "PRELEVEMENT"]) {
        "prélèvement"
    } else if starts(&["CHQ", "CHEQUE"]) {
        "chèque"
    } else if starts(&["RETRAIT"]) {
        "retrait"
    } else {
        "autre"
    }
}

/// The part of a label that stays from one month to the next.
fn merchant(label: &str) -> String {
    label
        .to_uppercase()
        .split_whitespace()
        .filter(|word| !word.chars().any(|c| c.is_ascii_digit()))
        .collect::<Vec<_>>()
        .join(" ")
}

/// The names of classes and attributes of the lines of a page: its structure, and no value.
fn structure(page: &str) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    for row in re(r"(?s)<li\b.*?</li>").find_iter(page) {
        let row = row.as_str();
        if !row.contains("movement") && !row.contains("operation") {
            continue;
        }
        for found in re(r#"class="([^"]*)""#).captures_iter(row) {
            names.extend(found[1].split_whitespace().map(masked));
        }
        for found in re(r"\s(data-[a-z-]+)=").captures_iter(row) {
            names.insert(found[1].to_owned());
        }
    }
    names
}

fn months_of<'a>(dates: impl Iterator<Item = &'a NaiveDate> + Clone) -> String {
    match (dates.clone().min(), dates.max()) {
        (Some(from), Some(to)) => format!("de {} à {}", from.format("%m/%Y"), to.format("%m/%Y")),
        _ => "aucune date".into(),
    }
}

async fn bank_survey(site: &Site, report: &mut Report) -> Res<()> {
    let dashboard = site.page(ACCOUNTS).await?;
    let (links, parts) = dashboard_shape(&dashboard.body);
    report.line(format!("Comptes affichés : {links:?}"));
    report.line(format!("Parties du tableau de bord : {parts:?}"));
    let accounts = bank_accounts(&dashboard.body, &site.base);
    if accounts.is_empty() {
        return Err("aucun compte bancaire reconnu".into());
    }
    for (index, (path, balance)) in accounts.iter().enumerate() {
        let name = format!("banque-{}", index + 1);
        report.line(format!("\n== {name} : {}", masked(path)));
        report.line(format!(
            "Solde lu : {}",
            if balance.is_some() { "oui" } else { "NON" }
        ));
        if let Err(e) = bank_operations(site, path, &name, report).await {
            report.line(format!("Opérations : ÉCHEC, {e}"));
        }
    }
    Ok(())
}

/// Reads the operations between two dates, `pages` at most; `true` when some are left.
async fn read_period(
    site: &Site,
    path: &str,
    (from, to): (NaiveDate, NaiveDate),
    pages: usize,
    keep: Option<(&str, &mut Report)>,
) -> Res<(Vec<Operation>, usize, bool)> {
    let filter = [
        ("movementSearch[fromDate]", from.format("%d/%m/%Y")),
        ("movementSearch[toDate]", to.format("%d/%m/%Y")),
        ("movementSearch[advanced]", to.format("1")),
    ]
    .iter()
    .map(|(key, value)| {
        format!(
            "{}={}",
            urlencoding::encode(key),
            urlencoding::encode(&value.to_string())
        )
    })
    .collect::<Vec<_>>()
    .join("&");
    let mut address = format!("{path}/mouvements?{filter}");
    let (mut list, mut unread, mut keep) = (Vec::<Operation>::new(), 0, keep);
    let (mut ids, mut tokens) = (BTreeSet::new(), BTreeSet::new());
    for _ in 0..pages {
        let page = site.page(&address).await?;
        if page.status != 200 {
            return Err(format!("réponse {}", page.status));
        }
        let (found, missed, next) = operations(&page.body);
        if let Some((name, report)) = keep.take() {
            // One page is enough to know the format.
            report.raw(&format!("{name}-operations.html"), page.body.as_bytes());
            report.line(format!(
                "Page des opérations : liste {}, {} lignes lues, {missed} illisibles",
                if page.body.contains("list__movement") {
                    "présente"
                } else {
                    "ABSENTE"
                },
                found.len()
            ));
            report.line(format!("  structure : {:?}", structure(&page.body)));
        }
        unread += missed;
        list.extend(found.into_iter().filter(|o| ids.insert(o.id.clone())));
        let Some(token) = next.filter(|token| tokens.insert(token.clone())) else {
            return Ok((list, unread, false));
        };
        address = format!(
            "{path}/mouvements?rumroute=accounts.bank.movements&continuationToken={}",
            urlencoding::encode(&token)
        );
    }
    Ok((list, unread, true))
}

async fn bank_operations(site: &Site, path: &str, name: &str, report: &mut Report) -> Res<()> {
    let today = Utc::now().date_naive();
    let year = (today - Days::new(395), today);
    let (list, unread, more) =
        read_period(site, path, year, MOVEMENT_PAGES, Some((name, report))).await?;
    report.line(format!(
        "Treize mois demandés : {} opérations, {}, {unread} illisibles{}",
        list.len(),
        months_of(list.iter().map(|o| &o.date)),
        if more { ", il en reste" } else { "" }
    ));
    let mut kinds: BTreeMap<&str, usize> = BTreeMap::new();
    for operation in &list {
        *kinds.entry(operation_kind(&operation.label)).or_default() += 1;
    }
    let merchants: BTreeSet<String> = list.iter().map(|o| merchant(&o.label)).collect();
    report.line(format!(
        "  sortes : {kinds:?} ; {} libellés différents",
        merchants.len()
    ));
    // Older periods: one page each, to know how far the history goes.
    for years in [2, 3, 5, 8] {
        let to = today - Days::new(365 * years);
        let period = (to - Days::new(90), to);
        match read_period(site, path, period, 1, None).await {
            Ok((old, ..)) => report.line(format!(
                "  il y a {years} ans : {} opérations, {}{}",
                old.len(),
                months_of(old.iter().map(|o| &o.date)),
                if old.iter().any(|o| o.date < period.0 || o.date > period.1) {
                    ", HORS de la période demandée"
                } else {
                    ""
                }
            )),
            Err(e) => report.line(format!("  il y a {years} ans : ÉCHEC, {e}")),
        }
    }
    Ok(())
}

/// The second survey (PLAN-19, lot 176): categories, payments in waiting, transfers to the brokers.
async fn transfers_survey(
    site: &Site,
    report: &mut Report,
    others: &Res<Vec<Movement>>,
) -> Res<Vec<Snapshot>> {
    let dashboard = site.page(ACCOUNTS).await?;
    let accounts = bank_accounts(&dashboard.body, &site.base);
    if accounts.is_empty() {
        return Err("aucun compte bancaire reconnu".into());
    }
    let today = Utc::now().date_naive();
    let mut snapshots = Vec::new();
    for (index, (path, balance)) in accounts.iter().enumerate() {
        report.line(format!("\n== banque-{} : {}", index + 1, masked(path)));
        let page = site.page(&format!("{path}/mouvements")).await?;
        report.line(format!(
            "Place de la catégorie : {}",
            category_shape(&page.body)
        ));
        let period = (today - Days::new(395), today);
        let (list, unread, more) = read_period(site, path, period, MOVEMENT_PAGES, None).await?;
        report.line(format!(
            "{} opérations, {}, {unread} illisibles{}",
            list.len(),
            months_of(list.iter().map(|o| &o.date)),
            if more { ", il en reste" } else { "" }
        ));
        let pending: Vec<&Operation> = list.iter().filter(|o| o.pending).collect();
        report.line(format!(
            "En attente : {}, {}",
            pending.len(),
            months_of(pending.iter().map(|o| &o.date))
        ));
        let categories: BTreeSet<&str> =
            list.iter().filter_map(|o| o.category.as_deref()).collect();
        report.line(format!(
            "Catégorie lue : {} opérations sur {}, {} catégories différentes",
            list.iter().filter(|o| o.category.is_some()).count(),
            list.len(),
            categories.len()
        ));
        println!("  (écran seulement) {categories:?}");
        if let Some(balance) = balance {
            snapshots.push(Snapshot::new(path, *balance, &list));
        }
        let booked: Vec<Operation> = list.into_iter().filter(|o| !o.pending).collect();
        match others {
            Ok(others) => {
                let first_day = booked.iter().map(|o| o.date).min().unwrap_or(today);
                let since: Vec<&Movement> =
                    others.iter().filter(|m| m.day() >= first_day).collect();
                let of = |origin| since.iter().filter(|m| m.origin == origin).count();
                let sides = both_sides(&booked, others);
                report.line(format!(
                    "Dépôts et retraits connus de Vigie : {}, dont {} entre courtiers ou internes, \
                     {} d'une autre banque, {} d'origine BoursoBank, {} d'origine inconnue",
                    since.len(),
                    of(Origin::Inner),
                    of(Origin::OtherBank),
                    of(Origin::Bourso),
                    of(Origin::Unknown)
                ));
                report.line(format!(
                    "Virements retrouvés des deux côtés : {} sûrs, {} à confirmer",
                    sides.certain, sides.unclear
                ));
                let mut alone: BTreeMap<String, usize> = BTreeMap::new();
                for movement in sides.alone.iter().filter(|m| m.day() >= first_day) {
                    let way = if movement.amount > 0.0 {
                        "dépôt"
                    } else {
                        "retrait"
                    };
                    let origin = if movement.origin == Origin::Bourso {
                        "BoursoBank"
                    } else {
                        "inconnue"
                    };
                    let what = format!("{}, {way}, origine {origin}", movement.source);
                    *alone.entry(what).or_default() += 1;
                }
                for (what, count) in alone {
                    report.line(format!("  sans pareil à la banque : {count} × {what}"));
                }
            }
            Err(e) => report.line(format!("Virements chez les courtiers : non comparés, {e}")),
        }
    }
    Ok(snapshots)
}

/// Where the money of a deposit comes from, as far as the broker says it.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Origin {
    /// From one account of the brokers to another: it never went through a bank.
    Inner,
    Bourso,
    OtherBank,
    Unknown,
}

/// What a broker received (positive) or gave back (negative).
#[derive(Clone, Debug)]
struct Movement {
    ts: i64,
    amount: f64,
    source: &'static str,
    origin: Origin,
}

impl Movement {
    fn day(&self) -> NaiveDate {
        chrono::DateTime::from_timestamp(self.ts, 0)
            .unwrap_or_default()
            .date_naive()
    }
}

/// The bank of an IBAN: in France, the five digits after the key. Only BoursoBank is told apart.
fn origin_of(iban: &str) -> Origin {
    let iban: String = iban.split_whitespace().collect();
    if iban.is_empty() {
        Origin::Unknown
    } else if iban.starts_with("FR") && iban.get(4..9) == Some("40618") {
        Origin::Bourso
    } else {
        Origin::OtherBank
    }
}

/// Marks the money that went from one account of the brokers to another: the same amount out of one
/// and into the other, ten minutes apart at most.
fn mark_inner(movements: &mut [Movement]) {
    for out in 0..movements.len() {
        if movements[out].amount >= 0.0 {
            continue;
        }
        let (ts, amount) = (movements[out].ts, movements[out].amount);
        let into = movements
            .iter()
            .enumerate()
            .filter(|(_, m)| {
                !matches!(m.origin, Origin::Inner | Origin::Bourso)
                    && (m.amount + amount).abs() < 0.01
                    && (m.ts - ts).abs() <= 600
            })
            .min_by_key(|(_, m)| (m.ts - ts).abs())
            .map(|(index, _)| index);
        if let Some(into) = into {
            movements[into].origin = Origin::Inner;
            movements[out].origin = Origin::Inner;
        }
    }
}

struct Sides {
    certain: usize,
    unclear: usize,
    /// What the brokers know and the bank does not show.
    alone: Vec<Movement>,
}

/// The transfers found on both sides: same amount, five days apart at most, the nearest first. What
/// cannot come from this bank is left out. Two candidates are a doubt only when they are at two
/// different brokers.
fn both_sides(ops: &[Operation], others: &[Movement]) -> Sides {
    let mut taken = BTreeSet::new();
    let mut doubtful = BTreeSet::new();
    let (mut certain, mut unclear) = (0, 0);
    for op in ops {
        let mut close: Vec<(i64, usize)> = others
            .iter()
            .enumerate()
            .filter(|(index, m)| {
                !taken.contains(index)
                    && matches!(m.origin, Origin::Bourso | Origin::Unknown)
                    && (m.amount + op.amount).abs() < 0.01
            })
            .map(|(index, m)| ((m.day() - op.date).num_days().abs(), index))
            .filter(|(days, _)| *days <= 5)
            .collect();
        close.sort_unstable();
        let Some(&(_, nearest)) = close.first() else {
            continue;
        };
        if close
            .iter()
            .all(|(_, index)| others[*index].source == others[nearest].source)
        {
            taken.insert(nearest);
            certain += 1;
        } else {
            doubtful.extend(close.iter().map(|(_, index)| *index));
            unclear += 1;
        }
    }
    let alone = others
        .iter()
        .enumerate()
        .filter(|(index, m)| {
            matches!(m.origin, Origin::Bourso | Origin::Unknown)
                && !taken.contains(index)
                && !doubtful.contains(index)
        })
        .map(|(_, m)| m.clone())
        .collect();
    Sides {
        certain,
        unclear,
        alone,
    }
}

/// The balance and the operations of an account at one moment, in memory only: whether the old
/// balance and the new operations give the new balance (PLAN-19 D7).
struct Snapshot {
    path: String,
    balance: f64,
    booked: BTreeMap<String, f64>,
    pending: BTreeMap<String, f64>,
}

impl Snapshot {
    fn new(path: &str, balance: f64, list: &[Operation]) -> Self {
        let of = |pending: bool| {
            list.iter()
                .filter(|o| o.pending == pending)
                .map(|o| (o.id.clone(), o.amount))
                .collect()
        };
        Self {
            path: path.to_owned(),
            balance,
            booked: of(false),
            pending: of(true),
        }
    }

    /// What moved since `self`, in words.
    fn against(&self, now: &Self) -> String {
        let sum = |list: &BTreeMap<String, f64>| list.values().sum::<f64>();
        let new: Vec<f64> = now
            .booked
            .iter()
            .filter(|(id, _)| !self.booked.contains_key(*id))
            .map(|(_, amount)| *amount)
            .collect();
        let moved = now.balance - self.balance;
        let booked = (moved - new.iter().sum::<f64>()).abs() < 0.01;
        let waiting = sum(&now.pending) - sum(&self.pending);
        let with_pending = (moved - new.iter().sum::<f64>() - waiting).abs() < 0.01;
        if moved == 0.0 && new.is_empty() && waiting == 0.0 {
            return "rien n'a bougé".into();
        }
        format!(
            "{} nouvelles opérations ; solde expliqué sans les attentes : {}, avec : {}",
            new.len(),
            if booked { "oui" } else { "NON" },
            if with_pending { "oui" } else { "NON" }
        )
    }

    async fn again(&self, site: &Site) -> Res<Self> {
        let dashboard = site.page(ACCOUNTS).await?;
        let balance = bank_accounts(&dashboard.body, &site.base)
            .into_iter()
            .find(|(path, _)| *path == self.path)
            .and_then(|(_, balance)| balance)
            .ok_or("solde absent")?;
        let today = Utc::now().date_naive();
        let period = (today - Days::new(395), today);
        let (list, ..) = read_period(site, &self.path, period, MOVEMENT_PAGES, None).await?;
        Ok(Self::new(&self.path, balance, &list))
    }
}

/// The deposits and withdrawals of the brokers, from the base of Vigie, opened for reading only.
fn broker_transfers(path: &Path) -> Res<Vec<Movement>> {
    use rusqlite::{Connection, OpenFlags};
    let read = || -> rusqlite::Result<Vec<Movement>> {
        let base = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        // Trade Republic writes the IBAN each deposit comes from. Its `TRANSFER_IN` goes from its
        // own account to its PEA: read here to be matched with the withdrawal, then left out.
        let mut query = base.prepare(
            "SELECT ts, CASE flow WHEN 'WITHDRAWAL' THEN -abs(amount) ELSE abs(amount) END,
                    CASE WHEN broker_type LIKE 'TRANSFER%' THEN 'Trade Republic' ELSE 'autre' END,
                    CASE WHEN json_valid(raw) THEN json_extract(raw, '$.counterparty_iban') END,
                    broker_type = 'TRANSFER_IN'
               FROM transactions
              WHERE flow IN ('DEPOSIT','WITHDRAWAL','PEA_DEPOSIT')
             UNION ALL
             SELECT ts, amount, 'IG', NULL, 0 FROM lev_operations
              WHERE flow IN ('DEPOSIT','WITHDRAWAL')
             UNION ALL
             SELECT unixepoch(day), gross, 'Linxea', NULL, 0
               FROM ins_operations WHERE kind = 'DEPOSIT'",
        )?;
        let rows = query.query_map([], |row| {
            let source = match row.get::<_, String>(2)?.as_str() {
                "Trade Republic" => "Trade Republic",
                "IG" => "IG",
                "Linxea" => "Linxea",
                _ => "autre courtier",
            };
            let iban: Option<String> = row.get(3)?;
            let movement = Movement {
                ts: row.get(0)?,
                amount: row.get(1)?,
                source,
                origin: origin_of(iban.as_deref().unwrap_or_default()),
            };
            Ok((movement, row.get::<_, bool>(4)?))
        })?;
        let (mut list, mut to_pea) = (Vec::new(), Vec::new());
        for row in rows {
            let (movement, inner) = row?;
            list.push(movement);
            to_pea.push(inner);
        }
        mark_inner(&mut list);
        let mut to_pea = to_pea.into_iter();
        list.retain(|_| !to_pea.next().unwrap_or_default());
        Ok(list)
    };
    read().map_err(|_| "la base de Vigie ne s'ouvre pas".into())
}

struct Document {
    kind: String,
    link: String,
    date: Option<NaiveDate>,
}

fn listed(page: &str) -> Vec<Document> {
    re(r"(?s)<tr\b.*?</tr>")
        .find_iter(page)
        .filter_map(|row| {
            let row = row.as_str();
            let link = decode(&first(r#"(?s)<a\b[^>]*href="([^"]+)""#, row)?);
            let text = plain(row);
            let cell = first(r"(?s)<td\b[^>]*>(.*?)</td>", row).map(|cell| plain(&cell));
            let known = re(
                r"(?i)avis d'op[ée]r[ée]s?|avis d'op[ée]ration|coupons?|op[ée]ration sur titres?|relev[ée]s? (?:d')?esp[èe]ces|relev[ée]s? (?:de )?titres|frais|fiscal|IFU",
            );
            let kind = known
                .find(&text)
                .map(|found| found.as_str().to_lowercase())
                .or(cell.map(|cell| operation_shape(&cell)))
                .unwrap_or_default();
            Some(Document {
                kind,
                link,
                date: date_of(&text),
            })
        })
        .collect()
}

async fn documents(
    site: &Site,
    id: &str,
    opened: Option<NaiveDate>,
    name: &str,
    report: &mut Report,
) -> Res<()> {
    let today = Utc::now().date_naive();
    let oldest = today - Days::new(3650);
    let mut from = opened.unwrap_or(oldest).max(oldest);
    report.line(format!(
        "Documents : recherche depuis {} ({})",
        from.format("%m/%Y"),
        if opened.is_some() {
            "ouverture du compte, dix ans au plus"
        } else {
            "ouverture inconnue"
        }
    ));
    let mut found: Vec<Document> = Vec::new();
    let mut window = 0;
    while from <= today {
        let to = (from + Days::new(WINDOW_DAYS)).min(today);
        window += 1;
        let filter = "FiltersTradingAccountDocumentsType";
        let query: Vec<String> = [
            ("[accountsKeys][0]", id.to_owned()),
            ("[documentsTypes][0]", "ALL".to_owned()),
            ("[fromDate]", from.format("%d/%m/%Y").to_string()),
            ("[toDate]", to.format("%d/%m/%Y").to_string()),
        ]
        .iter()
        .map(|(key, value)| {
            format!(
                "{}={}",
                urlencoding::encode(&format!("{filter}{key}")),
                urlencoding::encode(value)
            )
        })
        .collect();
        let mut page = site
            .page(&format!("/documents/bourse/?{}", query.join("&")))
            .await?
            .body;
        for step in 1..=DOCUMENT_PAGES {
            report.raw(
                &format!("{name}-documents-{window}-{step}.html"),
                page.as_bytes(),
            );
            for document in listed(&page) {
                if !found.iter().any(|known| known.link == document.link) {
                    found.push(document);
                }
            }
            let Some(next) = first(r#"data-documents-next-pagination-url="([^"]+)""#, &page) else {
                break;
            };
            let hop = site.page(&decode(&next)).await?.body;
            // The next page comes by itself, or by a page that points to it.
            page = match first(r"url='([^']*)'", &hop) {
                Some(path) if !path.is_empty() => site.page(&decode(&path)).await?.body,
                _ => hop,
            };
        }
        from = to + Days::new(1);
    }
    let mut kinds: BTreeMap<&str, usize> = BTreeMap::new();
    for document in &found {
        *kinds.entry(&document.kind).or_default() += 1;
    }
    let oldest = found.iter().filter_map(|document| document.date).min();
    report.line(format!(
        "  {} documents, le plus ancien : {}",
        found.len(),
        oldest.map_or("inconnu".into(), |date| date.format("%m/%Y").to_string())
    ));
    report.line(format!("  sortes : {kinds:?}"));
    let mut kept: BTreeMap<&str, usize> = BTreeMap::new();
    let mut total = 0;
    for document in &found {
        let count = kept.entry(&document.kind).or_default();
        if *count == 2 || total == PDF_KEPT {
            continue;
        }
        *count += 1;
        total += 1;
        match download(site, &document.link).await {
            Ok(bytes) => {
                report.raw(&format!("{name}-document-{total}.pdf"), &bytes);
                report.line(format!(
                    "  document {total} ({}) : {}",
                    document.kind,
                    pdf_shape(&bytes)
                ));
            }
            Err(e) => report.line(format!("  document {total} ({}) : {e}", document.kind)),
        }
    }
    Ok(())
}

async fn download(site: &Site, link: &str) -> Res<Vec<u8>> {
    let mut url = site.url(link)?;
    for _ in 0..4 {
        let answer = site.send(Method::GET, url.clone(), None).await?;
        if let Some(target) = answer
            .headers()
            .get("location")
            .and_then(|value| value.to_str().ok())
        {
            url = url.join(target).map_err(|e| e.to_string())?;
            continue;
        }
        let bytes = answer
            .bytes()
            .await
            .map_err(|e| e.without_url().to_string())?;
        return if bytes.starts_with(b"%PDF") {
            Ok(bytes.to_vec())
        } else {
            Err("ce n'est pas un PDF".into())
        };
    }
    Err("trop de redirections".into())
}

/// The fonts of a PDF, and the landmarks its text holds.
fn pdf_shape(bytes: &[u8]) -> String {
    let Ok(document) = lopdf::Document::load_mem(bytes) else {
        return "PDF illisible".into();
    };
    let pages = document.get_pages();
    let mut fonts = BTreeSet::new();
    for id in pages.values() {
        for font in document.get_page_fonts(*id).unwrap_or_default().values() {
            let name = |key: &[u8]| {
                font.get(key)
                    .and_then(lopdf::Object::as_name)
                    .map(|name| String::from_utf8_lossy(name).into_owned())
                    .unwrap_or_else(|_| "?".into())
            };
            fonts.insert(format!("{}/{}", name(b"Subtype"), name(b"Encoding")));
        }
    }
    let numbers: Vec<u32> = pages.keys().copied().collect();
    let text = document.extract_text(&numbers).unwrap_or_default();
    let marks: Vec<&str> = [
        "ACHAT",
        "VENTE",
        "Code ISIN",
        "Cours exécuté",
        "Commission",
        "Montant net",
        "Référence",
        "COUPONS",
        "Net client",
    ]
    .into_iter()
    .filter(|mark| text.contains(mark))
    .collect();
    format!(
        "{} pages, polices {fonts:?}, repères {marks:?}",
        pages.len()
    )
}

/// How long the session lives without a request.
async fn measure_session(site: &Site, report: &mut Report, snapshots: &[Snapshot]) {
    if let Ok(store) = site.cookies.lock() {
        let now = Utc::now().timestamp();
        let lasting: Vec<String> = store
            .iter_any()
            .filter_map(|cookie| {
                let end = cookie.expires_datetime()?.unix_timestamp();
                Some(format!("{} jours", (end - now) / 86_400))
            })
            .collect();
        report.line(format!(
            "\n== Session\nCookies qui survivent à une fermeture : {lasting:?}"
        ));
    }
    println!(
        "\nL'essai est fait. Pour mesurer la durée de la session, laisse cette fenêtre ouverte \
         (jusqu'à 4 h). Ctrl+C pour arrêter : le rapport est déjà écrit."
    );
    for minutes in IDLE_MINUTES {
        sleep(Duration::from_secs(minutes * 60)).await;
        match site.signed_in().await {
            Ok(true) => {
                report.line(format!(
                    "Encore ouverte après {minutes} min sans rien faire"
                ));
                for before in snapshots {
                    match before.again(site).await {
                        Ok(now) => report.line(format!("  {}", before.against(&now))),
                        Err(e) => report.line(format!("  nouvelle lecture : ÉCHEC, {e}")),
                    }
                }
            }
            Ok(false) => {
                report.line(format!("Finie après {minutes} min : téléphone demandé"));
                return;
            }
            Err(e) => {
                report.line(format!("Finie après {minutes} min : {e}"));
                return;
            }
        }
    }
}

fn folder() -> Res<PathBuf> {
    let home = std::env::var("USERPROFILE")
        .or_else(|_| std::env::var("HOME"))
        .map_err(|_| "dossier personnel introuvable")?;
    let folder = Path::new(&home).join("Documents").join("Essai BoursoBank");
    if folder
        .ancestors()
        .any(|parent| parent.join(".git").exists())
    {
        return Err("le dossier des résultats est dans un dépôt Git".into());
    }
    Ok(folder)
}

async fn run() -> Res<()> {
    let digits = DIGITS.map(str::to_owned);
    let mut site = Site::new(BASE, digits, Duration::from_millis(700))?;
    if std::env::args()
        .skip(1)
        .any(|argument| argument == "clavier")
    {
        site.keypad().await?;
        println!("Page de connexion et clavier reconnus. Rien n'a été envoyé.");
        return Ok(());
    }
    let transfers = std::env::args()
        .skip(1)
        .any(|argument| argument == "virements");
    site.bank = transfers
        || std::env::args()
            .skip(1)
            .any(|argument| argument == "banque");
    let (file, what) = if transfers {
        ("rapport-virements.txt", "des comptes bancaires")
    } else if site.bank {
        ("rapport-banque.txt", "des comptes bancaires")
    } else {
        ("rapport.txt", "du PEA et du compte-titres")
    };
    let mut report = Report::new(folder()?, file)?;
    println!(
        "Essai BoursoBank : lecture seule {what}.\n\
         Le mot de passe ne s'affiche pas et n'est enregistré nulle part.\n"
    );
    print!("Numéro client : ");
    std::io::stdout().flush().map_err(|e| e.to_string())?;
    let mut number = String::new();
    std::io::stdin()
        .read_line(&mut number)
        .map_err(|e| e.to_string())?;
    let number = number.trim().to_owned();
    let password =
        rpassword::prompt_password("Mot de passe (invisible) : ").map_err(|e| e.to_string())?;
    let only_digits = |text: &str| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
    if !only_digits(&number) || !only_digits(&password) {
        return Err("le numéro et le mot de passe ne contiennent que des chiffres".into());
    }
    let signed_in = site.sign_in(&number, &password).await;
    // The password has no further use.
    password.into_bytes().fill(0);
    let direct = signed_in?;
    if !direct {
        site.confirm_on_phone(Duration::from_secs(3)).await?;
    }
    report.line(format!(
        "Connexion : réussie, téléphone {}",
        if direct { "non demandé" } else { "demandé" }
    ));
    let result = if transfers {
        let base = std::env::var("APPDATA").map(|folder| {
            Path::new(&folder)
                .join(mon_suivi_lib::state::APP_DIR_NAME)
                .join("mon-suivi.db")
        });
        let others = base
            .map_err(|_| "dossier de Vigie introuvable".to_owned())
            .and_then(|path| broker_transfers(&path));
        transfers_survey(&site, &mut report, &others).await
    } else if site.bank {
        bank_survey(&site, &mut report).await.map(|()| Vec::new())
    } else {
        survey(&site, &mut report).await.map(|()| Vec::new())
    };
    if let Err(e) = &result {
        report.line(format!("ARRÊT : {e}"));
    }
    println!("\nRapport : {}", report.folder.join(report.file).display());
    if let Ok(snapshots) = result {
        measure_session(&site, &mut report, &snapshots).await;
    }
    Ok(())
}

#[tokio::main]
async fn main() {
    let _ = rustls::crypto::ring::default_provider().install_default();
    if let Err(e) = run().await {
        eprintln!("\nArrêt : {e}.");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Datelike;
    use std::sync::Mutex;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    const ID: &str = "0123456789abcdef0123456789abcdef";
    const BANK_ID: &str = "ffffffffffffffffffffffffffffffff";

    #[derive(Default)]
    struct Told {
        requests: Vec<(String, String)>,
        password_sent: bool,
        phone: bool,
        checks: usize,
        /// Whether the account has months of operations.
        months: bool,
    }

    /// Six months before today: a rent, a salary that varies, and a payment in waiting.
    fn months_page() -> String {
        let names = [
            "janvier",
            "février",
            "mars",
            "avril",
            "mai",
            "juin",
            "juillet",
            "août",
            "septembre",
            "octobre",
            "novembre",
            "décembre",
        ];
        let today = Utc::now().date_naive();
        let mut html = String::from("<ul class=\"list__movement\">");
        let mut day = |date: NaiveDate, rows: &[(&str, &str, &str)]| {
            let _ = write!(
                html,
                "<li class=\"list-operation-date-line\">{} {} {}</li>",
                date.day(),
                names[date.month0() as usize],
                date.year()
            );
            for (label, amount, more) in rows {
                let _ = write!(
                    html,
                    r#"<li class="list-operation-item" data-id="{date}{}"><span class="list-operation-item__label-name{more}">{label}</span><div class="list-operation-item__category"><i class="fa-solid fa-spa" title="Logement"></i></div><div class="list-operation-item__amount">{amount} €</div></li>"#,
                    label.len()
                );
            }
        };
        day(today, &[("CARTE CHEZ JEAN", "−12,50", "--authorization")]);
        let first = today - Days::new(u64::from(today.day0()));
        let mut month = first - Days::new(1);
        for salary in ["2 410,00", "2 380,00", "2 590,00", "2 400,00", "2 377,10"] {
            let on = |d| month.with_day(d).unwrap();
            day(on(27), &[("VIR SALAIRE DUPONT", salary, "")]);
            day(on(5), &[("PRLV LOYER DUPONT", "−780,00", "")]);
            month = on(1) - Days::new(1);
        }
        html + "</ul>"
    }

    fn digits() -> [String; 10] {
        std::array::from_fn(|digit| hex(&Sha256::digest(format!("image{digit}").as_bytes())))
    }

    fn key(digit: usize) -> String {
        format!("K{}X", (b'A' + digit as u8) as char)
    }

    /// Answers like the site, with invented figures. `refuses` rejects the password.
    fn answer(told: &mut Told, line: &str, body: &str, base: &str, refuses: bool) -> String {
        let page = |body: String| {
            format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
        };
        let hop = |to: &str| {
            format!("HTTP/1.1 302 Found\r\nLocation: {to}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
        };
        let config = format!(
            r#"window.BRS_CONFIG = {{"API_URL":"{}\/api","USER_HASH":"abc"}};"#,
            base.replace('/', "\\/")
        );
        let path = line.split(' ').nth(1).unwrap_or_default();
        let bare = path.split('?').next().unwrap_or_default();
        match bare {
            "/connexion/" if !told.requests.iter().any(|(l, _)| l.contains("/connexion/ ")) => {
                page(r#"document.cookie="__brs_mit=aa11; path=/";"#.into())
            }
            "/connexion/" => page(r#"<input name="form[_token]" value="tok" >"#.into()),
            "/connexion/clavier-virtuel" => {
                let mut pad = r#"jQuery("[data-matrix-random-challenge]").val("defi");"#.to_owned();
                for digit in [3, 1, 4, 0, 5, 9, 2, 6, 8, 7] {
                    let _ = write!(
                        pad,
                        r#"<button type="button" data-matrix-key="{}"><img src="data:image/svg+xml;base64, image{digit}"></button>"#,
                        key(digit)
                    );
                }
                page(pad)
            }
            "/connexion/saisie-mot-de-passe" if refuses => {
                page("Identifiant ou mot de passe invalide".into())
            }
            "/connexion/saisie-mot-de-passe" => {
                let expected: Vec<String> = [1, 2, 3, 0].map(key).to_vec();
                told.password_sent = body.contains(&expected.join("|"));
                hop("/")
            }
            "/" if told.phone => page(format!(r#"<a href="/se-deconnecter">x</a>{config}"#)),
            "/" => hop("/securisation"),
            "/securisation" => page("sécurité".into()),
            "/securisation/validation" if line.starts_with("POST") => {
                told.phone = told.checks >= 2;
                hop("/")
            }
            "/securisation/validation" => page(format!(
                r#"brs-otp-webtoapp <input name="form[_token]" value="tok2" ><div data-strong-authentication-payload="{}"></div>{config}"#,
                r#"{"challenges":[{"parameters":{"formScreen":{"actions":{"check":{"api":{"params":{"resourceId":"42","formState":"st"}}}}}}}]}"#
                    .replace('"', "&quot;")
            )),
            "/api/fr-FR/_user_/_abc_/session/challenge/startwebtoapp/42" => {
                page(r#"{"success":true}"#.into())
            }
            "/api/_user_/_abc_/session/challenge/checkwebtoapp/42" => {
                told.checks += 1;
                page(format!(r#"{{"success":{}}}"#, told.checks >= 2))
            }
            "/dashboard/liste-comptes" => page(format!(
                r#"<div data-summary-bank><a href="/compte/cav/{BANK_ID}/" aria-label="Compte DUPONT - Solde : 1 234,56 €">x</a></div><a href="/compte/pea/{ID}/">PEA DUPONT</a>"#
            )),
            _ if bare.ends_with(&format!("summary/{ID}")) => page(
                json!([
                    { "account": { "name": "PEA DUPONT", "activationDate": "2024-02-01",
                        "cash": {"value": 10.5}, "valuation": {"value": 100.0},
                        "total": {"value": 110.5}, "contribution": 90.0 } },
                    { "positions": [{ "isin": "FR0000120073", "label": "TITRE",
                        "amount": {"value": 100.0} }] }
                ])
                .to_string(),
            ),
            _ if bare.ends_with("/positions") => page(
                "<table><tr><th>Valeur</th></tr><tr><td>TITRE</td></tr></table>".into(),
            ),
            _ if told.months && bare == format!("/compte/cav/{BANK_ID}/mouvements") => {
                page(months_page())
            }
            _ if bare == format!("/compte/cav/{BANK_ID}/mouvements") => {
                let row = |id: u32, label: &str, amount: &str| {
                    format!(
                        r#"<li class="list__movement__line" data-id="{id}"><span class="list-operation-item__label-name">{label}</span><div class="list-operation-item__amount">{amount} €</div></li>"#
                    )
                };
                let day = |text: &str| format!(r#"<li class="list__movement__date-line">{text}</li>"#);
                page(if path.contains("continuationToken=s%2F2") {
                    [
                        "<ul class=\"list__movement\">".into(),
                        day("5 octobre 2026"),
                        row(4, "PRLV LOYER DUPONT 1026", "−780,00"),
                        row(3, "PRLV LOYER DUPONT 1126", "−780,00"),
                    ]
                    .concat()
                } else if !told.requests.iter().any(|(l, _)| l.contains(BANK_ID)) {
                    [
                        "<ul class=\"list__movement\">".into(),
                        day("Samedi 5 décembre 2026"),
                        row(1, "PRLV LOYER DUPONT 1226", "−780,00"),
                        row(2, "CARTE 04/12 CHEZ JEAN", "−1 012,50"),
                        row(9, "VIR SALAIRE", "illisible"),
                        day("5 novembre 2026"),
                        row(3, "PRLV LOYER DUPONT 1126", "−780,00"),
                        r#"<li data-operations-next-pagination="s/2"></li>"#.into(),
                    ]
                    .concat()
                } else {
                    "<ul class=\"list__movement\"></ul>".into()
                })
            }
            _ if bare.ends_with("/mouvements") && path.contains("page=2") => page(
                "<table><tr><td>3 févr. 2024</td><td></td><td>VIREMENT DUPONT JEAN</td></tr></table>"
                    .into(),
            ),
            _ if bare.ends_with("/mouvements") => page(format!(
                r#"<option>6 derniers mois</option><a href="/export/{ID}?startDate=1&amp;endDate=2">e</a>
                <table><tr><th>Date</th></tr><tr><td>12/05/2026</td><td></td><td>ACHAT COMPTANT</td><td>TITRE FR0000120073</td></tr></table>
                <li class="pagination__next"><a href="/compte/pea/{ID}/mouvements?page=2">s</a></li>"#
            )),
            "/documents/bourse/" => page(
                r#"<tr><td>Avis d'opérés</td><td>12/05/2026</td><td><a href="/documents/telecharger/7">x</a></td></tr>"#
                    .into(),
            ),
            "/documents/telecharger/7" => page("%PDF-faux".into()),
            _ => "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".into(),
        }
    }

    async fn serve(refuses: bool) -> (Site, Arc<Mutex<Told>>) {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let told = Arc::new(Mutex::new(Told::default()));
        let (kept, root) = (Arc::clone(&told), base.clone());
        tokio::spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                let mut bytes = Vec::new();
                let mut buffer = [0; 4096];
                let (head, body) = loop {
                    let read = stream.read(&mut buffer).await.unwrap();
                    bytes.extend_from_slice(&buffer[..read]);
                    let text = String::from_utf8_lossy(&bytes).into_owned();
                    if let Some((head, _)) = text.split_once("\r\n\r\n") {
                        let size: usize = first(r"(?i)content-length: (\d+)", head)
                            .map_or(0, |size| size.parse().unwrap());
                        if bytes.len() >= head.len() + 4 + size || read == 0 {
                            let (head, body) = text.split_once("\r\n\r\n").unwrap();
                            break (head.to_owned(), body.to_owned());
                        }
                    }
                };
                let line = head.lines().next().unwrap_or_default().to_owned();
                let reply = {
                    let mut told = kept.lock().unwrap();
                    let reply = answer(&mut told, &line, &body, &root, refuses);
                    told.requests.push((line, body));
                    reply
                };
                stream.write_all(reply.as_bytes()).await.unwrap();
            }
        });
        (Site::new(&base, digits(), Duration::ZERO).unwrap(), told)
    }

    #[tokio::test]
    async fn the_survey_signs_in_by_the_phone_and_reports_nothing_personal() {
        let (site, told) = serve(false).await;
        assert!(!site.sign_in("12345678", "1230").await.unwrap());
        assert!(told.lock().unwrap().password_sent);
        site.confirm_on_phone(Duration::ZERO).await.unwrap();

        let folder = std::env::temp_dir().join(format!("essai-bourso-{}", std::process::id()));
        let mut report = Report::new(folder.clone(), "rapport.txt").unwrap();
        survey(&site, &mut report).await.unwrap();
        let text = std::fs::read_to_string(folder.join("rapport.txt")).unwrap();
        std::fs::remove_dir_all(&folder).unwrap();

        for expected in [
            r#"Comptes affichés : {"/compte/cav/<id>/": 1, "/compte/pea/<id>/": 1}"#,
            r#"Parties du tableau de bord : {"bank"}"#,
            "1 positions",
            "positions = valeur des titres : oui ; titres + espèces = total : oui",
            "versements annoncés : oui",
            "2 lignes en 2 pages, 1 avec ISIN, de 02/2024 à 05/2026",
            "6 derniers mois",
            r#"lien d'export : /export/<id> ["startDate", "endDate"]"#,
            "\"avis d'opérés\": 1",
            "document 1 (avis d'opérés) : PDF illisible",
        ] {
            assert!(text.contains(expected), "{expected}\n{text}");
        }
        for personal in [
            "DUPONT",
            "JEAN",
            "FR0000120073",
            "110.5",
            ID,
            BANK_ID,
            "12345678",
        ] {
            assert!(!text.contains(personal), "{personal}\n{text}");
        }
        let requests = &told.lock().unwrap().requests;
        assert!(!requests.iter().any(|(line, _)| line.contains(BANK_ID)));
        let passwords = requests.iter().filter(|(line, _)| line.contains("saisie"));
        assert_eq!(passwords.count(), 1);
    }

    #[tokio::test]
    async fn the_bank_is_read_only_when_asked_and_reports_nothing_personal() {
        let (mut site, told) = serve(false).await;
        let path = format!("/compte/cav/{BANK_ID}/mouvements");
        assert!(site.page(&path).await.is_err());
        site.bank = true;
        assert!(!site.sign_in("12345678", "1230").await.unwrap());
        site.confirm_on_phone(Duration::ZERO).await.unwrap();

        let folder = std::env::temp_dir().join(format!("essai-banque-{}", std::process::id()));
        let mut report = Report::new(folder.clone(), "rapport-banque.txt").unwrap();
        bank_survey(&site, &mut report).await.unwrap();
        let text = std::fs::read_to_string(folder.join("rapport-banque.txt")).unwrap();
        std::fs::remove_dir_all(&folder).unwrap();

        for expected in [
            "== banque-1 : /compte/cav/<id>",
            "Solde lu : oui",
            "liste présente, 3 lignes lues, 1 illisibles",
            "4 opérations, de 10/2026 à 12/2026, 1 illisibles\n",
            r#"{"carte": 1, "prélèvement": 3} ; 2 libellés différents"#,
            "2 libellés",
            "il y a 2 ans : 0 opérations",
        ] {
            assert!(text.contains(expected), "{expected}\n{text}");
        }
        for personal in [
            "DUPONT", "JEAN", "LOYER", "780", "012", "234", BANK_ID, "12345678",
        ] {
            assert!(!text.contains(personal), "{personal}\n{text}");
        }
        let told = told.lock().unwrap();
        assert!(!told.requests.iter().any(|(line, _)| line.contains(ID)));
        let posts = told.requests.iter().filter(|(l, _)| l.starts_with("POST"));
        assert!(posts.clone().all(|(l, _)| !l.contains("/compte/")));
    }

    #[tokio::test]
    async fn the_transfers_are_counted_and_the_report_stays_silent() {
        let (mut site, told) = serve(false).await;
        site.bank = true;
        told.lock().unwrap().months = true;
        assert!(!site.sign_in("12345678", "1230").await.unwrap());
        site.confirm_on_phone(Duration::ZERO).await.unwrap();

        let folder = std::env::temp_dir().join(format!("essai-virements-{}", std::process::id()));
        let mut report = Report::new(folder.clone(), "rapport-virements.txt").unwrap();
        let paid = Utc::now().date_naive();
        let paid = paid - Days::new(u64::from(paid.day()));
        let others = Ok(vec![
            moved(
                &paid.with_day(6).unwrap().to_string(),
                780.0,
                "IG",
                Origin::Unknown,
            ),
            moved(&paid.to_string(), 12.0, "IG", Origin::Unknown),
            moved(
                &paid.to_string(),
                2410.0,
                "Trade Republic",
                Origin::OtherBank,
            ),
        ]);
        let snapshots = transfers_survey(&site, &mut report, &others).await.unwrap();
        let text = std::fs::read_to_string(folder.join("rapport-virements.txt")).unwrap();
        std::fs::remove_dir_all(&folder).unwrap();

        for expected in [
            "11 opérations",
            "En attente : 1,",
            "Catégorie lue : 11 opérations sur 11, 1 catégories",
            "<div .list-operation-item__category ><i . title>",
            "connus de Vigie : 3, dont 0 entre courtiers ou internes, 1 d'une autre banque, 0 d'origine BoursoBank, 2 d'origine inconnue",
            "des deux côtés : 1 sûrs, 0 à confirmer",
            "sans pareil à la banque : 1 × IG, dépôt, origine inconnue",
        ] {
            assert!(text.contains(expected), "{expected}\n{text}");
        }
        for personal in [
            "DUPONT", "JEAN", "LOYER", "SALAIRE", "Logement", "780", "fa-spa",
        ] {
            assert!(!text.contains(personal), "{personal}\n{text}");
        }
        let again = snapshots[0].again(&site).await.unwrap();
        assert_eq!(snapshots[0].against(&again), "rien n'a bougé");
    }

    #[test]
    fn a_balance_is_explained_by_the_operations_that_came() {
        let of = |balance, list: &[(&str, f64, bool)]| {
            let list: Vec<Operation> = list
                .iter()
                .map(|(id, amount, pending)| Operation {
                    id: (*id).into(),
                    date: NaiveDate::from_ymd_opt(2026, 12, 1).unwrap(),
                    amount: *amount,
                    label: "X".into(),
                    pending: *pending,
                    category: None,
                })
                .collect();
            Snapshot::new("/", balance, &list)
        };
        let before = of(100.0, &[("a", -5.0, false)]);
        let after = of(
            70.0,
            &[("a", -5.0, false), ("b", -30.0, false), ("c", -8.0, true)],
        );
        assert_eq!(
            before.against(&after),
            "1 nouvelles opérations ; solde expliqué sans les attentes : oui, avec : NON"
        );
    }

    #[test]
    fn the_transfers_of_the_brokers_are_read_without_the_inner_ones() {
        let path = std::env::temp_dir().join(format!("essai-base-{}.db", std::process::id()));
        let base = rusqlite::Connection::open(&path).unwrap();
        base.execute_batch(
            r#"CREATE TABLE transactions(ts INTEGER, flow TEXT, broker_type TEXT, amount REAL, raw TEXT);
             CREATE TABLE lev_operations(ts INTEGER, flow TEXT, amount REAL);
             CREATE TABLE ins_operations(day TEXT, kind TEXT, gross REAL);
             INSERT INTO transactions VALUES
               (1790000000,'DEPOSIT','TRANSFER_INBOUND',200,'{"counterparty_iban":"FR76 4061 8000 0000"}'),
               (1790000000,'DEPOSIT','TRANSFER_INSTANT_INBOUND',300,'{"counterparty_iban":"FR7610278000000"}'),
               (1790000200,'DEPOSIT','TRANSFER_INSTANT_INBOUND',90,'{"counterparty_iban":"DE00000000"}'),
               (1790000000,'WITHDRAWAL','Withdrawal',90,'{}'),
               (1790000000,'PEA_DEPOSIT','TRANSFER_IN',150,'{}'),
               (1790000000,'WITHDRAWAL','TRANSFER_OUT',150,'{}'),
               (1790000000,'PEA_DEPOSIT','DEPOT',60,'not json'),
               (1790000000,'NONE','BUY',999,'{}');
             INSERT INTO lev_operations VALUES (1790000000,'WITHDRAWAL',-20);
             INSERT INTO ins_operations VALUES ('2026-10-01','DEPOSIT',75);"#,
        )
        .unwrap();
        drop(base);
        let mut found: Vec<(f64, Origin)> = broker_transfers(&path)
            .unwrap()
            .into_iter()
            .map(|m| (m.amount, m.origin))
            .collect();
        std::fs::remove_file(&path).unwrap();
        found.sort_by(|a, b| a.0.total_cmp(&b.0));
        assert_eq!(
            found,
            [
                (-150.0, Origin::Inner),
                (-90.0, Origin::Inner),
                (-20.0, Origin::Unknown),
                (60.0, Origin::Unknown),
                (75.0, Origin::Unknown),
                (90.0, Origin::Inner),
                (200.0, Origin::Bourso),
                (300.0, Origin::OtherBank),
            ]
        );
        assert!(broker_transfers(&path).is_err());

        // The base of this version of Vigie, empty, has the same columns.
        let folder = std::env::temp_dir().join(format!("essai-vigie-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("mon-suivi.db");
        drop(mon_suivi_lib::db::Db::open(&path).unwrap());
        assert!(broker_transfers(&path).unwrap().is_empty());
        std::fs::remove_dir_all(&folder).unwrap();
    }

    fn moved(day: &str, amount: f64, source: &'static str, origin: Origin) -> Movement {
        let day: NaiveDate = day.parse().unwrap();
        Movement {
            ts: day.and_hms_opt(12, 0, 0).unwrap().and_utc().timestamp(),
            amount,
            source,
            origin,
        }
    }

    #[test]
    fn a_transfer_is_known_by_its_two_sides() {
        let day = |text: &str| text.parse::<NaiveDate>().unwrap();
        let list: Vec<Operation> = [
            ("2026-09-30", -200.0),
            ("2026-10-10", -100.0),
            ("2026-10-20", 50.0),
            ("2026-10-25", -75.0),
            ("2026-11-10", -300.0),
            ("2026-11-10", -300.0),
        ]
        .iter()
        .map(|(date, amount)| Operation {
            id: (*date).into(),
            date: day(date),
            amount: *amount,
            label: "VIR".into(),
            pending: false,
            category: None,
        })
        .collect();
        let (tr, ig) = ("Trade Republic", "IG");
        let others = [
            moved("2026-10-02", 200.0, tr, Origin::Bourso),
            // The same amount at two brokers: a doubt.
            moved("2026-10-11", 100.0, tr, Origin::Unknown),
            moved("2026-10-12", 100.0, ig, Origin::Unknown),
            moved("2026-10-19", -50.0, ig, Origin::Unknown),
            // From another bank, or inside the brokers: never this one.
            moved("2026-10-25", 75.0, tr, Origin::OtherBank),
            moved("2026-10-25", 75.0, tr, Origin::Inner),
            // Twice the same amount at one broker: two transfers, no doubt.
            moved("2026-11-10", 300.0, tr, Origin::Bourso),
            moved("2026-11-11", 300.0, tr, Origin::Bourso),
            moved("2026-11-25", 40.0, ig, Origin::Unknown),
        ];
        let sides = both_sides(&list, &others);
        assert_eq!((sides.certain, sides.unclear), (4, 1));
        assert_eq!(sides.alone.len(), 1);
        assert_eq!(sides.alone[0].amount, 40.0);
    }

    #[tokio::test]
    async fn a_refused_password_is_sent_once() {
        let (site, told) = serve(true).await;
        let error = site.sign_in("12345678", "1230").await.unwrap_err();
        assert!(error.contains("refusé"), "{error}");
        let told = told.lock().unwrap();
        let posts = told.requests.iter().filter(|(l, _)| l.starts_with("POST"));
        assert_eq!(posts.count(), 1);
    }

    #[tokio::test]
    async fn an_unknown_keypad_sends_nothing() {
        let (mut site, told) = serve(false).await;
        site.digits[4] = "autre".into();
        let error = site.sign_in("12345678", "1230").await.unwrap_err();
        assert!(error.contains("clavier"), "{error}");
        let told = told.lock().unwrap();
        assert!(!told.requests.iter().any(|(l, _)| l.starts_with("POST")));
    }

    #[test]
    fn only_listed_addresses_are_asked() {
        let url = |path: &str| Url::parse(BASE).unwrap().join(path).unwrap();
        let account = format!("/compte/pea/{ID}/mouvements");
        assert!(allowed(&Method::GET, &url(&account), false));
        for refused in [
            format!("/compte/cav/{ID}/mouvements"),
            format!("/compte/pea/{ID}/virement"),
            "/virements/nouveau".into(),
            "/connexion/changer-identite/x".into(),
            "/infos-profil/avis".into(),
            "/se-deconnecter".into(),
            "/services/api/_user_/_x_/trading/orders".into(),
        ] {
            assert!(!allowed(&Method::GET, &url(&refused), false), "{refused}");
            assert!(!allowed(&Method::POST, &url(&refused), false), "{refused}");
        }
        assert!(!allowed(&Method::POST, &url(&account), false));
        assert!(!allowed(&Method::DELETE, &url(&account), false));

        let bank = |path: &str| allowed(&Method::GET, &url(path), true);
        assert!(bank(&format!("/compte/cav/{ID}/mouvements")));
        assert!(bank(&format!("/compte/epargne/ldd/{ID}")));
        for refused in [
            format!("/compte/cav/{ID}/virement"),
            format!("/compte/cav/{ID}/rib"),
            format!("/compte/cav/{ID}/carte"),
            "/virements/nouveau".into(),
        ] {
            assert!(!bank(&refused), "{refused}");
        }
        assert!(!allowed(
            &Method::POST,
            &url(&format!("/compte/cav/{ID}/mouvements")),
            true
        ));
    }
}
