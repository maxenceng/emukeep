//! A release as the GitHub and Forgejo APIs describe it.

use crate::json_read::{Json, parse};

/// One file of a release.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asset {
    pub name: String,
    pub size: u64,
    /// The hex sha256 the release publishes for the file, when it does.
    pub sha256: Option<String>,
    pub url: String,
}

/// A release.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub tag: String,
    pub assets: Vec<Asset>,
}

/// The release `body` describes: an object, or the first of an array.
pub fn read(body: &str) -> Result<Release, String> {
    let json = parse(body).map_err(|err| format!("the release cannot be read: {err}"))?;
    let release = match &json {
        Json::Array(items) => items.first().ok_or("the repository has no release")?,
        other => other,
    };
    let tag = release
        .get("tag_name")
        .and_then(Json::as_str)
        .ok_or("the release names no tag")?
        .to_owned();
    let assets = release
        .get("assets")
        .and_then(Json::as_array)
        .unwrap_or_default()
        .iter()
        .filter_map(|asset| {
            Some(Asset {
                name: asset.get("name")?.as_str()?.to_owned(),
                size: u64::try_from(asset.get("size")?.as_i64()?).ok()?,
                sha256: asset
                    .get("digest")
                    .and_then(Json::as_str)
                    .and_then(|digest| digest.strip_prefix("sha256:"))
                    .map(str::to_owned),
                url: asset.get("browser_download_url")?.as_str()?.to_owned(),
            })
        })
        .collect();
    Ok(Release { tag, assets })
}

#[cfg(test)]
mod tests {
    use super::read;

    #[test]
    fn a_github_release_gives_its_tag_and_each_assets_digest() {
        let release = read(
            r#"{"tag_name":"v2.6","assets":[{"name":"Cemu-2.6-x86_64.AppImage","size":10,
            "digest":"sha256:abc","browser_download_url":"https://x/a"},
            {"name":"old","size":1,"digest":null,"browser_download_url":"https://x/b"}]}"#,
        )
        .expect("read");

        assert_eq!(release.tag, "v2.6");
        assert_eq!(release.assets[0].sha256.as_deref(), Some("abc"));
        assert_eq!(release.assets[1].sha256, None);
    }

    #[test]
    fn a_list_of_releases_is_read_by_its_first() {
        let release = read(r#"[{"tag_name":"1.4.18","assets":[]}]"#).expect("read");
        assert_eq!(release.tag, "1.4.18");
        assert!(read("[]").is_err());
    }
}
