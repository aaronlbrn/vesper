//! Every request Vesper sends to the internet starts here.

use ureq::config::ConfigBuilder;
use ureq::tls::{RootCerts, TlsConfig};
use ureq::typestate::AgentScope;

/// Trusts the certificates of Windows, not only a list built in Vesper: some antivirus and company
/// networks open every page and sign it again with their own.
pub fn client() -> ConfigBuilder<AgentScope> {
    ureq::Agent::config_builder()
        .tls_config(TlsConfig::builder().root_certs(RootCerts::PlatformVerifier).build())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};

    fn sources(dir: &Path) -> Vec<PathBuf> {
        std::fs::read_dir(dir)
            .unwrap()
            .flatten()
            .flat_map(|entry| match entry.path() {
                path if path.is_dir() => sources(&path),
                path => vec![path],
            })
            .filter(|path| path.extension().is_some_and(|e| e == "rs") && !path.ends_with("http.rs"))
            .collect()
    }

    #[test]
    fn the_certificates_of_windows_are_trusted() {
        let agent = client().build().new_agent();
        assert!(matches!(agent.config().tls_config().root_certs(), RootCerts::PlatformVerifier));
    }

    // One client built apart would have no internet behind these antivirus, without anyone noticing
    #[test]
    fn no_request_is_built_elsewhere() {
        for path in sources(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src")) {
            let text = std::fs::read_to_string(&path).unwrap();
            for own in ["Agent::config_builder", "Agent::new_with", "ureq::get(", "ureq::post(", "ureq::agent("] {
                assert!(!text.contains(own), "{own} dans {}", path.display());
            }
        }
    }

    #[test]
    #[ignore = "asks real sites; read-only"]
    fn real_sites_are_accepted() {
        let agent = client().timeout_global(Some(std::time::Duration::from_secs(20))).build().new_agent();
        for url in [
            "https://store.steampowered.com/api/appdetails?appids=400&filters=movies",
            "https://www.steamgriddb.com/",
            "https://catalog.gamepass.com/sigls/v2?id=fdd9e2a7-0fee-49f6-ad69-4354098401ff&language=en-us&market=US",
        ] {
            for turn in 1..=2 {
                let start = std::time::Instant::now();
                let status = agent.get(url).call().map(|r| r.status().as_u16());
                println!("{turn}. {url} : {status:?}, {:?}", start.elapsed());
                assert!(status.is_ok());
            }
        }
        for url in ["https://self-signed.badssl.com/", "https://untrusted-root.badssl.com/", "https://expired.badssl.com/"] {
            let answer = agent.get(url).call();
            println!("{url} : {answer:?}");
            assert!(!matches!(answer, Ok(_) | Err(ureq::Error::Timeout(_))), "doit être refusé, pas attendu");
        }
    }
}
