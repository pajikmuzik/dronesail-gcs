//! Downloads from one fixed server: HTTPS only, no redirects, a size limit.

use std::time::Duration;

#[derive(Debug, PartialEq, Eq)]
pub enum DownloadError {
    NotPublished,
    TooLarge { max_bytes: u32 },
    Network { message: String },
}

fn network(message: impl std::fmt::Display) -> DownloadError {
    DownloadError::Network {
        message: message.to_string(),
    }
}

/// Nothing from another server, not even by a redirect.
pub fn client(timeout: Duration) -> reqwest::Result<reqwest::Client> {
    reqwest::Client::builder()
        .user_agent(crate::identity::USER_AGENT)
        .timeout(timeout)
        .https_only(true)
        .redirect(reqwest::redirect::Policy::none())
        .build()
}

/// The body of a successful answer, never more than `max` bytes.
pub async fn body(response: reqwest::Response, max: u32) -> Result<Vec<u8>, DownloadError> {
    body_with(response, max, |_, _| {}).await
}

/// The same, telling the bytes so far and all of them, if the server says.
pub async fn body_with(
    mut response: reqwest::Response,
    max: u32,
    mut progress: impl FnMut(u64, Option<u64>),
) -> Result<Vec<u8>, DownloadError> {
    let too_large = || DownloadError::TooLarge { max_bytes: max };
    let status = response.status();
    if status == reqwest::StatusCode::NOT_FOUND {
        return Err(DownloadError::NotPublished);
    }
    if !status.is_success() {
        return Err(network(format!("HTTP {status}")));
    }
    if response.content_length().is_some_and(|n| n > u64::from(max)) {
        return Err(too_large());
    }
    let total = response.content_length();
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(network)? {
        if body.len() + chunk.len() > max as usize {
            return Err(too_large());
        }
        body.extend_from_slice(&chunk);
        progress(body.len() as u64, total);
    }
    Ok(body)
}

pub async fn get(client: &reqwest::Client, url: &str, max: u32) -> Result<Vec<u8>, DownloadError> {
    body(client.get(url).send().await.map_err(network)?, max).await
}
