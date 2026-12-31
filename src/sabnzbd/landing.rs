//! Where a download given no category lands: below the data folder, beside everything else
//! that is downloaded.

use std::time::Duration;

use lemonfiber_ports::service::{Failure, Transfers};
use serde::Deserialize;

use super::{Sabnzbd, FULLSTATUS, KEYWORD, MISC, SECTION, SET_CONFIG, SKIP_DASHBOARD};

const COMPLETE: Beside = Beside {
    keyword: "complete_dir",
    was: "/config/Downloads/complete",
    becomes: "/data/downloads/complete",
};

const INCOMPLETE: Beside = Beside {
    keyword: "download_dir",
    was: "/config/Downloads/incomplete",
    becomes: "/data/downloads/incomplete",
};

/// A folder SABnzbd takes of its own accord beside its settings, and the one below the data
/// folder it becomes.
struct Beside {
    keyword: &'static str,
    was: &'static str,
    becomes: &'static str,
}

#[derive(Deserialize)]
struct Status {
    status: Folders,
}

#[derive(Deserialize)]
struct Folders {
    completedir: String,
    downloaddir: String,
}

impl Sabnzbd {
    /// Have a download given no category land below the data folder, where SABnzbd still
    /// keeps it beside its settings: whether nothing is left to change, as SABnzbd reads it
    /// back. A folder somebody chose stays, and nothing changes while anything is in the
    /// queue.
    ///
    /// # Errors
    ///
    /// Where SABnzbd cannot be asked.
    pub async fn land_in_data(&self) -> Result<bool, Failure> {
        let held: Status = self
            .read(
                FULLSTATUS,
                &[SKIP_DASHBOARD],
                "where downloads land could not be read",
            )
            .await?;
        let owed: Vec<Beside> = [
            (held.status.completedir, COMPLETE),
            (held.status.downloaddir, INCOMPLETE),
        ]
        .into_iter()
        .filter(|(folder, beside)| folder.trim_end_matches('/') == beside.was)
        .map(|(_, beside)| beside)
        .collect();
        if owed.is_empty() {
            return Ok(true);
        }
        if !self.transfers().await?.is_empty() {
            return Ok(false);
        }
        for one in owed {
            let _: serde_json::Value = self
                .read(
                    SET_CONFIG,
                    &[
                        (SECTION, MISC),
                        (KEYWORD, one.keyword),
                        ("value", one.becomes),
                    ],
                    "where downloads land could not be set",
                )
                .await?;
        }
        Ok(false)
    }

    /// Look at where downloads land `after` each wait, until nothing is left to change. A key
    /// SABnzbd refused is not presented again for it: not until another one is held, or
    /// SABnzbd took it from somebody else who asked.
    pub async fn landing(&self, after: Duration) {
        loop {
            tokio::time::sleep(after).await;
            if self.is_refused() {
                continue;
            }
            if matches!(self.land_in_data().await, Ok(true)) {
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests;
