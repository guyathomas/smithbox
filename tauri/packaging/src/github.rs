//! GitHub public releases. The API asset ID selects the download regardless of
//! the name of any C# archive on the same release.
use crate::{catalog::Release, download::Source, PRODUCT, VERSION};
use reqwest::blocking::{Client, Response};
use sb_contract::{AppError, ErrorCode, Result};
use std::{io::Read, time::Duration};

const RELEASES: &str = "https://api.github.com/repos/vawser/Smithbox/releases";
const INDEX_LIMIT: u64 = 2 * 1024 * 1024;
pub struct GitHub;

fn network(error: reqwest::Error) -> AppError {
    AppError::new(ErrorCode::Io, "Unable to download the Smithbox release from GitHub.")
        .with_details(error.without_url().to_string())
}

fn get(path: &str, accept: &str, seconds: u64) -> Result<Response> {
    let response = Client::builder()
        .https_only(true)
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(seconds))
        .user_agent(format!("{PRODUCT}/{VERSION}"))
        .build()
        .map_err(network)?
        .get(format!("{RELEASES}/{path}"))
        .header("Accept", accept)
        .send()
        .and_then(Response::error_for_status)
        .map_err(network)?;
    Ok(response)
}

impl Source for GitHub {
    fn latest(&self) -> Result<Release> {
        let mut body = Vec::new();
        get("latest", "application/vnd.github+json", 30)?.take(INDEX_LIMIT + 1).read_to_end(&mut body)?;
        if body.len() as u64 > INDEX_LIMIT {
            return Err(AppError::invalid("The GitHub release index is too large."));
        }
        serde_json::from_slice(&body)
            .map_err(|e| AppError::invalid("Invalid GitHub release data.").with_details(e.to_string()))
    }
    fn asset(&self, id: u64) -> Result<Box<dyn Read>> {
        Ok(Box::new(get(&format!("assets/{id}"), "application/octet-stream", 1800)?))
    }
}
