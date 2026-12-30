//! Icon of a website the user agreed to show on Discord: the address the site itself gives for it.
//! Discord loads it from there, so only a public address is ever returned: never one of the home network.

use std::io::Read;
use std::net::{IpAddr, ToSocketAddrs};
use std::time::Duration;
use tauri::Url;
use ureq::ResponseExt;

/// Discord refuses a longer address
const LONGEST: usize = 256;
/// Smaller, it is a blur on Discord
const SMALLEST: u32 = 64;
/// What a site gives to phones without telling its size
const TOUCH_ICON: u32 = 180;
/// The icons are at the top of a page
const PAGE_START: u64 = 512 * 1024;
const TRIES: usize = 4;

/// `None`: no usable icon, or a site that is not on the public internet.
pub fn find(site: &str) -> Option<String> {
    let site = Url::parse(site).ok().filter(is_public)?;
    let agent = crate::http::client().timeout_global(Some(Duration::from_secs(9))).build().new_agent();
    let mut answer = agent.get(site.as_str()).call().ok()?;
    let page_url = Url::parse(&answer.get_uri().to_string()).ok()?;
    let mut page = Vec::new();
    answer.body_mut().as_reader().take(PAGE_START).read_to_end(&mut page).ok()?;
    icons(&String::from_utf8_lossy(&page), &page_url)
        .into_iter()
        .filter(|(url, _)| is_public(url))
        .take(TRIES)
        .find(|(url, told)| {
            let mut start = Vec::new();
            let read = agent.get(url.as_str()).call().ok().and_then(|mut a| a.body_mut().as_reader().take(32).read_to_end(&mut start).ok());
            read.is_some() && is_large_picture(&start, *told)
        })
        .map(|(url, _)| url.into())
}

/// The icons a page names with the size it tells, the largest first, then the place where phones look for one.
fn icons(page: &str, page_url: &Url) -> Vec<(Url, u32)> {
    let lower = page.to_ascii_lowercase();
    let mut found: Vec<(Url, u32)> = lower
        .match_indices("<link")
        .filter_map(|(at, tag)| {
            let rest = &page[at + tag.len()..];
            icon_of(&attributes(&rest[..rest.find('>')?]), page_url)
        })
        .collect();
    found.sort_by_key(|(_, size)| std::cmp::Reverse(*size));
    found.extend(page_url.join("/apple-touch-icon.png").ok().map(|url| (url, TOUCH_ICON)));
    found.into_iter().filter_map(|(url, size)| Some((secure(url)?, size))).collect()
}

fn icon_of(tag: &[(String, String)], page_url: &Url) -> Option<(Url, u32)> {
    let value = |name: &str| tag.iter().find(|(n, _)| n == name).map_or("", |(_, v)| v.as_str());
    let rel = value("rel").to_ascii_lowercase();
    let is = |kind: &str| rel.split_ascii_whitespace().any(|r| r == kind);
    let for_phones = is("apple-touch-icon") || is("apple-touch-icon-precomposed");
    if !for_phones && !is("icon") {
        return None;
    }
    let url = page_url.join(&value("href").replace("&amp;", "&")).ok()?;
    let path = url.path().to_ascii_lowercase();
    if value("href").is_empty() || path.ends_with(".svg") || path.ends_with(".ico") {
        return None;
    }
    let sizes = value("sizes").to_ascii_lowercase();
    let told = sizes.split_ascii_whitespace().filter_map(|s| s.split('x').next()?.parse().ok()).max();
    Some((url, told.unwrap_or(if for_phones { TOUCH_ICON } else { 0 })))
}

fn attributes(tag: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut rest = tag.trim_start_matches(|c: char| c.is_whitespace() || c == '/');
    while !rest.is_empty() {
        let end = rest.find(|c: char| c == '=' || c.is_whitespace()).unwrap_or(rest.len());
        let name = rest[..end].to_ascii_lowercase();
        rest = rest[end..].trim_start();
        let mut value = "";
        if let Some(after) = rest.strip_prefix('=') {
            let after = after.trim_start();
            let quote = after.chars().next().filter(|c| matches!(c, '"' | '\''));
            let (text, left) = match quote {
                Some(q) => after[1..].split_once(q).unwrap_or((&after[1..], "")),
                None => after.split_at(after.find(char::is_whitespace).unwrap_or(after.len())),
            };
            (value, rest) = (text, left);
        }
        out.push((name, value.trim().to_string()));
        rest = rest.trim_start_matches(|c: char| c.is_whitespace() || c == '/');
    }
    out
}

fn secure(mut url: Url) -> Option<Url> {
    if url.scheme() == "http" {
        url.set_scheme("https").ok()?;
    }
    (url.scheme() == "https" && url.as_str().len() <= LONGEST).then_some(url)
}

/// A PNG says its real size. For the others, the page is believed.
fn is_large_picture(start: &[u8], told: u32) -> bool {
    if start.starts_with(b"\x89PNG\r\n\x1a\n") {
        return start.get(16..20).is_some_and(|w| u32::from_be_bytes([w[0], w[1], w[2], w[3]]) >= SMALLEST);
    }
    let known = start.starts_with(&[0xff, 0xd8, 0xff]) || (start.starts_with(b"RIFF") && start.get(8..12) == Some(b"WEBP"));
    known && told >= SMALLEST
}

fn is_public(url: &Url) -> bool {
    let Some(host) = public_name(url) else {
        return false;
    };
    // A name of one's own can lead to the home network
    let port = url.port_or_known_default().unwrap_or(443);
    (host, port).to_socket_addrs().is_ok_and(|found| {
        let ips: Vec<IpAddr> = found.map(|a| a.ip()).collect();
        !ips.is_empty() && ips.iter().all(is_public_ip)
    })
}

/// The name of a site as the whole internet knows it. An address with a port, a password or only numbers is someone's own.
fn public_name(url: &Url) -> Option<&str> {
    let host = url.domain()?;
    let last = host.rsplit_once('.')?.1;
    let at_home = ["local", "localhost", "lan", "home", "internal", "arpa", "test"].contains(&last);
    (!at_home && url.port().is_none() && url.username().is_empty() && url.password().is_none()).then_some(host)
}

fn is_public_ip(ip: &IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let [a, b, ..] = v4.octets();
            // 100.64.0.0/10: private networks such as Tailscale
            !(v4.is_private() || v4.is_loopback() || v4.is_link_local() || v4.is_unspecified() || (a == 100 && b & 0xc0 == 64))
        }
        IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
            Some(v4) => is_public_ip(&IpAddr::V4(v4)),
            None => !(v6.is_loopback() || v6.is_unspecified() || v6.segments()[0] & 0xfe00 == 0xfc00 || v6.segments()[0] & 0xffc0 == 0xfe80),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(page: &str) -> Vec<(String, u32)> {
        icons(page, &Url::parse("https://www.arte.tv/fr/").unwrap()).into_iter().map(|(url, size)| (url.into(), size)).collect()
    }

    #[test]
    fn the_largest_icon_of_the_page_comes_first() {
        let page = r#"<head><LINK REL="shortcut icon" href="/favicon.ico"><link rel=icon href=small.png sizes=32x32>
            <link href='//cdn.arte.tv/a.png?v=1&amp;w=2' rel='apple-touch-icon'/><link rel="icon" type="image/png" sizes="96x96 512x512" href="big.png">
            <link rel="icon" href="logo.svg"><link rel="mask-icon" href="mask.png"><link rel="stylesheet" href="a.css"><link rel="icon" href="data:image/png;base64,AA">"#;
        assert_eq!(
            found(page),
            [
                ("https://www.arte.tv/fr/big.png".to_string(), 512),
                ("https://cdn.arte.tv/a.png?v=1&w=2".to_string(), 180),
                ("https://www.arte.tv/fr/small.png".to_string(), 32),
                ("https://www.arte.tv/apple-touch-icon.png".to_string(), 180),
            ]
        );
    }

    #[test]
    fn a_page_without_icon_leaves_the_usual_place() {
        for page in ["", "<link", "<link rel=\"icon", "<link rel=icon>", "é<link rel='icon' href=''>"] {
            assert_eq!(found(page), [("https://www.arte.tv/apple-touch-icon.png".to_string(), 180)], "{page}");
        }
    }

    #[test]
    fn an_address_too_long_for_discord_is_left_out() {
        assert_eq!(found(&format!("<link rel=icon href=/{}.png>", "a".repeat(300))).len(), 1);
    }

    #[test]
    fn nothing_of_the_home_network_is_told() {
        let name = |url: &str| public_name(&Url::parse(url).unwrap()).is_some();
        assert!(name("https://www.arte.tv/fr"));
        for own in ["http://192.168.1.20:8096", "http://nas", "http://localhost", "http://nas.local", "https://films.home.arpa", "https://moi.fr:8443", "https://moi:secret@moi.fr", "http://[fd00::1]"] {
            assert!(!name(own), "{own}");
        }
        for ip in ["192.168.1.2", "10.0.0.1", "127.0.0.1", "169.254.1.1", "100.100.1.1", "::1", "fd12::1", "fe80::1", "::ffff:192.168.1.2"] {
            assert!(!is_public_ip(&ip.parse().unwrap()), "{ip}");
        }
        for ip in ["8.8.8.8", "100.10.1.1", "2001:4860:4860::8888"] {
            assert!(is_public_ip(&ip.parse().unwrap()), "{ip}");
        }
    }

    #[test]
    fn only_a_picture_large_enough_is_shown() {
        let png = |width: u32| [b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".as_slice(), &width.to_be_bytes()].concat();
        assert!(is_large_picture(&png(180), 0));
        assert!(!is_large_picture(&png(32), 512), "its real size counts");
        assert!(is_large_picture(&[0xff, 0xd8, 0xff, 0xe0], 180));
        assert!(!is_large_picture(&[0xff, 0xd8, 0xff, 0xe0], 0));
        assert!(!is_large_picture(b"<!doctype html>", 180), "a page saying the icon does not exist");
        assert!(!is_large_picture(b"\x89PNG\r\n\x1a\n", 180));
    }

    /// Reads real sites: cargo test site_icon -- --ignored --nocapture
    #[test]
    #[ignore]
    fn real_sites_have_an_icon() {
        for site in ["https://www.arte.tv", "https://www.france.tv", "https://www.tf1.fr", "https://vimeo.com", "https://www.dailymotion.com", "https://mubi.com"] {
            println!("{site} : {:?}", find(site));
        }
    }
}
