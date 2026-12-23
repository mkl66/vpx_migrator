//! Whether there is a newer version of this program: asks the page of the releases on GitHub once, at the start.
//! Only the address is asked for, nothing about this computer is sent, and nothing is downloaded.

const LATEST: &str = "https://github.com/mkl66/vpx_migrator/releases/latest";

/// The page with the newest release
pub fn page() -> &'static str {
    LATEST
}

/// The numbers of a version: "v1.4.0" -> [1, 4, 0]
fn numbers(version: &str) -> Option<Vec<u32>> {
    version.trim().trim_start_matches('v').split('.').map(|n| n.parse().ok()).collect()
}

/// The version in the address of a release, if it is newer than 'this': "https://.../releases/tag/v1.5.0" and "1.4.0" -> "1.5.0"
fn newer(address: &str, this: &str) -> Option<String> {
    let tag = address.rsplit_once("/releases/tag/")?.1;
    (numbers(tag)? > numbers(this)?).then(|| tag.trim_start_matches('v').to_string())
}

/// The newest version if it is newer than this one; none also when GitHub cannot be reached
pub fn ask() -> Option<String> {
    let agent: ureq::Agent = ureq::Agent::config_builder().max_redirects(0).timeout_global(Some(std::time::Duration::from_secs(15))).build().into();
    // GitHub answers with the address of the newest release
    let answer = agent.head(LATEST).header("User-Agent", "vpx_migrator").call().ok()?;
    newer(answer.headers().get("location")?.to_str().ok()?, env!("CARGO_PKG_VERSION"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        let at = |v: &str| format!("https://github.com/x/y/releases/tag/{v}");
        assert_eq!(newer(&at("v1.10.0"), "1.9.3").as_deref(), Some("1.10.0"));
        assert_eq!(newer(&at("v2.0"), "1.9.3").as_deref(), Some("2.0"));
        assert_eq!(newer(&at("v1.4.0"), "1.4.0"), None);
        assert_eq!(newer(&at("v1.2.0"), "1.4.0"), None);
        assert_eq!(newer(&at("beta"), "1.4.0"), None);
        assert_eq!(newer("https://github.com/x/y/releases", "1.4.0"), None);
    }
}
