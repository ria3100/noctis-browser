// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! HTTPS-only mode: which `http` URLs are opened over `https` instead.

use std::net::IpAddr;

use url::{Host, Url};

/// Suffixes of names that only resolve locally or are reserved for testing.
const LOCAL_SUFFIXES: &[&str] = &[
    ".localhost",
    ".local",
    ".test",
    ".internal",
    ".lan",
    ".home.arpa",
    ".example",
    ".invalid",
];

/// The `https` URL to open instead of `url`, or `None` when `url` is not `http` or its host is
/// left alone (see `is_exempt`).
#[must_use]
pub fn upgrade(url: &Url) -> Option<Url> {
    if url.scheme() != "http" || is_exempt(&url.host()?) {
        return None;
    }
    let mut upgraded = url.clone();
    if upgraded.port() == Some(80) {
        upgraded.set_port(None).ok()?;
    }
    upgraded.set_scheme("https").ok()?;
    Some(upgraded)
}

/// Hosts that stay on `http`: localhost, private and link-local addresses, names without a dot
/// (intranet hosts) and local or test-only domains such as `.local` and `.test`.
#[must_use]
pub fn is_exempt(host: &Host<&str>) -> bool {
    match host {
        Host::Ipv4(ip) => is_local_ip(IpAddr::V4(*ip)),
        Host::Ipv6(ip) => is_local_ip(IpAddr::V6(*ip)),
        Host::Domain(name) => {
            let name = name.trim_end_matches('.').to_ascii_lowercase();
            name == "localhost"
                || !name.contains('.')
                || LOCAL_SUFFIXES.iter().any(|suffix| name.ends_with(suffix))
        }
    }
}

fn is_local_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => {
            ip.is_loopback()
                || ip.is_private()
                || ip.is_link_local()
                || ip.is_unspecified()
                // Shared address space (carrier-grade NAT), 100.64.0.0/10.
                || (ip.octets()[0] == 100 && (ip.octets()[1] & 0xC0) == 64)
        }
        IpAddr::V6(ip) => {
            let first = ip.segments()[0];
            ip.is_loopback()
                || ip.is_unspecified()
                // Unique local (fc00::/7) and link-local (fe80::/10).
                || (first & 0xFE00) == 0xFC00
                || (first & 0xFFC0) == 0xFE80
                || ip.to_ipv4_mapped().is_some_and(|v4| is_local_ip(IpAddr::V4(v4)))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::upgrade;
    use url::Url;

    fn upgraded(input: &str) -> Option<String> {
        upgrade(&Url::parse(input).unwrap()).map(|u| u.to_string())
    }

    #[test]
    fn upgrades_public_http_urls() {
        assert_eq!(
            upgraded("http://example.com/a?b#c").as_deref(),
            Some("https://example.com/a?b#c")
        );
        assert_eq!(
            upgraded("http://example.com:80/").as_deref(),
            Some("https://example.com/")
        );
        assert_eq!(
            upgraded("http://example.com:8080/").as_deref(),
            Some("https://example.com:8080/")
        );
        assert_eq!(
            upgraded("http://8.8.8.8/").as_deref(),
            Some("https://8.8.8.8/")
        );
    }

    #[test]
    fn leaves_other_urls_alone() {
        for url in [
            "https://example.com/",
            "file:///tmp/a.html",
            "http://localhost:3000/",
            "http://app.localhost/",
            "http://127.0.0.1:8000/",
            "http://192.168.1.10/",
            "http://10.0.0.1/",
            "http://172.20.0.5/",
            "http://169.254.1.1/",
            "http://100.100.1.1/",
            "http://[::1]/",
            "http://[fd00::1]/",
            "http://[fe80::1]/",
            "http://printer.local/",
            "http://site.test/",
            "http://nas/",
            "http://router.home.arpa/",
        ] {
            assert_eq!(upgraded(url), None, "{url}");
        }
    }
}
