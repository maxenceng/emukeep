//! What is left of GitHub's rate limit, which `doctor` reports: a probe by `--candidate` asks for
//! one release and downloads one file, so the budget only has to be above a few requests.

use super::http::Http;
use super::time::utc;
use crate::json_read::{Json, parse};

/// The core rate limit of the caller.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Budget {
    pub remaining: u64,
    pub limit: u64,
    /// When it resets, as `YYYY-MM-DD HH:MM:SS UTC`.
    pub resets: String,
}

/// The rate limit `api.github.com` reports (asking does not use any of it). The reason when
/// GitHub cannot be reached or answers with no limit.
pub fn budget(http: &dyn Http, token: Option<&str>) -> Result<Budget, String> {
    let mut headers = vec![(
        "User-Agent".to_owned(),
        format!("emukeep/{}", crate::VERSION),
    )];
    if let Some(token) = token {
        headers.push(("Authorization".to_owned(), format!("Bearer {token}")));
    }
    let reply = http.get("https://api.github.com/rate_limit", &headers)?;
    if reply.status != 200 {
        return Err(format!("api.github.com answered {}", reply.status));
    }
    let text = String::from_utf8_lossy(&reply.body);
    let json = parse(&text).map_err(|err| format!("the rate limit cannot be read: {err}"))?;
    let core = json
        .get("resources")
        .and_then(|resources| resources.get("core"))
        .ok_or("api.github.com reports no rate limit")?;
    let number = |name: &str| {
        core.get(name)
            .and_then(Json::as_i64)
            .and_then(|n| u64::try_from(n).ok())
            .ok_or_else(|| format!("the rate limit has no {name}"))
    };
    Ok(Budget {
        remaining: number("remaining")?,
        limit: number("limit")?,
        resets: utc(number("reset")?),
    })
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::update::candidate::Reply;

    struct Says(u16, &'static str);

    impl Http for Says {
        fn get(&self, _: &str, _: &[(String, String)]) -> Result<Reply, String> {
            Ok(Reply {
                status: self.0,
                headers: Default::default(),
                body: self.1.as_bytes().to_vec(),
            })
        }

        fn download(&self, _: &str, _: &Path, _: u64) -> Result<(), String> {
            Err("no".to_owned())
        }
    }

    #[test]
    fn the_core_limit_is_read_with_its_reset_time() {
        let said = Says(
            200,
            r#"{"resources":{"core":{"limit":60,"remaining":7,"reset":1782000000}}}"#,
        );
        assert_eq!(
            budget(&said, None),
            Ok(Budget {
                remaining: 7,
                limit: 60,
                resets: "2026-06-21 00:00:00 UTC".to_owned()
            })
        );
    }

    #[test]
    fn an_answer_that_is_not_ok_is_the_reason() {
        assert!(budget(&Says(500, ""), None).is_err());
    }
}
