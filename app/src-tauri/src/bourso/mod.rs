//! BoursoBank (PLAN-19): the bank accounts of the person, read on the site of the bank with the
//! session they open themselves. Vigie only reads, and only the addresses of a closed list.
//!
//! The password is sent once and kept nowhere (D5). The session and the client number are in the
//! vault; the accounts chosen, without a name or an IBAN, in the settings (D10, D11).
//!
//! The steps of the login come from bourso-api, MIT License, Copyright (c) 2023 Azerpas,
//! https://github.com/azerpas/bourso-api.

pub mod link;
pub mod site;

#[cfg(test)]
pub mod faux_site;

use serde::Serialize;

/// The source its failures are written under.
pub const SOURCE: &str = "BOURSOBANK";

/// Why a connection stopped. Never holds what the person typed, nor an address of the site.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stop {
    /// What was typed cannot be sent: nothing left.
    Invalid(&'static str),
    Refused,
    /// The phone did not confirm in time.
    Late,
    /// The bank shows a notice that only the person may accept.
    Notice,
    /// The site asks for something Vigie does not do.
    Unsupported(&'static str),
    /// A page is not the one expected; what was looked for.
    Changed(&'static str),
    /// No answer, or a failure of the site: « HTTP 503 », or the error of the network.
    Unreachable(String),
    /// The session is over.
    Ended,
    Cancelled,
    /// Vigie itself failed: its vault or its database.
    Own(String),
}

/// A stop, as the form shows it.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StopView {
    /// `INPUT` leaves the form as it is, `STOP` shows a page of its own, `CANCELLED` nothing.
    pub kind: &'static str,
    pub title: String,
    pub text: String,
    /// Whether trying again may help.
    pub retry: bool,
}

impl Stop {
    /// What the journal keeps of it.
    pub fn for_journal(&self) -> String {
        match self {
            Stop::Invalid(why) => (*why).into(),
            Stop::Refused => "numéro client ou mot de passe refusé".into(),
            Stop::Late => "connexion non confirmée à temps".into(),
            Stop::Notice => "un avis est à lire sur le site de BoursoBank".into(),
            Stop::Unsupported(what) => (*what).into(),
            Stop::Changed(what) => format!("le site a changé ({what})"),
            // `views::panne` tells the network from the site by these words.
            Stop::Unreachable(why) if why.starts_with("HTTP") => format!("{why}: pas de page"),
            Stop::Unreachable(why) => format!("network error: {why}"),
            Stop::Ended => "la session est finie".into(),
            Stop::Cancelled => "annulée".into(),
            Stop::Own(why) => why.clone(),
        }
    }

    /// `sent`: whether the password had left.
    pub fn view(&self, sent: bool) -> StopView {
        let page = |title: &str, text: &str, retry: bool| StopView {
            kind: "STOP",
            title: title.into(),
            text: text.into(),
            retry,
        };
        let input = |text: &str| StopView {
            kind: "INPUT",
            title: String::new(),
            text: text.into(),
            retry: true,
        };
        match self {
            Stop::Invalid(why) => input(why),
            Stop::Refused => input(
                "Numéro client ou mot de passe refusé. Vérifie-les avant de réessayer : trop \
                 d'erreurs bloquent ton accès.",
            ),
            Stop::Late => page(
                "Connexion non confirmée à temps.",
                "Garde ton téléphone à portée, puis réessaie.",
                true,
            ),
            Stop::Notice => page(
                "BoursoBank te demande de lire un avis.",
                "Ouvre le site de BoursoBank, valide l'avis, puis reviens ici.",
                true,
            ),
            Stop::Unsupported(what) => {
                page("Vigie ne sait pas faire cette connexion.", what, false)
            }
            Stop::Changed(_) => page(
                "Le site de BoursoBank a changé.",
                if sent {
                    "Vigie s'est arrêtée là. Une mise à jour de Vigie sera nécessaire."
                } else {
                    "Vigie n'a pas envoyé ton mot de passe. Une mise à jour de Vigie sera \
                     nécessaire."
                },
                false,
            ),
            Stop::Unreachable(_) => page(
                "BoursoBank ne répond pas.",
                "Vérifie ta connexion Internet, ou réessaie dans quelques minutes.",
                true,
            ),
            Stop::Ended => page(
                "La session est finie.",
                "Retape ton mot de passe pour te reconnecter.",
                true,
            ),
            Stop::Cancelled => StopView {
                kind: "CANCELLED",
                title: String::new(),
                text: String::new(),
                retry: true,
            },
            Stop::Own(why) => page("Vigie n'a pas pu finir la connexion.", why, true),
        }
    }
}
