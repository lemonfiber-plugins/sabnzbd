use std::sync::Arc;

use lemonfiber_adapter_kit::testing::asked as through_the_kit;
use lemonfiber_manifest::Date;
use lemonfiber_ports::http::Method;
use lemonfiber_ports::service::{
    Failure, ProviderAt, ProviderLogin, Recorded, Standing, UsenetAccount, UsenetAccounts,
};

use super::super::tests::{asked, client, BASE, KEY};
use super::{recorded_quota, size_of};
use crate::adapter::kit;

const SERVERS: &str = r#"{"config":{"servers":[
    {"name":"news.example.com","displayname":"Block 500","enable":1,"quota":"500 G",
     "usage_at_start":100,"expire_date":"2026-09-01","username":"someone","password":"****"},
    {"name":"backup.example.com","displayname":"","enable":0,"quota":"","usage_at_start":0,
     "expire_date":""}
]}}"#;

const STATS: &str = r#"{"total":9,"servers":{"news.example.com":{
    "total":2048,"month":10,"week":5,
    "daily":{"2026-08-14":600,"2026-08-15":400,"not-a-day":999}}}}"#;

const STATUS: &str = r#"{"status":{"servers":[
    {"servername":"Block 500","serveractive":true,"serveractiveconn":2,"servertotalconn":8,
     "servererror":"Too many connections to server news.example.com [502 Too many connections]"}
]}}"#;

const ONE_SERVER: &str = r#"{"config":{"servers":[{"name":"news.example.com"}]}}"#;

const NO_STATS: &str = r#"{"servers":{}}"#;

fn day(year: u16, month: u8, day: u8) -> Date {
    Date { year, month, day }
}

#[tokio::test]
async fn each_account_carries_what_was_recorded_and_what_was_measured() {
    let (sabnzbd, http) = client(vec![(200, SERVERS), (200, STATS), (200, STATUS)]);
    assert_eq!(
        sabnzbd.accounts().await.unwrap_or_default(),
        vec![
            UsenetAccount {
                name: "Block 500".to_owned(),
                enabled: true,
                quota: Some(Recorded {
                    cap: 500 * (1 << 30),
                    from: 100,
                }),
                downloaded: 2048,
                daily: vec![(day(2026, 8, 14), 600), (day(2026, 8, 15), 400)],
                expires_on: Some(day(2026, 9, 1)),
                standing: Some(Standing {
                    ready: 2,
                    configured: 8,
                    serving: true,
                    trouble: Some(
                        "Too many connections to server news.example.com [502 Too many connections]"
                            .to_owned()
                    ),
                }),
                at: None,
            },
            UsenetAccount {
                name: "backup.example.com".to_owned(),
                enabled: false,
                quota: None,
                downloaded: 0,
                daily: Vec::new(),
                expires_on: None,
                standing: None,
                at: None,
            },
        ]
    );
    assert_eq!(
        asked(&http),
        [
            format!("{BASE}/api?mode=get_config&section=servers&output=json&apikey={KEY}"),
            format!("{BASE}/api?mode=server_stats&output=json&apikey={KEY}"),
            format!("{BASE}/api?mode=fullstatus&skip_dashboard=1&output=json&apikey={KEY}"),
        ]
    );
}

#[tokio::test]
async fn a_live_view_with_nothing_filled_in_reads_as_an_account_in_rotation() {
    let bare = r#"{"status":{"servers":[{"servername":"news.example.com"}]}}"#;
    let (sabnzbd, _) = client(vec![(200, ONE_SERVER), (200, NO_STATS), (200, bare)]);
    assert_eq!(
        sabnzbd
            .accounts()
            .await
            .unwrap_or_default()
            .first()
            .and_then(|account| account.standing.clone()),
        Some(Standing {
            ready: 0,
            configured: 0,
            serving: true,
            trouble: None,
        })
    );
}

#[tokio::test]
async fn connection_counts_that_make_no_sense_are_read_as_none_held() {
    let impossible = r#"{"status":{"servers":[{"servername":"news.example.com",
        "serveractiveconn":-4,"servertotalconn":-8,"servererror":"   "}]}}"#;
    let (sabnzbd, _) = client(vec![(200, ONE_SERVER), (200, NO_STATS), (200, impossible)]);
    assert_eq!(
        sabnzbd
            .accounts()
            .await
            .unwrap_or_default()
            .first()
            .and_then(|account| account.standing.clone()),
        Some(Standing {
            ready: 0,
            configured: 0,
            serving: true,
            trouble: None,
        })
    );
}

#[tokio::test]
async fn an_account_with_no_enabled_flag_is_read_as_one_in_use() {
    let (sabnzbd, _) = client(vec![
        (200, ONE_SERVER),
        (200, NO_STATS),
        (200, r#"{"status":{}}"#),
    ]);
    assert_eq!(
        sabnzbd.accounts().await.unwrap_or_default(),
        vec![UsenetAccount {
            name: "news.example.com".to_owned(),
            enabled: true,
            quota: None,
            downloaded: 0,
            daily: Vec::new(),
            expires_on: None,
            standing: None,
            at: None,
        }]
    );
}

#[tokio::test]
async fn accounts_that_cannot_be_read_are_a_failure_rather_than_an_empty_list() {
    assert!(matches!(
        client(vec![(200, "not json")]).0.accounts().await,
        Err(Failure::Refused { .. })
    ));
    assert!(matches!(
        client(vec![(200, SERVERS)]).0.accounts().await,
        Err(Failure::Unavailable { .. })
    ));
    assert!(matches!(
        client(vec![(200, SERVERS), (200, STATS)])
            .0
            .accounts()
            .await,
        Err(Failure::Unavailable { .. })
    ));
}

#[test]
fn a_recorded_size_reads_the_way_the_client_wrote_it() {
    for (written, bytes) in [
        ("1024", Some(1024_u64)),
        ("1K", Some(1 << 10)),
        ("10 M", Some(10 * (1 << 20))),
        ("100G", Some(100 * (1 << 30))),
        ("1.5G", Some(1024 * 1024 * 1024 + 512 * 1024 * 1024)),
        ("2 GiB", Some(2 * (1 << 30))),
        ("2T", Some(2 * (1 << 40))),
        ("1P", Some(1 << 50)),
        ("", None),
        ("-1", None),
        ("unlimited", None),
        ("100Z", None),
        ("1.x", None),
        ("999999999999P", None),
        ("16383.99999P", None),
    ] {
        assert_eq!(size_of(written), bytes, "{written:?}");
    }
}

#[test]
fn an_allowance_of_zero_is_not_an_allowance() {
    assert_eq!(recorded_quota("0", 0), None);
    assert_eq!(
        recorded_quota("1G", -5),
        Some(Recorded {
            cap: 1 << 30,
            from: 0,
        })
    );
}

const AT_HOSTS: &str = r#"{"config":{"servers":[
    {"name":"news.example.com","displayname":"Block 500","host":"news.example.com","port":563,
     "ssl":1,"username":"someone","password":"**********","quota":"500G"},
    {"name":"news.provider.test","host":"backup.example.com","port":119,"ssl":0,
     "username":"","quota":""},
    {"name":"odd","host":"odd.example.com","port":70000,"ssl":0}
]}}"#;

const SET: &str = r#"{"config":{"servers":[{"name":"news.provider.test"}]}}"#;

fn login(host: &str) -> ProviderLogin {
    ProviderLogin {
        host: host.to_owned(),
        port: 563,
        tls: true,
        username: "someone".to_owned(),
        password: "the password&more".to_owned(),
    }
}

fn posted(http: &lemonfiber_fixtures::http::Fake) -> Option<lemonfiber_ports::http::Request> {
    http.requests()
        .into_iter()
        .find(|one| one.method == Method::Post)
}

#[tokio::test]
async fn each_account_says_where_and_as_whom_it_is_reached() {
    let (sabnzbd, _) = client(vec![
        (200, AT_HOSTS),
        (200, NO_STATS),
        (200, r#"{"status":{}}"#),
    ]);
    let held: Vec<Option<ProviderAt>> = sabnzbd
        .accounts()
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|account| account.at)
        .collect();
    assert_eq!(
        held,
        vec![
            Some(ProviderAt {
                host: "news.example.com".to_owned(),
                port: 563,
                tls: true,
                username: "someone".to_owned(),
            }),
            Some(ProviderAt {
                host: "backup.example.com".to_owned(),
                port: 119,
                tls: false,
                username: String::new(),
            }),
            None,
        ]
    );
}

#[tokio::test]
async fn the_account_at_the_host_is_set_in_place_keeping_its_quota() {
    let (sabnzbd, http) = client(vec![(200, AT_HOSTS), (200, SET)]);
    let set = sabnzbd.set_provider(&login("NEWS.example.com"), 12).await;
    assert!(set.is_ok(), "{set:?}");
    let request = posted(&http);
    assert_eq!(
        request.as_ref().map(|one| one.url.clone()),
        Some(format!("{BASE}/api"))
    );
    assert_eq!(
        request.and_then(|one| one.body),
        Some(format!(
            "mode=set_config&section=servers&host=NEWS.example.com&port=563&ssl=1\
             &username=someone&password=the+password%26more&keyword=news.example.com\
             &quota=500G&output=json&apikey={KEY}"
        ))
    );
    assert!(asked(&http).iter().all(|url| !url.contains("password")));
}

#[tokio::test]
async fn an_account_at_a_new_host_is_added_enabled_under_a_name_nothing_holds() {
    let (sabnzbd, http) = client(vec![(200, AT_HOSTS), (200, SET)]);
    let set = sabnzbd
        .set_provider(
            &ProviderLogin {
                tls: false,
                ..login("News.Provider.test")
            },
            12,
        )
        .await;
    assert!(set.is_ok(), "{set:?}");
    assert_eq!(
        posted(&http).and_then(|one| one.body),
        Some(format!(
            "mode=set_config&section=servers&host=News.Provider.test&port=563&ssl=0\
             &username=someone&password=the+password%26more&keyword=news.provider.test%401\
             &enable=1&connections=12&output=json&apikey={KEY}"
        ))
    );
}

#[tokio::test]
async fn a_client_that_will_not_take_it_is_a_refusal_that_says_so() {
    let (sabnzbd, _) = client(vec![
        (200, ONE_SERVER),
        (200, r#"{"status":false,"error":"Configuration locked"}"#),
    ]);
    let set = sabnzbd.set_provider(&login("news.provider.test"), 12).await;
    assert!(
        matches!(&set, Err(Failure::Refused { detail, .. })
            if detail == "the Usenet account could not be set: Configuration locked"),
        "{set:?}"
    );
}

#[tokio::test]
async fn a_connection_count_outside_the_range_is_refused_before_anything_is_asked() {
    for outside in [0, 501] {
        let (sabnzbd, http) = client(vec![(200, AT_HOSTS), (200, SET)]);
        let set = sabnzbd
            .set_provider(&login("news.provider.test"), outside)
            .await;
        assert!(
            matches!(&set, Err(Failure::Refused { detail, .. }) if detail.contains("an account is given 1 to 500")),
            "{set:?}"
        );
        assert!(asked(&http).is_empty() && posted(&http).is_none());
    }
}

#[tokio::test]
async fn a_login_that_names_no_host_is_refused_before_anything_is_asked() {
    for host in ["", " "] {
        let (sabnzbd, http) = client(vec![(200, AT_HOSTS), (200, SET)]);
        let set = sabnzbd.set_provider(&login(host), 12).await;
        assert!(
            matches!(&set, Err(Failure::Refused { detail, .. }) if detail.contains("no host")),
            "{set:?}"
        );
        assert!(asked(&http).is_empty() && posted(&http).is_none());
    }
}

#[tokio::test]
async fn nothing_is_set_where_the_accounts_cannot_be_read() {
    let (sabnzbd, http) = client(vec![(503, "")]);
    let set = sabnzbd.set_provider(&login("news.provider.test"), 12).await;
    assert!(matches!(set, Err(Failure::Unavailable { .. })), "{set:?}");
    assert!(posted(&http).is_none());
}

#[tokio::test]
async fn a_set_answered_with_an_error_status_is_its_refusal() {
    let (sabnzbd, _) = client(vec![(200, ONE_SERVER), (500, "broken")]);
    let set = sabnzbd.set_provider(&login("news.provider.test"), 12).await;
    assert!(matches!(set, Err(Failure::Refused { .. })), "{set:?}");
}

#[tokio::test]
async fn a_second_call_with_the_same_login_sets_that_login_on_the_same_account_and_nothing_else() {
    let (sabnzbd, http) = client(vec![
        (200, r#"{"config":{"servers":[]}}"#),
        (200, SET),
        (
            200,
            r#"{"config":{"servers":[{"name":"news.provider.test","host":"news.provider.test","port":563,"ssl":1,"username":"someone","quota":""}]}}"#,
        ),
        (200, SET),
    ]);
    for _ in 0..2 {
        let set = sabnzbd.set_provider(&login("news.provider.test"), 12).await;
        assert!(set.is_ok(), "{set:?}");
    }
    let sent: Vec<Option<String>> = http
        .requests()
        .into_iter()
        .filter(|one| one.method == Method::Post)
        .map(|one| one.body)
        .collect();
    let a_login = "mode=set_config&section=servers&host=news.provider.test&port=563&ssl=1\
                   &username=someone&password=the+password%26more&keyword=news.provider.test";
    assert_eq!(
        sent,
        [
            Some(format!(
                "{a_login}&enable=1&connections=12&output=json&apikey={KEY}"
            )),
            Some(format!("{a_login}&quota=&output=json&apikey={KEY}")),
        ]
    );
}

#[tokio::test]
async fn what_is_refused_names_neither_the_username_nor_the_password() {
    for (refusing, refused) in [
        (
            (500, "could not save someone / the password&more"),
            "HTTP 500",
        ),
        (
            (500, "username=someone&password=the+password%26more"),
            "HTTP 500",
        ),
        (
            (
                200,
                r#"{"status":false,"error":"could not save someone / the password&more"}"#,
            ),
            "the Usenet account could not be set",
        ),
        (
            (
                200,
                r#"{"status":false,"error":"username=someone&password=the+password%26more"}"#,
            ),
            "the Usenet account could not be set",
        ),
    ] {
        let (sabnzbd, http) = client(vec![(200, ONE_SERVER), refusing]);
        let body = serde_json::json!({ "login": login("news.provider.test"), "connections": 12 });
        let (status, answer) = through_the_kit(
            kit(KEY.to_owned(), Arc::new(sabnzbd)).router(),
            "POST",
            "/lemonfiber/download.usenet/v1/set_provider",
            Some(KEY),
            &body.to_string(),
        )
        .await;
        assert!(!status.is_success() && posted(&http).is_some());
        let said = String::from_utf8_lossy(&answer).into_owned();
        assert!(said.contains(refused), "{said}");
        assert!(
            ["someone", "the password", "the+password"]
                .iter()
                .all(|one| !said.contains(one)),
            "{said}"
        );
    }
}
