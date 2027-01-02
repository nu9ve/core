use crate::{Answer, AvailableRelease, Machine, ReleaseVersion};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::sync::Arc;

pub const MAX_LIST_BYTES: usize = 4 << 20;
pub const MAX_MANIFEST_BYTES: usize = 64 << 10;
pub const MAX_MANIFESTS: usize = 5;

/// The releases of an app's public repo, as its list (§1.1). Each system may have its own releases, with its own
/// versions. What is asked is the same for everyone, and the installed version never changes it.
#[derive(Clone, Debug)]
pub struct GitHubFeed {
    pub owner: String,
    pub repo: String,
    pub product: String,
    pub machine: Machine,
}

/// The manifest of a release for this system.
struct Candidate {
    version: ReleaseVersion,
    text: String,
    /// `tag/name`.
    path: String,
    digest: String,
    /// What the release carries.
    files: Arc<HashSet<String>>,
}

impl GitHubFeed {
    pub fn new(owner: &str, repo: &str, product: &str, machine: Machine) -> Self {
        Self {
            owner: owner.to_owned(),
            repo: repo.to_owned(),
            product: product.to_owned(),
            machine,
        }
    }

    /// Asks GitHub. It blocks, for at most 20 seconds per request: call it from a thread of the app.
    #[cfg(feature = "http")]
    pub fn fetch(&self) -> Answer {
        self.fetch_with(http_get)
    }

    /// The same over another client: `get` makes one `GET` of an address, of at most that many bytes, without cookies
    /// or redirections, and with the headers of [`GitHubFeed::HEADERS`]. None: there was no answer, or it was larger.
    pub fn fetch_with(&self, get: impl Fn(&str, usize) -> Option<Reply>) -> Answer {
        if !is_plain(&self.owner) || !is_plain(&self.repo) {
            return Answer::Failed;
        }
        let repo = format!("{}/{}", self.owner, self.repo);
        let list = format!("https://api.github.com/repos/{repo}/releases?per_page=100");
        let Some(Reply {
            status: 200, body, ..
        }) = get(&list, MAX_LIST_BYTES)
        else {
            return Answer::Failed;
        };
        self.newest(&body, |path| {
            let address = format!("https://github.com/{repo}/releases/download/{path}");
            let first = get(&address, MAX_MANIFEST_BYTES)?;
            if first.status == 200 {
                return Some(first.body);
            }
            // The only redirection that is followed, and once: what comes is checked against the list's digest.
            let next = first
                .location
                .filter(|l| (300..400).contains(&first.status) && is_storage(l))?;
            let second = get(&next, MAX_MANIFEST_BYTES)?;
            (second.status == 200).then_some(second.body)
        })
    }

    /// The headers of every request: the same for everyone (§3).
    pub const HEADERS: [(&str, &str); 4] = [
        ("User-Agent", "nu9ve"),
        ("Accept-Language", "*"),
        ("Accept", "application/json"),
        ("Accept-Encoding", "identity"),
    ];

    /// The newest release this machine can use. `download` gives a manifest by `tag/name`, or None if it could not.
    pub fn newest(&self, list: &[u8], mut download: impl FnMut(&str) -> Option<Vec<u8>>) -> Answer {
        let Some(candidates) = self.candidates(list) else {
            return Answer::Failed;
        };
        for candidate in candidates.iter().take(MAX_MANIFESTS) {
            let Some(manifest) = download(&candidate.path) else {
                return Answer::Failed;
            };
            if let Some(release) = self.read(&manifest, candidate) {
                return Answer::Newest(Some(release));
            }
        }
        Answer::Newest(None)
    }

    /// The manifests of this system, the greatest version first. None: this is not a list of releases.
    fn candidates(&self, list: &[u8]) -> Option<Vec<Candidate>> {
        if list.len() > MAX_LIST_BYTES {
            return None;
        }
        let Ok(Value::Array(releases)) = serde_json::from_slice(list) else {
            return None;
        };
        let (start, end) = (
            format!("{}-", self.product),
            format!("-{}.json", self.machine.platform),
        );
        let mut found = Vec::new();
        for release in &releases {
            let (Some(false), Some(false)) =
                (release["draft"].as_bool(), release["prerelease"].as_bool())
            else {
                continue;
            };
            let (Some(tag), Some(assets)) =
                (release["tag_name"].as_str(), release["assets"].as_array())
            else {
                continue;
            };
            if !is_plain(tag) {
                continue;
            }
            let ready: Vec<(&str, &Value)> = assets
                .iter()
                .filter(|a| a["state"] == "uploaded")
                .filter_map(|a| Some((a["name"].as_str()?, a)))
                .collect();
            let files = Arc::new(
                ready
                    .iter()
                    .map(|(name, _)| (*name).to_owned())
                    .collect::<HashSet<_>>(),
            );
            for (name, asset) in ready {
                let text = name
                    .strip_prefix(&start)
                    .and_then(|rest| rest.strip_suffix(&end));
                let digest = asset["digest"]
                    .as_str()
                    .filter(|d| d.starts_with("sha256:"));
                if let (Some(text), Some(digest)) = (text, digest)
                    && let Some(version) = ReleaseVersion::parse(text)
                {
                    found.push(Candidate {
                        version,
                        text: text.to_owned(),
                        path: format!("{tag}/{name}"),
                        digest: digest.to_owned(),
                        files: files.clone(),
                    });
                }
            }
        }
        // Stable: the order of the list stays between equals.
        found.sort_by_key(|one| std::cmp::Reverse(one.version));
        Some(found)
    }

    /// None: it is not the manifest the list names, or not one for this machine.
    fn read(&self, manifest: &[u8], candidate: &Candidate) -> Option<AvailableRelease> {
        let digest: String = Sha256::digest(manifest)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        if candidate.digest != format!("sha256:{digest}") {
            return None;
        }
        let shown: Map<String, Value> = serde_json::from_slice(manifest).ok()?;
        let text = |key: &str| shown.get(key).and_then(Value::as_str);
        // A key that is missing or `null` asks for nothing.
        let asks = |key: &str| shown.get(key).filter(|value| !value.is_null());
        let named =
            text("version") == Some(&candidate.text) || text("build") == Some(&candidate.text);
        let day = text("build_date").filter(|day| is_day(day))?;
        let arch = asks("arch").is_none_or(|a| *a == *self.machine.arch || *a == "universal");
        let system = asks("minimum_system").is_none_or(|minimum| {
            let minimum = minimum.as_str().and_then(ReleaseVersion::parse);
            minimum.is_some_and(|m| {
                ReleaseVersion::parse(&self.machine.system).is_some_and(|s| m <= s)
            })
        });
        let good = named
            && arch
            && system
            && text("product") == Some(&self.product)
            && text("platform") == Some(&self.machine.platform)
            && candidate.files.contains(text("file")?);
        good.then(|| AvailableRelease {
            version: candidate.text.clone(),
            build_date: day.to_owned(),
        })
    }
}

/// What a `GET` answered. The body matters only with a 200.
#[derive(Clone, Debug, Default)]
pub struct Reply {
    pub status: u16,
    pub location: Option<String>,
    pub body: Vec<u8>,
}

#[cfg(feature = "http")]
fn http_get(address: &str, limit: usize) -> Option<Reply> {
    let timeout = std::time::Duration::from_secs(20);
    let reply =
        nu9ve_models::http::request("GET", address, &GitHubFeed::HEADERS, None, timeout).ok()?;
    (reply.body.len() <= limit).then(|| Reply {
        status: reply.status,
        location: reply.header("location").map(str::to_owned),
        body: reply.body,
    })
}

/// Where GitHub keeps the files of a release: no user, no port.
fn is_storage(location: &str) -> bool {
    let Some(rest) = location.strip_prefix("https://") else {
        return false;
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    host.ends_with(".githubusercontent.com")
        && host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
}

/// Letters, numbers and `. _ + -`, starting with a letter or a number.
fn is_plain(text: &str) -> bool {
    text.starts_with(|c: char| c.is_ascii_alphanumeric())
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._+-".contains(&b))
}

pub(crate) fn is_day(text: &str) -> bool {
    text.len() == 10
        && text.bytes().enumerate().all(|(i, b)| {
            if i == 4 || i == 7 {
                b == b'-'
            } else {
                b.is_ascii_digit()
            }
        })
}
