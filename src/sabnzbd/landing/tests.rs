use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use lemonfiber_adapter_kit::credential::Holding;
use lemonfiber_fixtures::http::{Answer, Fake};
use lemonfiber_ports::service::Transfers as _;

use super::super::tests::{asked, client, BASE, KEY};
use super::super::Sabnzbd;

const STARTED_WITH: &str = r#"{"status":{"completedir":"/config/Downloads/complete","downloaddir":"/config/Downloads/incomplete"}}"#;

const BELOW: &str = r#"{"status":{"completedir":"/data/downloads/complete","downloaddir":"/data/downloads/incomplete"}}"#;

const CHOSEN: &str =
    r#"{"status":{"completedir":"/data/mine","downloaddir":"/config/Downloads/incomplete/"}}"#;

const IDLE: &str = r#"{"queue":{"slots":[]}}"#;

const BUSY: &str = r#"{"queue":{"slots":[{"filename":"One","percentage":"5","status":"Downloading","timeleft":"0:01:00"}]}}"#;

const A_MOMENT: Duration = Duration::from_millis(1);

const LONG_AFTER: Duration = Duration::from_millis(100);

fn set(keyword: &str, folder: &str) -> String {
    format!("{BASE}/api?mode=set_config&section=misc&keyword={keyword}&value={folder}&output=json&apikey={KEY}")
}

fn written(sent: Vec<String>) -> Vec<String> {
    sent.into_iter()
        .filter(|url| url.contains("mode=set_config"))
        .collect()
}

#[tokio::test]
async fn the_folders_beside_its_settings_become_ones_below_the_data_folder_and_are_read_back() {
    let (sabnzbd, http) = client(vec![
        (200, STARTED_WITH),
        (200, IDLE),
        (200, "{}"),
        (200, "{}"),
        (200, BELOW),
    ]);
    assert_eq!(sabnzbd.land_in_data().await.ok(), Some(false));
    assert_eq!(sabnzbd.land_in_data().await.ok(), Some(true));
    assert_eq!(
        written(asked(&http)),
        [
            set("complete_dir", "%2Fdata%2Fdownloads%2Fcomplete"),
            set("download_dir", "%2Fdata%2Fdownloads%2Fincomplete"),
        ]
    );
}

#[tokio::test]
async fn a_folder_somebody_chose_stays_and_the_other_one_is_still_changed() {
    let (sabnzbd, http) = client(vec![(200, CHOSEN), (200, IDLE), (200, "{}")]);
    assert_eq!(sabnzbd.land_in_data().await.ok(), Some(false));
    assert_eq!(
        written(asked(&http)),
        [set("download_dir", "%2Fdata%2Fdownloads%2Fincomplete")]
    );
}

#[tokio::test]
async fn nothing_is_changed_while_anything_is_in_the_queue() {
    let (sabnzbd, http) = client(vec![(200, STARTED_WITH), (200, BUSY)]);
    assert_eq!(sabnzbd.land_in_data().await.ok(), Some(false));
    assert!(written(asked(&http)).is_empty());
}

#[tokio::test]
async fn it_looks_again_until_sabnzbd_can_be_asked_and_nothing_is_left_to_change() {
    let (sabnzbd, http) = client(vec![
        (500, ""),
        (200, STARTED_WITH),
        (500, ""),
        (200, STARTED_WITH),
        (200, IDLE),
        (500, ""),
        (200, BELOW),
    ]);
    sabnzbd.landing(Duration::from_millis(1)).await;
    assert_eq!(asked(&http).len(), 7);
}

struct Changing(Mutex<&'static str>);

impl Holding for Changing {
    fn key(&self) -> Result<String, String> {
        Ok((*self.0.lock().unwrap_or_else(PoisonError::into_inner)).to_owned())
    }
}

#[tokio::test]
async fn a_key_sabnzbd_refused_is_not_presented_again() {
    let (sabnzbd, http) = client(vec![(403, "API Key Incorrect")]);
    let looking = tokio::time::timeout(LONG_AFTER, sabnzbd.landing(A_MOMENT));
    assert!(looking.await.is_err());
    assert_eq!(asked(&http).len(), 1);
}

#[tokio::test]
async fn it_looks_again_once_another_key_is_held() {
    let http = Fake::in_turn(
        [(403, "API Key Incorrect"), (200, BELOW)]
            .map(|(status, body)| Answer::reply(status, body))
            .into(),
    );
    let held = Arc::new(Changing(Mutex::new("one")));
    let sabnzbd = Sabnzbd::new(http.clone(), BASE, held.clone());
    let looking = tokio::time::timeout(LONG_AFTER, sabnzbd.landing(A_MOMENT));
    assert!(looking.await.is_err());
    *held.0.lock().unwrap_or_else(PoisonError::into_inner) = "another";
    sabnzbd.landing(A_MOMENT).await;
    assert_eq!(asked(&http).len(), 2);
}

#[tokio::test]
async fn it_looks_again_once_sabnzbd_took_the_key_from_somebody_who_asked() {
    let (sabnzbd, http) = client(vec![(403, "API Key Incorrect"), (200, IDLE), (200, BELOW)]);
    let looking = tokio::time::timeout(LONG_AFTER, sabnzbd.landing(A_MOMENT));
    assert!(looking.await.is_err());
    assert_eq!(sabnzbd.transfers().await.ok(), Some(Vec::new()));
    sabnzbd.landing(A_MOMENT).await;
    assert_eq!(asked(&http).len(), 3);
}
