//! Import and export of custom resolvers and favourites.
//!
//! The file is JSON so it can be edited by hand and copied between machines. Import validates
//! every entry and merges instead of replacing, so a bad file cannot wipe the current list.

use serde::{Deserialize, Serialize};

use crate::config::{CustomResolver, Settings};
use crate::providers;
use crate::servers::Protocol;

const FORMAT: &str = "dnsrace-resolvers";
const VERSION: u32 = 1;

#[derive(Serialize, Deserialize)]
struct ExportFile {
    format: String,
    version: u32,
    resolvers: Vec<CustomResolver>,
    favourites: Vec<String>,
}

/// What one import changed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ImportSummary {
    pub added_resolvers: usize,
    pub added_favourites: usize,
    /// Entries that were already present or failed validation.
    pub skipped: usize,
}

pub fn export(settings: &Settings) -> Result<String, String> {
    let file = ExportFile {
        format: FORMAT.to_owned(),
        version: VERSION,
        resolvers: settings.custom.clone(),
        favourites: settings.favorites.iter().cloned().collect(),
    };
    serde_json::to_string_pretty(&file).map_err(|error| error.to_string())
}

pub fn import(text: &str, settings: &mut Settings) -> Result<ImportSummary, String> {
    let file: ExportFile =
        serde_json::from_str(text).map_err(|error| format!("invalid resolver file: {error}"))?;
    if file.format != FORMAT {
        return Err("not a dnsrace resolver export".to_owned());
    }
    if file.version != VERSION {
        return Err(format!(
            "unsupported resolver export version {} (expected {VERSION})",
            file.version
        ));
    }
    let mut summary = ImportSummary::default();
    for resolver in file.resolvers {
        if !valid(&resolver) || settings.custom.iter().any(|old| same(old, &resolver)) {
            summary.skipped += 1;
            continue;
        }
        settings.custom.push(resolver);
        summary.added_resolvers += 1;
    }
    for id in file.favourites {
        if id.trim().is_empty() || !settings.favorites.insert(id) {
            summary.skipped += 1;
        } else {
            summary.added_favourites += 1;
        }
    }
    Ok(summary)
}

fn same(left: &CustomResolver, right: &CustomResolver) -> bool {
    left.name == right.name
        && left.protocol == right.protocol
        && left.endpoint == right.endpoint
        && left.address == right.address
}

fn valid(resolver: &CustomResolver) -> bool {
    if resolver.name.trim().is_empty() {
        return false;
    }
    match resolver.protocol {
        Protocol::Udp | Protocol::Tcp => {
            providers::custom_plain(&resolver.name, &resolver.endpoint).is_ok()
        }
        Protocol::Dot => providers::custom_dot(
            &resolver.name,
            &resolver.endpoint,
            resolver.address.as_deref(),
        )
        .is_ok(),
        Protocol::Doh => providers::custom_doh(&resolver.name, &resolver.endpoint).is_ok(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Settings;

    fn resolver(name: &str, endpoint: &str) -> CustomResolver {
        CustomResolver {
            name: name.into(),
            protocol: Protocol::Doh,
            endpoint: endpoint.into(),
            address: None,
        }
    }

    #[test]
    fn export_import_round_trip_merges_without_duplicates() {
        let mut source = Settings {
            custom: vec![resolver("Mine", "https://dns.example/dns-query")],
            ..Settings::default()
        };
        source.favorites.insert("cloudflare".into());
        let text = export(&source).unwrap();

        let mut target = Settings::default();
        let summary = import(&text, &mut target).unwrap();
        assert_eq!(summary.added_resolvers, 1);
        assert_eq!(summary.added_favourites, 1);
        assert_eq!(target.custom.len(), 1);

        let again = import(&text, &mut target).unwrap();
        assert_eq!(again.added_resolvers, 0);
        assert_eq!(again.skipped, 2);
        assert_eq!(target.custom.len(), 1);
    }

    #[test]
    fn invalid_entries_are_rejected() {
        let text = format!(
            r#"{{"format":"{FORMAT}","version":1,"resolvers":[
                {{"name":"","protocol":"Doh","endpoint":"https://x"}},
                {{"name":"bad","protocol":"Udp","endpoint":"not-an-ip"}},
                {{"name":"ok","protocol":"Doh","endpoint":"https://dns.example/q"}}
            ],"favourites":[]}}"#
        );
        let mut settings = Settings::default();
        let summary = import(&text, &mut settings).unwrap();
        assert_eq!(summary.added_resolvers, 1);
        assert_eq!(summary.skipped, 2);
    }

    #[test]
    fn a_foreign_file_is_refused() {
        let mut settings = Settings::default();
        assert!(import("{\"format\":\"other\"}", &mut settings).is_err());
    }

    #[test]
    fn import_accepts_plain_address_with_port() {
        let text = format!(
            r#"{{"format":"{FORMAT}","version":1,"resolvers":[
                {{"name":"Mine","protocol":"Udp","endpoint":"1.2.3.4:5353"}}
            ],"favourites":[]}}"#
        );
        let mut settings = Settings::default();
        let summary = import(&text, &mut settings).unwrap();
        assert_eq!(summary.added_resolvers, 1);
        assert_eq!(summary.skipped, 0);
        assert_eq!(settings.custom[0].endpoint, "1.2.3.4:5353");
    }

    #[test]
    fn import_validates_endpoints_like_the_editor() {
        let text = format!(
            r#"{{"format":"{FORMAT}","version":1,"resolvers":[
                {{"name":"Loopback","protocol":"Udp","endpoint":"127.0.0.1"}},
                {{"name":"Empty DoT","protocol":"Dot","endpoint":""}},
                {{"name":"Private DoT","protocol":"Dot","endpoint":"dns.example.com","address":"127.0.0.1"}},
                {{"name":"Short DoH","protocol":"Doh","endpoint":"https://"}},
                {{"name":"Bare DoH","protocol":"Doh","endpoint":"dns.example.com"}},
                {{"name":"Good DoT","protocol":"Dot","endpoint":"dns.example.com","address":"1.2.3.4"}},
                {{"name":"Good DoH","protocol":"Doh","endpoint":"https://dns.example/dns-query"}}
            ],"favourites":[]}}"#
        );
        let mut settings = Settings::default();
        let summary = import(&text, &mut settings).unwrap();
        assert_eq!(summary.added_resolvers, 2);
        assert_eq!(summary.skipped, 5);
        assert_eq!(
            settings
                .custom
                .iter()
                .map(|resolver| resolver.name.as_str())
                .collect::<Vec<_>>(),
            vec!["Good DoT", "Good DoH"]
        );
    }

    #[test]
    fn unsupported_export_version_is_refused() {
        let text = format!(
            r#"{{"format":"{FORMAT}","version":2,"resolvers":[
                {{"name":"Mine","protocol":"Doh","endpoint":"https://dns.example/dns-query"}}
            ],"favourites":[]}}"#
        );
        let mut settings = Settings::default();
        let error = import(&text, &mut settings).unwrap_err();
        assert!(error.contains("version"), "{error}");
        assert!(settings.custom.is_empty());
    }
}
