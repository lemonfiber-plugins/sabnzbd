//! Every conformance recording, held to the one judge the core reads recordings with, the
//! release the adapter says they were taken from, and the contracts it says it speaks.

use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn manifest() -> toml::Table {
    std::fs::read_to_string(root().join("plugin.toml"))
        .ok()
        .and_then(|text| text.parse().ok())
        .unwrap_or_default()
}

fn services() -> Vec<toml::Table> {
    manifest()
        .get("service")
        .and_then(toml::Value::as_array)
        .map(|services| {
            services
                .iter()
                .filter_map(|one| one.as_table().cloned())
                .collect()
        })
        .unwrap_or_default()
}

fn text(table: &toml::Table, field: &str) -> String {
    table
        .get(field)
        .and_then(toml::Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

fn plugin_id() -> String {
    manifest()
        .get("plugin")
        .and_then(toml::Value::as_table)
        .map(|plugin| text(plugin, "id"))
        .unwrap_or_default()
}

fn upstream() -> toml::Table {
    let id = plugin_id();
    services()
        .into_iter()
        .find(|one| text(one, "id") == id)
        .unwrap_or_default()
}

#[test]
fn every_case_the_manifest_declares_passes_the_judge_the_core_reads_recordings_with() {
    assert_eq!(
        lemonfiber_plugin::conformance::unpassed(&root()),
        Vec::<String>::new()
    );
}

#[test]
fn the_adapter_names_the_release_and_digest_its_recordings_were_taken_from() {
    let about = sabnzbd_adapter::adapter::about();
    let upstream = upstream();
    assert_eq!(
        about
            .releases
            .iter()
            .map(|release| (release.version.clone(), release.digest.clone()))
            .collect::<Vec<_>>(),
        [(text(&upstream, "tag"), text(&upstream, "digest"))]
    );
}

#[test]
fn the_adapter_says_it_speaks_each_contract_exactly_as_the_manifest_names_it() {
    assert_eq!(
        lemonfiber_plugin::conformance::unsaid(
            &root(),
            "sabnzbd-adapter",
            &sabnzbd_adapter::adapter::about().speaks
        ),
        Vec::<String>::new()
    );
}
