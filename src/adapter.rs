//! What this adapter says it is, and the kit that serves its contract.

use std::sync::Arc;

use lemonfiber_adapter_kit::{Kit, Readiness};
use lemonfiber_contract::adapter::{About, Release, Statement};
use lemonfiber_contract::capabilities::download;
use lemonfiber_contract::Spoken;

use crate::sabnzbd::Sabnzbd;

/// Where SABnzbd answers, by its service id and the port it listens on.
pub const ADDRESS: &str = "http://sabnzbd:8080";

/// The part of `upstream.json` holding the key SABnzbd answers its API to.
pub const API_KEY: &str = "api_key";

/// The upstream this adapter fronts, as its project names itself.
pub const UPSTREAM: &str = "SABnzbd";

include!(concat!(env!("OUT_DIR"), "/fronted.rs"));

/// The minor of `download.usenet` this adapter knows every operation and field up to.
const USENET_MINOR: u32 = 2;

/// Each contract this adapter speaks, offering every operation of it.
const SPEAKS: &[Spoken] = &[download::usenet::speaking(USENET_MINOR)];

/// What this adapter states of itself: what it speaks and offers, and the release it supports.
fn statement() -> Statement {
    Statement {
        speaks: SPEAKS,
        upstream: UPSTREAM,
        releases: vec![Release {
            version: RELEASE.to_owned(),
            digest: DIGEST.to_owned(),
        }],
    }
}

/// What this adapter says it is.
#[must_use]
pub fn about() -> About {
    statement().about()
}

/// The contract, served from `sabnzbd` under `key`, ready while SABnzbd answers.
#[must_use]
pub fn kit(key: String, sabnzbd: Arc<Sabnzbd>) -> Kit {
    let asked = Arc::clone(&sabnzbd);
    let ready: Readiness = Arc::new(move || {
        let asked = Arc::clone(&asked);
        Box::pin(async move { asked.answers().await })
    });
    Kit::new(key, statement())
        .ready_when(ready)
        .serving(download::usenet::served(sabnzbd))
}

#[cfg(test)]
mod tests;
