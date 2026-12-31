//! What this adapter says it is, and the kit that serves its contract.

use std::sync::Arc;

use lemonfiber_adapter_kit::{Kit, Readiness};
use lemonfiber_contract::adapter::{About, Release};
use lemonfiber_contract::capabilities::download;

use crate::sabnzbd::Sabnzbd;

/// Where SABnzbd answers, by its service id and the port it listens on.
pub const ADDRESS: &str = "http://sabnzbd:8080";

/// The part of `upstream.json` holding the key SABnzbd answers its API to.
pub const API_KEY: &str = "api_key";

/// The upstream this adapter fronts, as its project names itself.
pub const UPSTREAM: &str = "SABnzbd";

include!(concat!(env!("OUT_DIR"), "/fronted.rs"));

/// The minor of `download.usenet@1` this adapter answers up to: that of the
/// id, category, state and time each item of `transfers` carries.
pub const USENET_MINOR: u32 = 2;

/// What this adapter says it is: the contract it speaks, as `plugin.toml` names it, and the
/// release it supports.
#[must_use]
pub fn about() -> About {
    About {
        speaks: vec![lemonfiber_contract::spoken_at(
            download::usenet::CAPABILITY,
            download::usenet::MAJOR,
            USENET_MINOR,
        )],
        upstream: UPSTREAM.to_owned(),
        releases: vec![Release {
            version: RELEASE.to_owned(),
            digest: DIGEST.to_owned(),
        }],
    }
}

/// The contract, served from `sabnzbd` under `key`, ready while SABnzbd answers.
#[must_use]
pub fn kit(key: String, sabnzbd: Arc<Sabnzbd>) -> Kit {
    let asked = Arc::clone(&sabnzbd);
    let ready: Readiness = Arc::new(move || {
        let asked = Arc::clone(&asked);
        Box::pin(async move { asked.answers().await })
    });
    Kit::new(key, about())
        .ready_when(ready)
        .serving(download::usenet::served(sabnzbd))
}

#[cfg(test)]
mod tests;
