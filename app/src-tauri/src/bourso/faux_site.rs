//! A false site of BoursoBank, for the tests: it answers like the real one, with invented figures.

use std::fmt::Write as _;
use std::sync::{Arc, Mutex, PoisonError};

use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

use super::site::hex;

pub const COURANT: &str = "0123456789abcdef0123456789abcdef";
pub const LIVRET: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
pub const NUMBER: &str = "12345678";
pub const PASSWORD: &str = "1230";

/// « 2026-12-31 », the amount as the site writes it, the identifier.
#[derive(Clone)]
pub struct Line {
    pub day: String,
    pub amount: &'static str,
    pub id: &'static str,
    pub pending: bool,
}

/// What the site does, and what it was asked.
#[derive(Default)]
pub struct Site {
    /// The requests, as « POST /… », and their bodies.
    pub requests: Vec<(String, String)>,
    pub refuses: bool,
    /// The images of the keypad are not the known ones.
    pub other_keypad: bool,
    /// A notice is shown after the login.
    pub notice: bool,
    /// The device is known: no confirmation on the phone.
    pub known_device: bool,
    /// The phone confirms at the nth question; 0: never.
    pub confirms_at: usize,
    pub out_of_order: bool,
    pub balance: f64,
    /// The operations of the current account, the newest first; two a page.
    pub operations: Vec<Line>,
    /// The second page of operations does not come.
    pub cut: bool,
    pub checks: usize,
    pub signed_in: bool,
    pub password: bool,
}

impl Site {
    pub fn count(&self, start: &str) -> usize {
        self.requests
            .iter()
            .filter(|(line, _)| line.starts_with(start))
            .count()
    }

    pub fn end_session(&mut self) {
        self.signed_in = false;
        self.password = false;
    }

    fn movements(&self, start: usize) -> String {
        let mut html = String::from("<ul class=\"list__movement\">");
        for line in self.operations.iter().skip(start).take(2) {
            let (year, rest) = line.day.split_once('-').unwrap();
            let (month, day) = rest.split_once('-').unwrap();
            let waiting = if line.pending { "--authorization" } else { "" };
            let _ = write!(
                html,
                r#"<li class="list-operation-date-line">{day}/{month}/{year}</li>
                   <li class="list-operation-item" data-id="{}"><span class="list-operation-item__label-name{waiting}">ACHAT {}</span><div class="list-operation-item__category"><i title="Logement"></i></div><div class="list-operation-item__amount">{} €</div></li>"#,
                line.id, line.id, line.amount
            );
        }
        if start + 2 < self.operations.len() {
            let _ = write!(
                html,
                r#"<li data-operations-next-pagination="s/{}"></li>"#,
                start + 2
            );
        }
        html + "</ul>"
    }

    fn answer(&mut self, line: &str, body: &str, base: &str) -> String {
        if self.out_of_order {
            return "HTTP/1.1 503 Down\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".into();
        }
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
        let (method, path) = line.split_once(' ').unwrap_or_default();
        match path.split('?').next().unwrap_or_default() {
            "/connexion/" if self.count("GET /connexion/ ") + self.count(line) == 0 => {
                page(r#"document.cookie="__brs_mit=aa11; path=/";"#.into())
            }
            "/connexion/" => page(r#"<input name="form[_token]" value="tok" >"#.into()),
            "/connexion/clavier-virtuel" => {
                let mut pad = r#"jQuery("[data-matrix-random-challenge]").val("defi");"#.to_owned();
                let other = if self.other_keypad { "autre" } else { "" };
                for digit in [3, 1, 4, 0, 5, 9, 2, 6, 8, 7] {
                    let _ = write!(
                        pad,
                        r#"<button type="button" data-matrix-key="{}"><img src="data:image/svg+xml;base64, image{other}{digit}"></button>"#,
                        key(digit)
                    );
                }
                page(pad)
            }
            "/connexion/saisie-mot-de-passe" if self.refuses => {
                page("Identifiant ou mot de passe invalide".into())
            }
            "/connexion/saisie-mot-de-passe" => {
                let expected = [1, 2, 3, 0].map(key).join("|");
                self.password = body.contains(&expected) && body.contains(NUMBER);
                self.signed_in = self.password && self.known_device;
                hop("/")
            }
            "/" if self.password && self.notice => hop("/infos-profil/avis"),
            "/" if self.signed_in => page(format!(r#"<a href="/se-deconnecter">x</a>{config}"#)),
            "/" if self.password => hop("/securisation"),
            "/" => hop("/connexion/"),
            "/securisation" => page("sécurité".into()),
            "/securisation/validation" if method == "POST" => {
                self.signed_in = self.confirms_at > 0 && self.checks >= self.confirms_at;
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
                self.checks += 1;
                let done = self.confirms_at > 0 && self.checks >= self.confirms_at;
                page(format!(r#"{{"success":{done}}}"#))
            }
            "/dashboard/liste-comptes" if !self.signed_in => hop("/connexion/"),
            "/dashboard/liste-comptes" => page(format!(
                r#"<a href="/compte/cav/{COURANT}/" title="Compte DUPONT" aria-label="Détails du compte DUPONT - Solde : {} €">x</a>
                   <a href="/compte/epargne/livret-a/{LIVRET}/" title="LIVRET DUPONT" aria-label="Solde : 50,00 €">x</a>"#,
                format!("{:.2}", self.balance).replace('.', ",")
            )),
            one if one == format!("/compte/epargne/livret-a/{LIVRET}/mouvements") => {
                page(r#"<ul class="list__movement"></ul>"#.into())
            }
            one if one == format!("/compte/cav/{COURANT}/mouvements") => {
                if !self.signed_in {
                    return hop("/connexion/");
                }
                let start: usize = path
                    .split_once("continuationToken=s%2F")
                    .map_or(0, |(_, from)| from.parse().unwrap());
                if start > 0 && self.cut {
                    return "HTTP/1.1 503 Down\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".into();
                }
                page(self.movements(start))
            }
            _ => "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".into(),
        }
    }
}

/// The digests of the images of the false keypad.
pub fn digits() -> [String; 10] {
    std::array::from_fn(|digit| hex(&Sha256::digest(format!("image{digit}").as_bytes())))
}

fn key(digit: usize) -> String {
    format!("K{}X", (b'A' + digit as u8) as char)
}

/// Starts the site; gives its address.
pub async fn serve(site: Site) -> (String, Arc<Mutex<Site>>) {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let site = Arc::new(Mutex::new(site));
    let (kept, root) = (Arc::clone(&site), base.clone());
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let mut bytes = Vec::new();
            let mut buffer = [0; 4096];
            let whole = loop {
                // A request given up half way is not a request.
                let Ok(read) = stream.read(&mut buffer).await else {
                    break None;
                };
                bytes.extend_from_slice(&buffer[..read]);
                let text = String::from_utf8_lossy(&bytes).into_owned();
                if let Some((head, body)) = text.split_once("\r\n\r\n") {
                    let size: usize = head
                        .lines()
                        .filter_map(|line| line.split_once(": "))
                        .find(|(name, _)| name.eq_ignore_ascii_case("content-length"))
                        .map_or(0, |(_, size)| size.parse().unwrap());
                    if bytes.len() >= head.len() + 4 + size {
                        break Some((head.to_owned(), body.to_owned()));
                    }
                }
                if read == 0 {
                    break None;
                }
            };
            let Some((head, body)) = whole else { continue };
            let line = head
                .lines()
                .next()
                .unwrap_or_default()
                .trim_end_matches(" HTTP/1.1")
                .to_owned();
            let reply = {
                let mut site = kept.lock().unwrap_or_else(PoisonError::into_inner);
                let reply = site.answer(&line, &body, &root);
                site.requests.push((line, body));
                reply
            };
            let _ = stream.write_all(reply.as_bytes()).await;
        }
    });
    (base, site)
}
