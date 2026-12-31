/// Schema resolver: maps document URIs to schemas, fetches remote/local schemas,
/// resolves relative URIs and `$ref`, and caches results in memory (LRU/FIFO)
/// and on disk (TTL + ETag).
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use globset::{Glob, GlobMatcher};
use serde::{Deserialize, Serialize};
use tracing::{debug, warn};

use super::types::JsonSchema;
use crate::document::Document;
use crate::tree::{self, kinds};

/// A configured association between file patterns and a schema.
#[derive(Debug, Clone)]
pub struct SchemaAssociation {
    pub file_match: Vec<String>,
    pub uri: String,
    pub schema: Option<Arc<JsonSchema>>,
}

const MAX_SCHEMA_CACHE: usize = 32;
const DISK_CACHE_TTL_SECS: u64 = 24 * 60 * 60; // 24 hours

/// Manages schema associations, fetching, and caching.
pub struct SchemaStore {
    associations: Vec<(Vec<GlobMatcher>, String, Option<Arc<JsonSchema>>)>,
    cache: HashMap<String, Arc<JsonSchema>>,
    cache_order: VecDeque<String>,
    http: Option<ureq::Agent>,
}

impl SchemaStore {
    pub fn new() -> Self {
        SchemaStore {
            associations: Vec::new(),
            cache: HashMap::new(),
            cache_order: VecDeque::new(),
            http: None,
        }
    }

    /// Get or lazily create the HTTP agent (cheap clone via Arc internals).
    pub fn http_agent(&mut self) -> ureq::Agent {
        self.http
            .get_or_insert_with(|| {
                // ureq defaults to Rustls; only the native-tls feature is enabled, so
                // select it explicitly or HTTPS requests panic. Native TLS uses the
                // system certificate store.
                let tls = ureq::tls::TlsConfig::builder()
                    .provider(ureq::tls::TlsProvider::NativeTls)
                    .root_certs(ureq::tls::RootCerts::PlatformVerifier)
                    .build();
                ureq::Agent::config_builder()
                    .timeout_global(Some(std::time::Duration::from_secs(10)))
                    .tls_config(tls)
                    .build()
                    .new_agent()
            })
            .clone()
    }

    pub fn set_associations(&mut self, assocs: Vec<SchemaAssociation>) {
        self.associations.clear();
        for assoc in assocs {
            let matchers: Vec<GlobMatcher> = assoc
                .file_match
                .iter()
                .filter_map(|pat| {
                    Glob::new(pat)
                        .map(|g| g.compile_matcher())
                        .map_err(|e| warn!("invalid glob pattern '{}': {}", pat, e))
                        .ok()
                })
                .collect();
            self.associations.push((matchers, assoc.uri, assoc.schema));
        }
    }

    pub fn reset_schema(&mut self, uri: &str) {
        self.cache.remove(uri);
        self.cache_order.retain(|u| u != uri);
    }

    pub fn clear_cache(&mut self) {
        self.cache.clear();
        self.cache_order.clear();
    }

    /// Determine the schema URI for a document (sync, no fetching).
    pub fn schema_for_document(
        &self,
        doc_uri: &str,
        inline_schema_uri: Option<&str>,
    ) -> SchemaLookup {
        // 1. Check for $schema property (resolving relative paths against doc_uri).
        if let Some(schema_uri) = inline_schema_uri {
            let resolved = resolve_relative_uri(doc_uri, schema_uri);
            if let Some(cached) = self.cache.get(&resolved) {
                return SchemaLookup::Resolved(cached.clone());
            }
            return SchemaLookup::NeedsFetch(resolved);
        }

        // 2. Check file-pattern associations.
        if let Some((uri, inline)) = self.match_association(doc_uri) {
            if let Some(schema) = inline {
                return SchemaLookup::Resolved(schema);
            }
            let resolved = resolve_relative_uri(doc_uri, &uri);
            if let Some(cached) = self.cache.get(&resolved) {
                return SchemaLookup::Resolved(cached.clone());
            }
            return SchemaLookup::NeedsFetch(resolved);
        }

        SchemaLookup::None
    }

    /// Insert into the bounded in-memory cache, evicting only the oldest entry
    /// when capacity is reached instead of clearing the entire cache.
    pub fn insert_cache(&mut self, uri: String, schema: Arc<JsonSchema>) {
        if self.cache.contains_key(&uri) {
            self.cache_order.retain(|u| u != &uri);
        } else if self.cache.len() >= MAX_SCHEMA_CACHE {
            while self.cache.len() >= MAX_SCHEMA_CACHE {
                if let Some(oldest) = self.cache_order.pop_front() {
                    self.cache.remove(&oldest);
                } else {
                    break;
                }
            }
        }
        self.cache_order.push_back(uri.clone());
        self.cache.insert(uri, schema);
    }

    fn match_association(&self, doc_uri: &str) -> Option<(String, Option<Arc<JsonSchema>>)> {
        for (matchers, uri, inline) in &self.associations {
            for matcher in matchers {
                if matcher.is_match(doc_uri) {
                    return Some((uri.clone(), inline.clone()));
                }
            }
        }
        None
    }

    /// Resolve a `$ref` within a schema.
    pub fn resolve_ref(
        &self,
        reference: &str,
        current_schema: &Arc<JsonSchema>,
        base_uri: &str,
    ) -> RefLookup {
        let (external, fragment) = match reference.find('#') {
            Some(idx) => (&reference[..idx], &reference[idx + 1..]),
            None => (reference, ""),
        };

        if external.is_empty() {
            let schema = current_schema.clone();
            if fragment.is_empty() || fragment == "/" {
                return RefLookup::Resolved(Some(schema));
            }
            return RefLookup::Resolved(resolve_pointer(&schema, fragment));
        }

        let resolved_uri = resolve_relative_uri(base_uri, external);
        if let Some(cached) = self.cache.get(&resolved_uri) {
            let schema = cached.clone();
            if fragment.is_empty() || fragment == "/" {
                return RefLookup::Resolved(Some(schema));
            }
            return RefLookup::Resolved(resolve_pointer(&schema, fragment));
        }

        RefLookup::NeedsFetch {
            uri: resolved_uri,
            fragment: fragment.to_string(),
        }
    }
}

/// Result of a synchronous schema lookup.
pub enum SchemaLookup {
    Resolved(Arc<JsonSchema>),
    NeedsFetch(String),
    None,
}

/// Result of a synchronous $ref resolution.
pub enum RefLookup {
    Resolved(Option<Arc<JsonSchema>>),
    NeedsFetch { uri: String, fragment: String },
}

impl Default for SchemaStore {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// Disk cache for remote schemas (TTL + ETag + offline fallback)
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize, Deserialize)]
struct DiskCacheMeta {
    uri: String,
    fetched_at: u64,
    etag: Option<String>,
}

fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Stable 64-bit FNV-1a hash for deterministic cache filenames without extra crates.
fn fnv1a_hex(input: &str) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in input.as_bytes() {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{hash:016x}")
}

fn default_disk_cache_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        if let Ok(local_app_data) = std::env::var("LOCALAPPDATA")
            && !local_app_data.is_empty()
        {
            return Some(PathBuf::from(local_app_data).join("winc-json-lsp").join("schemas"));
        }
    }
    #[cfg(not(windows))]
    {
        if let Ok(xdg) = std::env::var("XDG_CACHE_HOME")
            && !xdg.is_empty()
        {
            return Some(PathBuf::from(xdg).join("winc-json-lsp").join("schemas"));
        }
        if let Ok(home) = std::env::var("HOME")
            && !home.is_empty()
        {
            return Some(
                PathBuf::from(home)
                    .join(".cache")
                    .join("winc-json-lsp")
                    .join("schemas"),
            );
        }
    }
    Some(std::env::temp_dir().join("winc-json-lsp").join("schemas"))
}

fn cache_paths(cache_dir: &Path, uri: &str) -> (PathBuf, PathBuf) {
    let key = fnv1a_hex(uri);
    (
        cache_dir.join(format!("{key}.json")),
        cache_dir.join(format!("{key}.meta.json")),
    )
}

fn read_disk_cache(cache_dir: &Path, uri: &str) -> Option<(serde_json::Value, DiskCacheMeta)> {
    let (data_path, meta_path) = cache_paths(cache_dir, uri);
    let meta_str = std::fs::read_to_string(&meta_path).ok()?;
    let meta: DiskCacheMeta = serde_json::from_str(&meta_str).ok()?;
    if meta.uri != uri {
        return None;
    }
    let data_str = std::fs::read_to_string(&data_path).ok()?;
    let val: serde_json::Value = serde_json::from_str(&data_str).ok()?;
    Some((val, meta))
}

fn write_disk_cache(
    cache_dir: &Path,
    uri: &str,
    val: &serde_json::Value,
    etag: Option<String>,
) {
    if std::fs::create_dir_all(cache_dir).is_err() {
        return;
    }
    let (data_path, meta_path) = cache_paths(cache_dir, uri);
    if let Ok(data) = serde_json::to_string(val) {
        let _ = std::fs::write(&data_path, data);
    }
    let meta = DiskCacheMeta {
        uri: uri.to_string(),
        fetched_at: now_unix_secs(),
        etag,
    };
    if let Ok(meta_json) = serde_json::to_string(&meta) {
        let _ = std::fs::write(&meta_path, meta_json);
    }
}

fn refresh_disk_cache_timestamp(cache_dir: &Path, meta: &DiskCacheMeta) {
    let (_, meta_path) = cache_paths(cache_dir, &meta.uri);
    let updated = DiskCacheMeta {
        uri: meta.uri.clone(),
        fetched_at: now_unix_secs(),
        etag: meta.etag.clone(),
    };
    if let Ok(meta_json) = serde_json::to_string(&updated) {
        let _ = std::fs::write(&meta_path, meta_json);
    }
}

// ---------------------------------------------------------------------------
// Cross-platform file:// URI conversion
// ---------------------------------------------------------------------------

/// Convert a `file://` URI to a local filesystem `PathBuf`, handling
/// percent-encoded characters (spaces, UTF-8) and Windows drive paths.
pub fn file_uri_to_path(uri: &str) -> Option<PathBuf> {
    file_uri_to_path_for_os(uri, cfg!(windows))
}

fn file_uri_to_path_for_os(uri: &str, is_windows: bool) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file://")?;
    // Strip optional query or fragment.
    let without_frag = rest.split('#').next().unwrap_or(rest);
    let without_query = without_frag.split('?').next().unwrap_or(without_frag);

    // Split authority and path:
    // - `file:///path` -> authority = "", path = "/path"
    // - `file://localhost/path` -> authority = "localhost", path = "/path"
    // - `file://server/share/path` -> authority = "server", path = "/share/path"
    let (authority, raw_path) = if without_query.starts_with('/') {
        ("", without_query)
    } else if let Some(slash) = without_query.find('/') {
        (&without_query[..slash], &without_query[slash..])
    } else {
        return None;
    };

    let decoded = percent_encoding::percent_decode_str(raw_path)
        .decode_utf8()
        .ok()?;

    if is_windows {
        if !authority.is_empty() && !authority.eq_ignore_ascii_case("localhost") {
            let unc_tail = decoded.replace('/', "\\");
            return Some(PathBuf::from(format!("\\\\{authority}{unc_tail}")));
        }
        // Strip leading '/' before Windows drive letter (e.g. `/C:/foo` -> `C:/foo`).
        let bytes = decoded.as_bytes();
        let trimmed = if bytes.len() >= 3
            && bytes[0] == b'/'
            && bytes[1].is_ascii_alphabetic()
            && bytes[2] == b':'
        {
            &decoded[1..]
        } else {
            &decoded
        };
        Some(PathBuf::from(trimmed.replace('/', "\\")))
    } else {
        if !authority.is_empty() && !authority.eq_ignore_ascii_case("localhost") {
            return Some(PathBuf::from(format!("//{authority}{decoded}")));
        }
        Some(PathBuf::from(decoded.as_ref()))
    }
}

/// Fetch a schema from HTTP (with disk cache) or local `file://` URI (blocking).
pub fn fetch_schema(agent: &ureq::Agent, uri: &str) -> Option<serde_json::Value> {
    if uri.starts_with("http://") || uri.starts_with("https://") {
        let cache_dir = default_disk_cache_dir();
        let cached = cache_dir
            .as_deref()
            .and_then(|dir| read_disk_cache(dir, uri));

        if let Some((ref val, ref meta)) = cached {
            if now_unix_secs().saturating_sub(meta.fetched_at) < DISK_CACHE_TTL_SECS {
                debug!("schema disk cache hit: {}", uri);
                return Some(val.clone());
            }
        }

        let mut req = agent.get(uri);
        if let Some((_, ref meta)) = cached
            && let Some(ref etag) = meta.etag
        {
            req = req.header("If-None-Match", etag);
        }

        match req.call() {
            Ok(resp) => {
                if resp.status() == 304
                    && let Some((val, meta)) = cached
                {
                    if let Some(ref dir) = cache_dir {
                        refresh_disk_cache_timestamp(dir, &meta);
                    }
                    return Some(val);
                }
                let etag = resp
                    .headers()
                    .get("etag")
                    .and_then(|v| v.to_str().ok())
                    .map(String::from);
                match resp.into_body().read_json() {
                    Ok(val) => {
                        if let Some(ref dir) = cache_dir {
                            write_disk_cache(dir, uri, &val, etag);
                        }
                        Some(val)
                    }
                    Err(e) => {
                        warn!("failed to parse schema from {}: {}", uri, e);
                        cached.map(|(val, _)| val)
                    }
                }
            }
            Err(e) => {
                warn!("failed to fetch schema {}: {}", uri, e);
                // Offline / network error fallback: return stale disk cache if available.
                cached.map(|(val, _)| val)
            }
        }
    } else if uri.starts_with("file://") {
        let path = match file_uri_to_path(uri) {
            Some(p) => p,
            None => {
                warn!("invalid file:// schema URI: {}", uri);
                return None;
            }
        };
        match std::fs::read_to_string(&path) {
            Ok(content) => serde_json::from_str(&content).ok(),
            Err(e) => {
                warn!("failed to read schema file {}: {}", path.display(), e);
                None
            }
        }
    } else {
        debug!("unsupported schema URI scheme: {}", uri);
        None
    }
}

/// Extract `$schema` property from the root object.
pub fn extract_schema_property(doc: &Document) -> Option<String> {
    let root = tree::root_value(&doc.tree)?;
    if root.kind() != kinds::OBJECT {
        return None;
    }
    let mut cursor = root.walk();
    for pair in tree::object_pairs(root, &mut cursor) {
        let key = match tree::pair_key(pair, doc.source()) {
            Some(k) => k,
            None => continue, // skip pairs with unparseable keys (e.g. mid-edit)
        };
        if key == "$schema" {
            let val = tree::pair_value(pair)?;
            if val.kind() == kinds::STRING {
                return tree::string_value(val, doc.source());
            }
        }
    }
    None
}

/// Resolve a JSON Pointer fragment within a compiled schema.
fn resolve_pointer(schema: &Arc<JsonSchema>, pointer: &str) -> Option<Arc<JsonSchema>> {
    let path = pointer.strip_prefix('/').unwrap_or(pointer);
    let segments: Vec<&str> = path.split('/').collect();

    let mut current = schema.clone();
    for segment in &segments {
        let decoded = percent_encoding::percent_decode_str(segment)
            .decode_utf8()
            .ok()?;
        let key = decoded.replace("~1", "/").replace("~0", "~");

        if let Some(found) = current.definitions.get(&*key) {
            current = found.clone();
        } else if let Some(found) = current.defs.get(&*key) {
            current = found.clone();
        } else if let Some(found) = current.properties.get(&*key) {
            current = found.clone();
        } else {
            return None;
        }
    }

    Some(current)
}

/// Resolve a potentially relative URI against a base URI (e.g. `doc_uri`),
/// normalizing `.` and `..` path segments.
pub fn resolve_relative_uri(base: &str, relative: &str) -> String {
    if relative.contains("://") {
        return relative.to_string();
    }

    // Split `scheme://authority` prefix from path portion of `base`.
    let Some(scheme_end) = base.find("://") else {
        return if let Some(base_dir) = base.rfind('/') {
            format!("{}/{}", &base[..base_dir], relative)
        } else {
            relative.to_string()
        };
    };

    let after_scheme = &base[scheme_end + 3..];
    let path_start = after_scheme
        .find('/')
        .map(|i| scheme_end + 3 + i)
        .unwrap_or(base.len());
    let origin = &base[..path_start];
    let base_path = &base[path_start..];

    let combined = if relative.starts_with('/') {
        relative.to_string()
    } else if let Some(last_slash) = base_path.rfind('/') {
        format!("{}/{}", &base_path[..last_slash], relative)
    } else {
        format!("/{relative}")
    };

    // Normalize `.` and `..` segments.
    let mut stack: Vec<&str> = Vec::new();
    for seg in combined.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                // Preserve Windows drive segment like `C:` at index 0.
                if stack.len() > 1
                    || (stack.len() == 1
                        && !(stack[0].len() == 2 && stack[0].as_bytes()[1] == b':'))
                {
                    stack.pop();
                }
            }
            other => stack.push(other),
        }
    }

    format!("{origin}/{}", stack.join("/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_uri_posix_and_encoded() {
        let p = file_uri_to_path_for_os("file:///home/user/my%20dir/%E6%B5%8B%E8%AF%95.json", false)
            .unwrap();
        assert_eq!(p, PathBuf::from("/home/user/my dir/测试.json"));
    }

    #[test]
    fn file_uri_windows_drive_and_encoded() {
        let p = file_uri_to_path_for_os(
            "file:///C:/Users/alice/My%20Project/%E9%85%8D%E7%BD%AE/schema.json",
            true,
        )
        .unwrap();
        assert_eq!(
            p,
            PathBuf::from(r"C:\Users\alice\My Project\配置\schema.json")
        );

        let p2 = file_uri_to_path_for_os("file:///D%3A/work/schema.json", true).unwrap();
        assert_eq!(p2, PathBuf::from(r"D:\work\schema.json"));
    }

    #[test]
    fn file_uri_windows_unc() {
        let p = file_uri_to_path_for_os("file://server/share/schemas/app.json", true).unwrap();
        assert_eq!(p, PathBuf::from(r"\\server\share\schemas\app.json"));
    }

    #[test]
    fn resolve_relative_schema_paths() {
        assert_eq!(
            resolve_relative_uri("file:///repo/sub/config.json", "./schema.json"),
            "file:///repo/sub/schema.json"
        );
        assert_eq!(
            resolve_relative_uri("file:///repo/sub/config.json", "../schemas/app.schema.json"),
            "file:///repo/schemas/app.schema.json"
        );
        assert_eq!(
            resolve_relative_uri("file:///C:/repo/sub/config.json", "../schema.json"),
            "file:///C:/repo/schema.json"
        );
        assert_eq!(
            resolve_relative_uri(
                "file:///repo/config.json",
                "https://json.schemastore.org/package.json"
            ),
            "https://json.schemastore.org/package.json"
        );
    }

    #[test]
    fn schema_for_document_resolves_relative_inline_schema() {
        let mut store = SchemaStore::new();
        let doc_uri = "file:///workspace/app/config.json";
        let resolved = "file:///workspace/schemas/config.schema.json";

        match store.schema_for_document(doc_uri, Some("../schemas/config.schema.json")) {
            SchemaLookup::NeedsFetch(uri) => assert_eq!(uri, resolved),
            _ => panic!("expected NeedsFetch with resolved relative URI"),
        }

        let schema = JsonSchema::from_value(&serde_json::json!({"type": "object"}));
        store.insert_cache(resolved.to_string(), schema);

        assert!(matches!(
            store.schema_for_document(doc_uri, Some("../schemas/config.schema.json")),
            SchemaLookup::Resolved(_)
        ));
    }

    #[test]
    fn cache_evicts_oldest_only() {
        let mut store = SchemaStore::new();
        let schema = JsonSchema::from_value(&serde_json::json!({"type": "object"}));

        for i in 0..MAX_SCHEMA_CACHE {
            store.insert_cache(format!("https://example.com/s{i}.json"), schema.clone());
        }
        assert_eq!(store.cache.len(), MAX_SCHEMA_CACHE);

        // Inserting one more should evict only s0, preserving s1..s31.
        store.insert_cache("https://example.com/s_new.json".into(), schema);
        assert_eq!(store.cache.len(), MAX_SCHEMA_CACHE);
        assert!(!store.cache.contains_key("https://example.com/s0.json"));
        assert!(store.cache.contains_key("https://example.com/s1.json"));
        assert!(store.cache.contains_key("https://example.com/s_new.json"));
    }

    #[test]
    fn disk_cache_roundtrip() {
        let dir = std::env::temp_dir().join(format!(
            "winc-json-lsp-test-cache-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);

        let uri = "https://example.com/test-schema.json";
        let payload = serde_json::json!({"type": "object", "properties": {"a": {"type": "number"}}});
        write_disk_cache(&dir, uri, &payload, Some("\"etag-123\"".into()));

        let (loaded, meta) = read_disk_cache(&dir, uri).expect("disk cache should hit");
        assert_eq!(loaded, payload);
        assert_eq!(meta.etag.as_deref(), Some("\"etag-123\""));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
