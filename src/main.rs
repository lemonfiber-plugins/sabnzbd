//! The adapter's process: read the plugin's key, then answer the core until stopped.

use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use lemonfiber_adapter_kit::credential::Upstream;
use lemonfiber_adapter_kit::settings::{asked, Asked, Settings};
use lemonfiber_adapter_kit::web::Web;
use lemonfiber_contract::adapter::about_path;
use sabnzbd_adapter::sabnzbd::Sabnzbd;

const LOOKS_AFTER: Duration = Duration::from_secs(60);

#[tokio::main]
async fn main() -> ExitCode {
    let outcome = match asked(std::env::args().skip(1), sabnzbd_adapter::adapter::ADDRESS) {
        Ok(Asked::Serve(settings)) => serve(&settings).await,
        Ok(Asked::Health(settings)) => health(&settings).await,
        Err(why) => Err(why),
    };
    match outcome {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("sabnzbd-adapter: {why}");
            ExitCode::FAILURE
        }
    }
}

async fn serve(settings: &Settings) -> Result<(), String> {
    let key = lemonfiber_adapter_kit::key_in(&settings.configuration)
        .map_err(|why| format!("the plugin's key could not be read: {why}"))?;
    if key.is_empty() {
        return Err("the plugin's key is empty".to_owned());
    }
    let web = Web::new().map_err(|why| format!("no HTTP client could be made: {why}"))?;
    let sabnzbd = Arc::new(Sabnzbd::new(
        Arc::new(web),
        settings.upstream.clone(),
        Arc::new(Upstream::in_directory(
            &settings.configuration,
            sabnzbd_adapter::adapter::API_KEY,
        )),
    ));
    let listener = tokio::net::TcpListener::bind(&settings.listen)
        .await
        .map_err(|why| format!("{} could not be listened on: {why}", settings.listen))?;
    eprintln!("sabnzbd-adapter: answering on {}", settings.listen);
    let landing = Arc::clone(&sabnzbd);
    tokio::spawn(async move { landing.landing(LOOKS_AFTER).await });
    lemonfiber_adapter_kit::serving(
        sabnzbd_adapter::adapter::kit(key, sabnzbd),
        listener,
        stopped(),
    )
    .await
    .map_err(|why| format!("serving stopped: {why}"))
}

async fn health(settings: &Settings) -> Result<(), String> {
    let key = lemonfiber_adapter_kit::key_in(&settings.configuration)
        .map_err(|why| format!("the plugin's key could not be read: {why}"))?;
    let port = settings
        .listen
        .rsplit_once(':')
        .map(|(_, port)| port)
        .ok_or_else(|| format!("{} names no port", settings.listen))?;
    let answer = lemonfiber_adapter_kit::web::client_builder()
        .build()
        .map_err(|why| format!("no client could be built: {why}"))?
        .get(format!("http://127.0.0.1:{port}{}", about_path()))
        .bearer_auth(key)
        .timeout(std::time::Duration::from_secs(3))
        .send()
        .await
        .map_err(|why| format!("nothing answered: {why}"))?;
    if answer.status().is_success() {
        Ok(())
    } else {
        Err(format!("it answered {}", answer.status()))
    }
}

async fn stopped() {
    let interrupted = tokio::signal::ctrl_c();
    match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
        Ok(mut terminated) => {
            tokio::select! {
                _ = interrupted => {}
                _ = terminated.recv() => {}
            }
        }
        Err(_) => {
            let _ = interrupted.await;
        }
    }
}
