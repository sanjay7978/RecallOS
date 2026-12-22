use std::{
    collections::{HashMap, HashSet},
    fs::OpenOptions,
    io::Read,
    path::Path,
};

use serde::{Deserialize, Serialize};
use url::{Host, Url};
use uuid::Uuid;

use super::ImportError;

const MAX_BYTES: usize = 5 * 1024 * 1024;
const MAX_VISITS: usize = 5_000;
const MAX_HOSTS: usize = 64;
const MAX_INTERVAL_MS: i64 = 7 * 24 * 60 * 60 * 1_000;
const MAX_TIMESTAMP_MS: i64 = 253_402_300_799_999;

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum Coverage {
    Complete,
    Partial,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Envelope {
    format: String,
    version: i64,
    scope: String,
    source_namespace: String,
    starts_at_ms: i64,
    ends_at_ms: i64,
    coverage: Coverage,
    allowed_hosts: Vec<String>,
    visits: Vec<Record>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Record {
    visit_key: String,
    visited_at_ms: i64,
    safe_url: String,
    title: Option<String>,
}

pub(super) struct Export {
    pub source_namespace: String,
    pub starts_at_ms: i64,
    pub ends_at_ms: i64,
    pub coverage: Coverage,
    pub allowed_hosts: Vec<String>,
    pub visits: Vec<Visit>,
    pub repeated_in_file: usize,
}

pub(super) struct Visit {
    pub visit_key: String,
    pub visited_at_ms: i64,
    pub safe_url: String,
    pub host: String,
    pub path: String,
    pub title: Option<String>,
}

pub(super) fn read_export(path: &Path) -> Result<Export, ImportError> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    let file = options.open(path).map_err(|_| ImportError::CannotRead)?;
    let metadata = file.metadata().map_err(|_| ImportError::CannotRead)?;
    if !metadata.is_file() {
        return Err(ImportError::CannotRead);
    }
    if metadata.len() > MAX_BYTES as u64 {
        return Err(ImportError::FileTooLarge);
    }
    parse_reader(file)
}

fn parse_reader(reader: impl Read) -> Result<Export, ImportError> {
    let mut bytes = Vec::new();
    reader
        .take(MAX_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| ImportError::CannotRead)?;
    if bytes.len() > MAX_BYTES {
        return Err(ImportError::FileTooLarge);
    }
    let envelope = serde_json::from_slice(&bytes).map_err(|_| ImportError::InvalidExport)?;
    validate(envelope)
}

fn validate(envelope: Envelope) -> Result<Export, ImportError> {
    let namespace = Uuid::parse_str(&envelope.source_namespace);
    if envelope.format != "recallos.chrome-history"
        || envelope.version != 1
        || envelope.scope != "regular-local"
        || !namespace.is_ok_and(|id| {
            id.get_version_num() == 4
                && id.get_variant() == uuid::Variant::RFC4122
                && id.to_string() == envelope.source_namespace
        })
        || envelope.starts_at_ms < 0
        || envelope.ends_at_ms > MAX_TIMESTAMP_MS
        || envelope.ends_at_ms <= envelope.starts_at_ms
        || envelope.ends_at_ms - envelope.starts_at_ms > MAX_INTERVAL_MS
        || !(1..=MAX_HOSTS).contains(&envelope.allowed_hosts.len())
        || !(1..=MAX_VISITS).contains(&envelope.visits.len())
    {
        return Err(ImportError::InvalidExport);
    }

    let mut hosts = HashSet::new();
    for host in &envelope.allowed_hosts {
        if !public_host_syntax(host) || !hosts.insert(host.as_str()) {
            return Err(ImportError::UnsafeRecord);
        }
    }

    let mut visits: Vec<Visit> = Vec::with_capacity(envelope.visits.len());
    let mut seen: HashMap<String, usize> = HashMap::new();
    let mut repeated_in_file = 0;
    for record in envelope.visits {
        let visit = validate_record(record, &hosts, envelope.starts_at_ms, envelope.ends_at_ms)?;
        if let Some(&index) = seen.get(&visit.visit_key) {
            let previous = &visits[index];
            if previous.visited_at_ms != visit.visited_at_ms || previous.safe_url != visit.safe_url
            {
                return Err(ImportError::ConflictingVisit);
            }
            repeated_in_file += 1;
        } else {
            seen.insert(visit.visit_key.clone(), visits.len());
            visits.push(visit);
        }
    }

    Ok(Export {
        source_namespace: envelope.source_namespace,
        starts_at_ms: envelope.starts_at_ms,
        ends_at_ms: envelope.ends_at_ms,
        coverage: envelope.coverage,
        allowed_hosts: envelope.allowed_hosts,
        visits,
        repeated_in_file,
    })
}

fn validate_record(
    record: Record,
    hosts: &HashSet<&str>,
    starts_at_ms: i64,
    ends_at_ms: i64,
) -> Result<Visit, ImportError> {
    if !(1..=20).contains(&record.visit_key.len())
        || !record.visit_key.bytes().all(|byte| byte.is_ascii_digit())
        || !(starts_at_ms..ends_at_ms).contains(&record.visited_at_ms)
    {
        return Err(ImportError::InvalidExport);
    }
    if record
        .title
        .as_deref()
        .is_some_and(|title| !safe_title(title))
    {
        return Err(ImportError::UnsafeRecord);
    }
    let url = validated_url(&record.safe_url)?;
    let host = url.host_str().ok_or(ImportError::UnsafeRecord)?;
    if !hosts.contains(host) {
        return Err(ImportError::UnsafeRecord);
    }
    Ok(Visit {
        visit_key: record.visit_key,
        visited_at_ms: record.visited_at_ms,
        safe_url: record.safe_url,
        host: host.to_owned(),
        path: url.path().to_owned(),
        title: record.title,
    })
}

pub(super) fn validated_url(raw: &str) -> Result<Url, ImportError> {
    if raw.len() > 1_024 {
        return Err(ImportError::UnsafeRecord);
    }
    let url = Url::parse(raw).map_err(|_| ImportError::UnsafeRecord)?;
    let Some(Host::Domain(host)) = url.host() else {
        return Err(ImportError::UnsafeRecord);
    };
    if url.scheme() != "https"
        || url.as_str() != raw
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || !public_host_syntax(host)
        || !safe_path(url.path())
    {
        return Err(ImportError::UnsafeRecord);
    }
    Ok(url)
}

fn public_host_syntax(host: &str) -> bool {
    let Some((_, suffix)) = host.rsplit_once('.') else {
        return false;
    };
    host.len() <= 253
        && (2..=24).contains(&suffix.len())
        && suffix.bytes().all(|byte| byte.is_ascii_lowercase())
        && !matches!(
            suffix,
            "arpa"
                | "corp"
                | "example"
                | "home"
                | "internal"
                | "invalid"
                | "lan"
                | "local"
                | "localhost"
                | "onion"
                | "test"
        )
        && host.split('.').all(|label| {
            (1..=63).contains(&label.len())
                && !label.starts_with('-')
                && !label.ends_with('-')
                && !label.starts_with("xn--")
                && !label.split('-').any(sensitive_word)
                && label
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
        })
}

fn safe_path(path: &str) -> bool {
    if path == "/" {
        return true;
    }
    let Some(path) = path.strip_prefix('/') else {
        return false;
    };
    let path = path.strip_suffix('/').unwrap_or(path);
    path.split('/').count() <= 12
        && path.split('/').all(|segment| {
            (1..=48).contains(&segment.len())
                && !segment.starts_with('.')
                && segment
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"-_.".contains(&byte))
                && segment.parse::<Uuid>().is_err()
                && !token_prefix(segment)
                && !segment.split(['-', '_', '.']).any(|word| {
                    word.is_empty()
                        || word.len() >= 24
                        || sensitive_word(word)
                        || token_prefix(word)
                        || (word.len() >= 12 && word.bytes().all(|byte| byte.is_ascii_hexdigit()))
                })
        })
}

fn sensitive_word(word: &str) -> bool {
    matches!(
        word.to_ascii_lowercase().as_str(),
        "account"
            | "accounts"
            | "admin"
            | "auth"
            | "authorize"
            | "billing"
            | "callback"
            | "checkout"
            | "credentials"
            | "dashboard"
            | "inbox"
            | "internal"
            | "local"
            | "localhost"
            | "login"
            | "logout"
            | "mail"
            | "oauth"
            | "oauth2"
            | "password"
            | "private"
            | "profile"
            | "register"
            | "reset"
            | "secret"
            | "session"
            | "settings"
            | "signin"
            | "signup"
            | "sso"
            | "token"
            | "tokens"
            | "vpn"
            | "webmail"
    )
}

fn token_prefix(value: &str) -> bool {
    [
        "ghp_",
        "gho_",
        "github_pat_",
        "xoxb-",
        "xoxp-",
        "sk-",
        "akia",
        "eyj",
    ]
    .iter()
    .any(|prefix| value.to_ascii_lowercase().starts_with(prefix))
}

fn safe_title(title: &str) -> bool {
    let lowercase = title.to_ascii_lowercase();
    !title.is_empty()
        && title.len() <= 512
        && title.trim() == title
        && !title.contains(['<', '>', '@'])
        && !title.chars().any(|character| {
            character.is_control()
                || matches!(character, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}')
        })
        && !["bearer ", "authorization:", "password", "access token", "api key", "api_key", "private key", "://"]
            .iter()
            .any(|marker| lowercase.contains(marker))
        && !title.split_whitespace().any(|word| token_prefix(word.trim_matches(|ch: char| !ch.is_ascii_alphanumeric())))
}
