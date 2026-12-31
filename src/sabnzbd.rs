//! SABnzbd, the Usenet client, asked through its own API with the key lemonfiber wrote
//! for this adapter.

use std::sync::Arc;

use lemonfiber_adapter_kit::credential::Holding;
use lemonfiber_adapter_kit::endpoint::{form_encoded, Endpoint};
use lemonfiber_ports::http::{Http, Method, Request, Response};
use lemonfiber_ports::service::Failure;

use refusal::Refusal;

mod accounts;
mod fetching;
mod filing;
mod landing;
mod metering;
mod queue;
mod refusal;
mod scheduling;
mod throttling;

/// What every failure is blamed on.
pub const SERVICE: &str = "sabnzbd";

const REFUSED: u16 = 403;

const NO_KEY: &str =
    "this adapter could not read the key lemonfiber keeps for SABnzbd in upstream.json";

/// What SABnzbd says where its settings are locked against every change.
const LOCKED: &str = "Configuration locked";

const KEY_FIELD: &str = "apikey";

const MODE: &str = "mode";

const OUTPUT: (&str, &str) = ("output", "json");

const VERSION: &str = "version";

const QUEUE: &str = "queue";

const KILOBYTE: u64 = 1024;

const GET_CONFIG: &str = "get_config";

const SET_CONFIG: &str = "set_config";

const SERVER_STATS: &str = "server_stats";

const FULLSTATUS: &str = "fullstatus";

const SKIP_DASHBOARD: (&str, &str) = ("skip_dashboard", "1");

const SECTION: &str = "section";

const KEYWORD: &str = "keyword";

const MISC: &str = "misc";

const DOWNLOADING: &str = "Downloading";

const CONTENT_TYPE: &str = "content-type";

const FORM: &str = "application/x-www-form-urlencoded";

/// A client for one SABnzbd, presenting the key `held` supplies on every call.
pub struct Sabnzbd {
    endpoint: Endpoint,
    held: Arc<dyn Holding>,
    refusal: Refusal,
}

impl Sabnzbd {
    /// The SABnzbd reached at `base` over `http`, asked with the key `held` supplies.
    #[must_use]
    pub fn new(http: Arc<dyn Http>, base: impl Into<String>, held: Arc<dyn Holding>) -> Self {
        Self {
            endpoint: Endpoint::new(http, base, SERVICE),
            held,
            refusal: Refusal::default(),
        }
    }

    /// Whether SABnzbd answers what it answers without a key: its version.
    pub async fn answers(&self) -> bool {
        let fields = form_encoded(&[(MODE, VERSION), OUTPUT]);
        self.endpoint
            .send(&get(self.endpoint.url(&format!("/api?{fields}"))))
            .await
            .is_ok_and(|response| response.is_success())
    }

    fn key(&self) -> Result<String, Failure> {
        self.held
            .key()
            .map_err(|_| self.endpoint.refused_itself(NO_KEY))
    }

    fn is_refused(&self) -> bool {
        self.held
            .key()
            .is_ok_and(|key| self.refusal.is(key.as_str()))
    }

    async fn sent(&self, request: &Request, key: &str) -> Result<Response, Failure> {
        let response = self.endpoint.send(request).await?;
        if response.status == REFUSED {
            self.refusal.keep(key);
        } else if response.is_success() {
            self.refusal.forget();
        }
        Ok(without_its_words(response))
    }

    async fn read<T: serde::de::DeserializeOwned>(
        &self,
        mode: &str,
        fields: &[(&str, &str)],
        whenever: &'static str,
    ) -> Result<T, Failure> {
        let key = self.key()?;
        let mut asked = vec![(MODE, mode)];
        asked.extend_from_slice(fields);
        asked.extend([OUTPUT, (KEY_FIELD, key.as_str())]);
        let request = get(self.endpoint.url(&format!("/api?{}", form_encoded(&asked))));
        let response = self.sent(&request, &key).await?;
        self.endpoint.decode(&response, whenever)
    }

    async fn page(&self, path: &str, fields: &[(&str, &str)]) -> Result<(), Failure> {
        let key = self.key()?;
        let mut asked = fields.to_vec();
        asked.push((KEY_FIELD, key.as_str()));
        let request = get(self
            .endpoint
            .url(&format!("/config/{path}?{}", form_encoded(&asked))));
        let response = self.sent(&request, &key).await?;
        self.endpoint.expect_success(&response)
    }

    async fn posted(
        &self,
        mode: &str,
        fields: &[(&str, &str)],
        whenever: &'static str,
    ) -> Result<(), Failure> {
        let key = self.key()?;
        let mut asked = vec![(MODE, mode)];
        asked.extend_from_slice(fields);
        asked.extend([OUTPUT, (KEY_FIELD, key.as_str())]);
        let request = Request {
            method: Method::Post,
            url: self.endpoint.url("/api"),
            headers: vec![(CONTENT_TYPE.to_owned(), FORM.to_owned())],
            body: Some(form_encoded(&asked)),
            pinned: None,
            deadline: None,
        };
        let response = self.sent(&request, &key).await?;
        let wrote: Answered = self.endpoint.decode(&response, whenever)?;
        if wrote.status {
            Ok(())
        } else {
            Err(self.endpoint.refused_for(whenever, &wrote.error, &[LOCKED]))
        }
    }

    async fn asked(
        &self,
        mode: &str,
        fields: &[(&str, &str)],
        whenever: &'static str,
    ) -> Result<(), Failure> {
        let wrote: Wrote = self.read(mode, fields, whenever).await?;
        if wrote.status {
            Ok(())
        } else {
            Err(self
                .endpoint
                .refused_in_parts(&[whenever, ": the client answered that it would not"]))
        }
    }
}

fn get(url: String) -> Request {
    Request {
        method: Method::Get,
        url,
        headers: Vec::new(),
        body: None,
        pinned: None,
        deadline: None,
    }
}

#[derive(serde::Deserialize)]
struct Answered {
    #[serde(default = "answered")]
    status: bool,
    #[serde(default)]
    error: String,
}

const fn answered() -> bool {
    true
}

#[derive(serde::Deserialize)]
struct Wrote {
    #[serde(default)]
    status: bool,
}

/// `response`, its body left out where it is no success: every request carries the key, which
/// such an answer may repeat.
fn without_its_words(mut response: Response) -> Response {
    if !response.is_success() {
        response.body.clear();
    }
    response
}

#[cfg(test)]
mod tests;
