//! Data artifact packages of the suite (contracts/nu9ve-artifact-v1.md).
//!
//! A package is a folder with `artifact.json` and the files it lists: the exact data that was drawn, a PNG
//! poster (and maybe an SVG), the recipe, the lineage, the privacy class and, optionally, an animation as PNG
//! frames or as declared tracks. [`manifest_problem`] applies the manifest rules; [`open_package`] opens a
//! folder as a read-only consumer: manifest, privacy, then the size, SHA-256 and PNG size of every file.
//!
//! Since the minor version of 2026-11-24 the render may carry one PDF, and `documents` lists Markdown and DOCX
//! with the images they cite; the consumer checks each of those starts like its type ([`content_ok`]).
//!
//! Problems are stable codes, the same that `scripts/artifact-examples.py` (the reference) returns for the
//! examples in data/artifact-examples-v1.json; tests/examples.rs checks both agree. Nothing here writes.

use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

pub const CONTRACT: &str = "nu9ve-artifact/1";
pub const MANIFEST: &str = "artifact.json";
pub const MAX_MANIFEST_BYTES: u64 = 1024 * 1024;
pub const PNG: &str = "image/png";
pub const SVG: &str = "image/svg+xml";
pub const PDF: &str = "application/pdf";
pub const JPEG: &str = "image/jpeg";
pub const MARKDOWN: &str = "text/markdown";
pub const DOCX: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.document";
/// Most entries in `documents` (§3.1).
pub const MAX_DOCUMENTS: usize = 4096;

const MAX_SAFE: u64 = (1 << 53) - 1;
const PRIVACY: [&str; 3] = ["public", "restricted", "personal"];
const REQUIRED: [&str; 11] = [
    "contract",
    "id",
    "producer",
    "kind",
    "title",
    "created_at",
    "privacy",
    "data",
    "render",
    "recipe",
    "lineage",
];
const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";

/// Why a manifest or a package cannot be used: a stable code (contract §2 to §9) and a detail for people.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub code: &'static str,
    pub detail: String,
}

impl Problem {
    fn new(code: &'static str, detail: impl Into<String>) -> Self {
        Self {
            code,
            detail: detail.into(),
        }
    }
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.detail.is_empty() {
            f.write_str(self.code)
        } else {
            write!(f, "{}: {}", self.code, self.detail)
        }
    }
}

impl std::error::Error for Problem {}

/// One listed file of a valid manifest (§3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileEntry {
    pub path: String,
    pub media_type: String,
    pub bytes: u64,
    pub sha256: String,
}

impl FileEntry {
    fn of(value: &Value) -> Self {
        Self {
            path: str_of(value, "path").to_owned(),
            media_type: str_of(value, "media_type").to_owned(),
            bytes: value["bytes"].as_u64().unwrap_or(0),
            sha256: str_of(value, "sha256").to_owned(),
        }
    }
}

/// A package a consumer may use: every listed file was checked when it was opened.
#[derive(Debug, Clone)]
pub struct Package {
    pub root: PathBuf,
    pub manifest: Value,
    /// SHA-256 of the bytes of `artifact.json`, which the consumer keeps with what it imports (§6).
    pub manifest_sha256: String,
}

impl Package {
    pub fn id(&self) -> &str {
        str_of(&self.manifest, "id")
    }

    pub fn producer_app(&self) -> &str {
        str_of(&self.manifest["producer"], "app")
    }

    pub fn privacy(&self) -> &str {
        str_of(&self.manifest, "privacy")
    }

    pub fn size(&self) -> (u64, u64) {
        let render = &self.manifest["render"];
        (
            render["width"].as_u64().unwrap_or(0),
            render["height"].as_u64().unwrap_or(0),
        )
    }

    /// The PNG poster (§4): the final frame of the artifact.
    pub fn poster(&self) -> FileEntry {
        render_files(&self.manifest)
            .iter()
            .map(FileEntry::of)
            .find(|entry| entry.media_type == PNG)
            .expect("a valid manifest has one PNG")
    }

    /// `"frames"`, `"declared"` or `None` for a still image (§8).
    pub fn motion_kind(&self) -> Option<&str> {
        self.manifest.get("motion").map(|m| str_of(m, "kind"))
    }

    /// The PDF of the render, if there is one (§4, minor version).
    pub fn pdf(&self) -> Option<FileEntry> {
        render_files(&self.manifest)
            .iter()
            .map(FileEntry::of)
            .find(|entry| entry.media_type == PDF)
    }

    /// Markdown, DOCX and the images they cite (§3.1, minor version); empty for a package without documents.
    pub fn documents(&self) -> Vec<FileEntry> {
        as_list(&self.manifest["documents"])
            .iter()
            .map(FileEntry::of)
            .collect()
    }

    /// The PNG frames in display order, empty unless the motion is `frames`.
    pub fn frames(&self) -> Vec<FileEntry> {
        match self.motion_kind() {
            Some("frames") => as_list(&self.manifest["motion"]["frames"])
                .iter()
                .map(FileEntry::of)
                .collect(),
            _ => Vec::new(),
        }
    }

    pub fn path_of(&self, entry: &FileEntry) -> PathBuf {
        entry
            .path
            .split('/')
            .fold(self.root.clone(), |p, s| p.join(s))
    }
}

fn str_of<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or("")
}

fn as_list(value: &Value) -> &[Value] {
    value.as_array().map(Vec::as_slice).unwrap_or(&[])
}

fn render_files(manifest: &Value) -> &[Value] {
    as_list(&manifest["render"]["files"])
}

// Small matchers for the contract's patterns, without a regex engine. ------------------------------------

fn id_char(c: u8) -> bool {
    c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'.' | b'_' | b':' | b'-')
}

/// `^[a-z0-9][a-z0-9._:-]{0,longest-1}$`
fn is_id(value: Option<&Value>, longest: usize) -> bool {
    let Some(text) = value.and_then(Value::as_str) else {
        return false;
    };
    let bytes = text.as_bytes();
    !bytes.is_empty()
        && bytes.len() <= longest
        && (bytes[0].is_ascii_lowercase() || bytes[0].is_ascii_digit())
        && bytes.iter().all(|&c| id_char(c))
}

/// `^[a-z][a-z0-9-]{0,31}$` (app) and `^[a-z][a-z0-9_]{0,31}$` (kind).
fn is_name(value: Option<&Value>, joiner: u8) -> bool {
    let Some(text) = value.and_then(Value::as_str) else {
        return false;
    };
    let bytes = text.as_bytes();
    !bytes.is_empty()
        && bytes.len() <= 32
        && bytes[0].is_ascii_lowercase()
        && bytes
            .iter()
            .all(|&c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == joiner)
}

fn is_sha256(value: Option<&Value>) -> bool {
    value.and_then(Value::as_str).is_some_and(|text| {
        text.len() == 64
            && text
                .bytes()
                .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
    })
}

fn is_color(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() == 7
        && bytes[0] == b'#'
        && bytes[1..]
            .iter()
            .all(|&c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}

/// RFC 3339 in UTC with `Z`: `YYYY-MM-DDTHH:MM:SS[.1-9 digits]Z`.
fn is_utc(value: Option<&Value>) -> bool {
    let Some(text) = value.and_then(Value::as_str) else {
        return false;
    };
    let b = text.as_bytes();
    let digits = |range: std::ops::Range<usize>| range.into_iter().all(|i| b[i].is_ascii_digit());
    if b.len() < 20 || !b.ends_with(b"Z") {
        return false;
    }
    let fixed = digits(0..4)
        && b[4] == b'-'
        && digits(5..7)
        && b[7] == b'-'
        && digits(8..10)
        && b[10] == b'T'
        && digits(11..13)
        && b[13] == b':'
        && digits(14..16)
        && b[16] == b':'
        && digits(17..19);
    if !fixed {
        return false;
    }
    match b.len() {
        20 => true,
        n => b[19] == b'.' && (22..=30).contains(&n) && digits(20..n - 1),
    }
}

fn text_ok(value: Option<&Value>, longest: usize) -> bool {
    value
        .and_then(Value::as_str)
        .is_some_and(|text| (1..=longest).contains(&text.chars().count()))
}

fn is_int(value: Option<&Value>) -> bool {
    value.is_some_and(|v| v.is_u64() || v.is_i64())
}

fn number(value: Option<&Value>) -> Option<f64> {
    value
        .filter(|v| v.is_number())
        .and_then(Value::as_f64)
        .filter(|n| n.is_finite())
}

fn rank(privacy: &str) -> usize {
    PRIVACY
        .iter()
        .position(|&p| p == privacy)
        .unwrap_or(PRIVACY.len() - 1)
}

// §3 -------------------------------------------------------------------------------------------------------

fn path_ok(value: Option<&Value>) -> bool {
    let Some(path) = value.and_then(Value::as_str) else {
        return false;
    };
    if path.is_empty() || path.len() > 512 || path == MANIFEST {
        return false;
    }
    // Only ASCII letters, digits, `.`, `_` and `-` in each part (contract §3): nothing a consumer's tools
    // (shells, ffmpeg concat lists) would have to escape, and no control characters.
    path.split('/').all(|part| {
        !matches!(part, "" | "." | "..")
            && part
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'_' | b'-'))
    })
}

fn file_problem(entry: &Value, types: &[&str]) -> Option<&'static str> {
    let Some(object) = entry.as_object() else {
        return Some("bad_file");
    };
    if !path_ok(object.get("path")) {
        return Some("bad_path");
    }
    if !object
        .get("media_type")
        .and_then(Value::as_str)
        .is_some_and(|t| types.contains(&t))
    {
        return Some("bad_file");
    }
    let bytes_ok = is_int(object.get("bytes"))
        && object
            .get("bytes")
            .and_then(Value::as_u64)
            .is_some_and(|n| n <= MAX_SAFE);
    if !bytes_ok || !is_sha256(object.get("sha256")) {
        return Some("bad_file");
    }
    None
}

/// Every file entry of a valid manifest, in the order a consumer checks them: data, render, frames, documents.
/// The flag says whether the entry is a PNG that must have the size of the render (not a document's image).
fn files_of(manifest: &Value) -> Vec<(&Value, bool)> {
    let mut entries: Vec<(&Value, bool)> = as_list(&manifest["data"])
        .iter()
        .map(|e| (e, false))
        .collect();
    entries.extend(render_files(manifest).iter().map(|e| (e, true)));
    if let Some(motion) = manifest.get("motion")
        && str_of(motion, "kind") == "frames"
    {
        entries.extend(as_list(&motion["frames"]).iter().map(|e| (e, true)));
    }
    entries.extend(as_list(&manifest["documents"]).iter().map(|e| (e, false)));
    entries
}

// §3.1 -----------------------------------------------------------------------------------------------------

fn documents_problem(documents: &Value) -> Option<&'static str> {
    let Some(list) = documents
        .as_array()
        .filter(|d| (1..=MAX_DOCUMENTS).contains(&d.len()))
    else {
        return Some("bad_documents");
    };
    list.iter()
        .find_map(|entry| file_problem(entry, &[MARKDOWN, DOCX, PNG, JPEG]))
}

/// Whether `data` starts like `media_type` (PDF, DOCX, PNG, JPEG) or, for Markdown, is UTF-8. Other types are
/// not checked here.
pub fn content_ok(media_type: &str, data: &[u8]) -> bool {
    match media_type {
        MARKDOWN => std::str::from_utf8(data).is_ok(),
        PDF => data.starts_with(b"%PDF-"),
        DOCX => data.starts_with(b"PK\x03\x04"),
        JPEG => data.starts_with(b"\xff\xd8\xff"),
        PNG => data.starts_with(PNG_SIGNATURE),
        _ => true,
    }
}

// §8 -------------------------------------------------------------------------------------------------------

fn property_range(property: &str) -> Option<(Option<f64>, Option<f64>)> {
    match property {
        "progress" | "opacity" => Some((Some(0.0), Some(1.0))),
        "scale" => Some((Some(0.0), Some(16.0))),
        "value" => Some((None, None)),
        _ => None,
    }
}

fn motion_problem(motion: &Value) -> Option<&'static str> {
    let Some(object) = motion.as_object() else {
        return Some("bad_motion");
    };
    if !object.get("loop").is_some_and(Value::is_boolean) {
        return Some("bad_motion");
    }
    if !number(object.get("fps")).is_some_and(|fps| (1.0..=120.0).contains(&fps)) {
        return Some("bad_motion");
    }
    match object.get("kind").and_then(Value::as_str) {
        Some("frames") => {
            let frames = object.get("frames").and_then(Value::as_array);
            let Some(frames) = frames.filter(|f| (1..=18000).contains(&f.len())) else {
                return Some("bad_motion");
            };
            frames.iter().find_map(|frame| file_problem(frame, &[PNG]))
        }
        Some("declared") => declared_problem(object),
        _ => Some("bad_motion"),
    }
}

fn declared_problem(motion: &Map<String, Value>) -> Option<&'static str> {
    let duration = number(motion.get("duration_s")).filter(|d| *d > 0.0 && *d <= 600.0);
    let tracks = motion
        .get("tracks")
        .and_then(Value::as_array)
        .filter(|t| (1..=256).contains(&t.len()));
    let (Some(duration), Some(tracks)) = (duration, tracks) else {
        return Some("bad_motion");
    };
    for track in tracks {
        let Some(track) = track.as_object() else {
            return Some("bad_motion");
        };
        if !is_id(track.get("target"), 64) {
            return Some("bad_motion");
        }
        let Some((low, high)) = track
            .get("property")
            .and_then(Value::as_str)
            .and_then(property_range)
        else {
            return Some("bad_motion");
        };
        let keys = track
            .get("keys")
            .and_then(Value::as_array)
            .filter(|k| (1..=1024).contains(&k.len()));
        let Some(keys) = keys else {
            return Some("bad_motion");
        };
        let mut last: Option<f64> = None;
        for key in keys {
            let (Some(t), Some(v)) = (number(key.get("t")), number(key.get("v"))) else {
                return Some("bad_keys");
            };
            let ease_ok = match key.get("ease") {
                None => true,
                Some(ease) => ease
                    .as_str()
                    .is_some_and(|e| matches!(e, "linear" | "in" | "out" | "in_out" | "step")),
            };
            if !ease_ok || !(0.0..=duration).contains(&t) || last.is_some_and(|l| t <= l) {
                return Some("bad_keys");
            }
            if low.is_some_and(|l| v < l) || high.is_some_and(|h| v > h) {
                return Some("bad_keys");
            }
            last = Some(t);
        }
    }
    None
}

// §2 to §8 -------------------------------------------------------------------------------------------------

/// `None` when the manifest follows §2 to §8, otherwise the code of the first rule it breaks.
pub fn manifest_problem(manifest: &Value) -> Option<&'static str> {
    let Some(m) = manifest.as_object() else {
        return Some("not_object");
    };
    match m.get("contract") {
        None => return Some("missing_field"),
        Some(Value::String(c)) if c == CONTRACT => {}
        Some(Value::String(c)) if c.starts_with("nu9ve-artifact/") => {
            return Some("unsupported_contract");
        }
        Some(_) => return Some("bad_contract"),
    }
    if REQUIRED.iter().any(|name| !m.contains_key(*name)) {
        return Some("missing_field");
    }
    if !is_id(m.get("id"), 128) {
        return Some("bad_id");
    }
    let producer = &m["producer"];
    if !(producer.is_object()
        && is_name(producer.get("app"), b'-')
        && text_ok(producer.get("version"), 64))
    {
        return Some("bad_producer");
    }
    if !is_name(m.get("kind"), b'_') {
        return Some("bad_kind");
    }
    if !text_ok(m.get("title"), 200) {
        return Some("bad_text");
    }
    if let Some(description) = m.get("description")
        && description
            .as_str()
            .is_none_or(|d| d.chars().count() > 2000)
    {
        return Some("bad_text");
    }
    if !is_utc(m.get("created_at")) {
        return Some("bad_time");
    }
    let privacy = m["privacy"].as_str().filter(|p| PRIVACY.contains(p));
    let Some(privacy) = privacy else {
        return Some("bad_privacy");
    };
    match m.get("release") {
        None | Some(Value::Null) => {
            if privacy == "personal" {
                return Some("release_missing");
            }
        }
        Some(release) => {
            let ok = release.is_object()
                && release.get("by").and_then(Value::as_str) == Some("person")
                && is_utc(release.get("at"))
                && text_ok(release.get("what"), 2000);
            if !ok {
                return Some("bad_release");
            }
        }
    }

    let data = m["data"].as_array().filter(|d| (1..=16).contains(&d.len()));
    let Some(data) = data else {
        return Some("bad_data");
    };
    for entry in data {
        if let Some(problem) = file_problem(entry, &["application/json", "text/csv"]) {
            return Some(problem);
        }
        if !matches!(str_of(entry, "role"), "primary" | "support") {
            return Some("bad_data");
        }
    }
    if data
        .iter()
        .filter(|e| str_of(e, "role") == "primary")
        .count()
        != 1
    {
        return Some("no_primary_data");
    }

    let render = &m["render"];
    if !render.is_object() {
        return Some("bad_render");
    }
    for side in ["width", "height"] {
        let ok = is_int(render.get(side))
            && render[side]
                .as_u64()
                .is_some_and(|n| (16..=8192).contains(&n));
        if !ok {
            return Some("bad_render");
        }
    }
    if !matches!(str_of(render, "theme"), "light" | "dark") {
        return Some("bad_render");
    }
    let background = render.get("background").and_then(Value::as_str);
    if !background.is_some_and(|b| b == "transparent" || is_color(b)) {
        return Some("bad_render");
    }
    let Some(files) = render.get("files").and_then(Value::as_array) else {
        return Some("bad_render");
    };
    if let Some(problem) = files.iter().find_map(|f| file_problem(f, &[PNG, SVG, PDF])) {
        return Some(problem);
    }
    let count = |kind: &str| {
        files
            .iter()
            .filter(|f| str_of(f, "media_type") == kind)
            .count()
    };
    if count(PNG) != 1 || count(SVG) > 1 {
        return Some("render_needs_one_png");
    }
    if count(PDF) > 1 {
        return Some("bad_render");
    }

    let recipe = &m["recipe"];
    if !(recipe.is_object()
        && is_id(recipe.get("id"), 128)
        && text_ok(recipe.get("version"), 32)
        && recipe.get("params").is_some_and(Value::is_object))
    {
        return Some("bad_recipe");
    }

    let lineage = &m["lineage"];
    if !lineage.is_object() {
        return Some("bad_lineage");
    }
    let inputs = lineage
        .get("inputs")
        .and_then(Value::as_array)
        .filter(|i| (1..=64).contains(&i.len()));
    let Some(inputs) = inputs else {
        return Some("bad_lineage");
    };
    for item in inputs {
        let hash = item.get("hash");
        let ok = item.is_object()
            && is_name(item.get("owner"), b'-')
            && is_id(item.get("dataset"), 128)
            && text_ok(item.get("revision"), 128)
            && item.get("privacy").is_some_and(Value::is_string)
            && hash.is_some_and(Value::is_object)
            && hash
                .and_then(|h| h.get("algorithm"))
                .and_then(Value::as_str)
                == Some("sha256")
            && is_sha256(hash.and_then(|h| h.get("value")));
        if !ok {
            return Some("bad_lineage");
        }
    }
    let run = &lineage["run"];
    let run_ok = run.is_object()
        && ["id", "engine", "engine_version"]
            .iter()
            .all(|name| text_ok(run.get(*name), 128));
    if !run_ok {
        return Some("bad_lineage");
    }
    let highest = inputs
        .iter()
        .map(|item| rank(str_of(item, "privacy")))
        .max()
        .unwrap_or(0);
    if rank(privacy) < highest {
        return Some("privacy_below_inputs");
    }

    if let Some(motion) = m.get("motion")
        && let Some(problem) = motion_problem(motion)
    {
        return Some(problem);
    }
    if let Some(documents) = m.get("documents")
        && let Some(problem) = documents_problem(documents)
    {
        return Some(problem);
    }

    let mut seen = HashSet::new();
    if !files_of(manifest)
        .into_iter()
        .all(|(entry, _)| seen.insert(str_of(entry, "path")))
    {
        return Some("duplicate_path");
    }
    None
}

// §9 -------------------------------------------------------------------------------------------------------

/// Width and height from a PNG's IHDR, or `None` if the bytes are not a PNG.
pub fn png_size(data: &[u8]) -> Option<(u64, u64)> {
    if data.len() < 24 || &data[..8] != PNG_SIGNATURE || &data[12..16] != b"IHDR" {
        return None;
    }
    let width = u32::from_be_bytes(data[16..20].try_into().ok()?);
    let height = u32::from_be_bytes(data[20..24].try_into().ok()?);
    Some((u64::from(width), u64::from(height)))
}

/// The path of a listed file, after checking that no component is a symbolic link and that it is a
/// regular file inside folders.
fn regular_file(root: &Path, relative: &str) -> Result<PathBuf, &'static str> {
    let parts: Vec<&str> = relative.split('/').collect();
    let mut current = root.to_path_buf();
    for (index, part) in parts.iter().enumerate() {
        current.push(part);
        let meta = match fs::symlink_metadata(&current) {
            Ok(meta) => meta,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Err("missing_file");
            }
            Err(_) => return Err("not_a_file"),
        };
        let last = index == parts.len() - 1;
        let kind = meta.file_type();
        if kind.is_symlink() || (last && !kind.is_file()) || (!last && !kind.is_dir()) {
            return Err("not_a_file");
        }
    }
    Ok(current)
}

fn read(path: &Path, relative: &str) -> Result<Vec<u8>, Problem> {
    fs::read(path).map_err(|e| Problem::new("not_a_file", format!("{relative}: {e}")))
}

/// Opens `root` as a read-only consumer (§9). `allow_personal` is the person's explicit action in the
/// consumer (§7); never pass `true` by default.
pub fn open_package(root: &Path, allow_personal: bool) -> Result<Package, Problem> {
    let manifest_path = regular_file(root, MANIFEST).map_err(|code| {
        let code = if code == "missing_file" {
            "missing_manifest"
        } else {
            code
        };
        Problem::new(code, MANIFEST)
    })?;
    let size = fs::metadata(&manifest_path)
        .map_err(|e| Problem::new("not_a_file", format!("{MANIFEST}: {e}")))?
        .len();
    if size > MAX_MANIFEST_BYTES {
        return Err(Problem::new("manifest_too_large", format!("{size} bytes")));
    }
    let raw = read(&manifest_path, MANIFEST)?;
    let manifest: Value =
        serde_json::from_slice(&raw).map_err(|e| Problem::new("not_json", e.to_string()))?;
    if let Some(code) = manifest_problem(&manifest) {
        return Err(Problem::new(code, ""));
    }
    if str_of(&manifest, "privacy") == "personal" && !allow_personal {
        return Err(Problem::new(
            "personal_needs_action",
            "the artifact is personal; importing it needs an explicit action",
        ));
    }
    let width = manifest["render"]["width"].as_u64();
    let height = manifest["render"]["height"].as_u64();
    for (entry, sized) in files_of(&manifest)
        .into_iter()
        .map(|(e, sized)| (FileEntry::of(e), sized))
    {
        let path =
            regular_file(root, &entry.path).map_err(|code| Problem::new(code, &entry.path))?;
        let data = read(&path, &entry.path)?;
        if data.len() as u64 != entry.bytes {
            return Err(Problem::new(
                "size_mismatch",
                format!(
                    "{}: {} bytes, listed {}",
                    entry.path,
                    data.len(),
                    entry.bytes
                ),
            ));
        }
        if hex(&Sha256::digest(&data)) != entry.sha256 {
            return Err(Problem::new("hash_mismatch", &entry.path));
        }
        if entry.media_type == PNG && sized {
            let found = png_size(&data);
            if found.zip(width.zip(height)).is_none_or(|(f, d)| f != d) {
                return Err(Problem::new(
                    "png_size_mismatch",
                    format!("{}: {:?}", entry.path, found),
                ));
            }
        } else if !content_ok(&entry.media_type, &data) {
            return Err(Problem::new("media_type_mismatch", &entry.path));
        }
    }
    Ok(Package {
        root: root.to_path_buf(),
        manifest,
        manifest_sha256: hex(&Sha256::digest(&raw)),
    })
}

fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(char::from(DIGITS[usize::from(b >> 4)]));
        out.push(char::from(DIGITS[usize::from(b & 15)]));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utc_accepts_fractions_and_rejects_offsets() {
        let ok = |s: &str| is_utc(Some(&Value::from(s)));
        assert!(ok("2026-11-19T18:00:00Z"));
        assert!(ok("2026-11-19T18:00:00.123456789Z"));
        assert!(!ok("2026-11-19T18:00:00.Z"));
        assert!(!ok("2026-11-19T18:00:00.1234567890Z"));
        assert!(!ok("2026-11-19T12:00:00-06:00"));
    }

    #[test]
    fn paths_stay_inside_the_package() {
        let ok = |s: &str| path_ok(Some(&Value::from(s)));
        assert!(ok("data/bench.csv"));
        assert!(ok("frames/00000.png") && ok("a-b_c.D/E9"));
        for bad in [
            "",
            "/a",
            "a//b",
            "a/./b",
            "../a",
            "a\\b",
            MANIFEST,
            "a/",
            "frames/a.png'\nfile '/Users/x/otra.png",
            "it's.csv",
            "a b",
            "a\r",
            "a\tb",
            "a\0b",
            "año.csv",
        ] {
            assert!(!ok(bad), "{bad}");
        }
    }
}
