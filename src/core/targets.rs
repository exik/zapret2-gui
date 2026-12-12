use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TargetKind {
    Http(String),
    Ping(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub index: usize,
    pub key: String,
    pub kind: TargetKind,
}

impl Target {
    /// Host used for the ICMP ping check: either the `PING:` value or the
    /// hostname extracted from an `http(s)://` URL (same as zapret.ps1).
    pub fn ping_host(&self) -> &str {
        match &self.kind {
            TargetKind::Ping(host) => host,
            TargetKind::Http(url) => url_host(url),
        }
    }
}

/// Extracts `host` from `scheme://host[:port][/path...]`.
fn url_host(url: &str) -> &str {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .unwrap_or(url);
    let authority = rest.split(['/', '?', '#']).next().unwrap_or(rest);
    let authority = authority.rsplit_once('@').map_or(authority, |(_, host)| host);
    authority
        .rsplit_once(':')
        .filter(|(host, port)| !host.is_empty() && port.chars().all(|c| c.is_ascii_digit()))
        .map_or(authority, |(host, _)| host)
}

/// Parses `utils/targets.txt` in the same format used by zapret.ps1.
pub fn load(path: &Path) -> Vec<Target> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };

    let mut targets = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let value = value.trim().trim_matches('"').trim();
        if key.is_empty() || value.is_empty() {
            continue;
        }

        let kind = if let Some(host) = value.strip_prefix("PING:") {
            TargetKind::Ping(host.trim().to_string())
        } else if value.starts_with("http://") || value.starts_with("https://") {
            TargetKind::Http(value.to_string())
        } else {
            continue;
        };

        targets.push(Target {
            index: targets.len(),
            key: key.to_string(),
            kind,
        });
    }
    targets
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn parses_targets_file() {
        let mut file = tempfile::NamedTempFile::new().unwrap();
        writeln!(
            file,
            "# comment\nDiscord = \"https://discord.com\"\nDNS = \"PING:1.1.1.1\"\n"
        )
        .unwrap();
        let targets = load(file.path());
        assert_eq!(targets.len(), 2);
        assert_eq!(
            targets[0].kind,
            TargetKind::Http("https://discord.com".into())
        );
        assert_eq!(targets[1].kind, TargetKind::Ping("1.1.1.1".into()));
        assert_eq!(targets[0].ping_host(), "discord.com");
        assert_eq!(targets[1].ping_host(), "1.1.1.1");
    }

    #[test]
    fn extracts_ping_host_from_urls() {
        assert_eq!(url_host("https://discord.com"), "discord.com");
        assert_eq!(url_host("https://www.youtube.com/watch?v=1"), "www.youtube.com");
        assert_eq!(url_host("http://example.com:8080/path"), "example.com");
        assert_eq!(url_host("https://example.com?q=1"), "example.com");
    }
}
