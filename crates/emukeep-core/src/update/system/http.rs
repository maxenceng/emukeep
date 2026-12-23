//! HTTPS over ureq with rustls. Every wait is capped: a connect, the answer, and a download.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{Read as _, Write as _};
use std::path::Path;
use std::time::Duration;

use std::sync::Arc;

use ureq::Agent;
use ureq::tls::{TlsConfig, TlsProvider};

use crate::update::candidate::{Http, Reply};

/// The longest an API answer may take.
const API_WAIT: Duration = Duration::from_secs(30);
/// The longest a download may take: a build is under 150 MB.
const DOWNLOAD_WAIT: Duration = Duration::from_secs(30 * 60);
/// The largest API answer read.
const API_LIMIT: u64 = 8 * 1024 * 1024;

/// The real network.
pub struct SystemHttp;

// ring's provider is marked deprecated only for lacking post-quantum key exchange, which the
// release servers do not need.
#[allow(deprecated)]
fn agent(wait: Duration) -> Agent {
    let tls = TlsConfig::builder()
        .provider(TlsProvider::Rustls)
        .unversioned_rustls_crypto_provider(Arc::new(rustls::crypto::ring::default_provider()))
        .build();
    Agent::config_builder()
        .tls_config(tls)
        .timeout_global(Some(wait))
        .timeout_connect(Some(Duration::from_secs(10)))
        .http_status_as_error(false)
        .build()
        .into()
}

impl Http for SystemHttp {
    fn get(&self, url: &str, headers: &[(String, String)]) -> Result<Reply, String> {
        let mut request = agent(API_WAIT).get(url);
        for (name, value) in headers {
            request = request.header(name, value);
        }
        let mut response = request.call().map_err(|err| err.to_string())?;
        let status = response.status().as_u16();
        let headers: BTreeMap<String, String> = response
            .headers()
            .iter()
            .filter_map(|(name, value)| {
                Some((
                    name.as_str().to_ascii_lowercase(),
                    value.to_str().ok()?.to_owned(),
                ))
            })
            .collect();
        let body = response
            .body_mut()
            .with_config()
            .limit(API_LIMIT)
            .read_to_vec()
            .map_err(|err| err.to_string())?;
        Ok(Reply {
            status,
            headers,
            body,
        })
    }

    fn download(&self, url: &str, to: &Path, limit: u64) -> Result<(), String> {
        let mut response = agent(DOWNLOAD_WAIT)
            .get(url)
            .header("User-Agent", &format!("emukeep/{}", crate::VERSION))
            .call()
            .map_err(|err| err.to_string())?;
        let status = response.status().as_u16();
        if status != 200 {
            return Err(format!("the server answered {status}"));
        }
        let mut file = File::create(to).map_err(|err| format!("{}: {err}", to.display()))?;
        let mut body = response.body_mut().as_reader();
        let mut buffer = vec![0u8; 64 * 1024];
        let mut written = 0u64;
        loop {
            let read = body.read(&mut buffer).map_err(|err| err.to_string())?;
            if read == 0 {
                break;
            }
            written += read as u64;
            if written > limit {
                let _ = std::fs::remove_file(to);
                return Err(format!(
                    "it is larger than the {limit} bytes the release says"
                ));
            }
            file.write_all(&buffer[..read])
                .map_err(|err| format!("{}: {err}", to.display()))?;
        }
        Ok(())
    }
}
