//! The command catalog of contracts/nu9ve-commands-v1.md as data: its types, the validator of §1 and §2 with the
//! codes and order of the reference (`catalog_problem` in scripts/commands-examples.py), the faces of §4 and a
//! revision that follows the commands. data/commands-examples-v1.json checks it (tests/examples.rs), and the
//! Swift module `Nu9veCommands` follows the same rules: [`Catalog::revision_of`] gives the same string there.

mod rules;

pub use rules::{Problem, problem};

use serde::{Deserialize, Serialize, Serializer};
use serde_json::{Map, Value};

/// The contract a catalog names (§2).
pub const CONTRACT: &str = "nu9ve-commands/1";
/// §2: at most this many commands.
pub const MAX_COMMANDS: usize = 1000;
/// §2: the whole catalog, as UTF-8 text, at most this many bytes.
pub const MAX_BYTES: usize = 512 * 1024;
/// Hex characters of the SHA-256 that [`Catalog::revision_of`] keeps.
pub const REVISION_LEN: usize = 16;

/// The fields of a command that §1 names; every other one goes to [`Command::extra`].
pub const KNOWN_FIELDS: [&str; 15] = [
    "id",
    "title",
    "group",
    "kind",
    "level",
    "irreversible",
    "short",
    "keys",
    "input_schema",
    "output_schema",
    "arguments",
    "long",
    "run",
    "mcp",
    "origin",
];

/// How a command is invoked (§1). A value the contract does not name makes the catalog invalid (`bad_kind`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// Fires once.
    Trigger,
    /// Takes a value from 0 to 1 or a delta.
    Continuous,
    /// Documented, but no other input invokes it (drag, pinch): no `run`, no `mcp`.
    Gesture,
}

impl Kind {
    pub const ALL: [Kind; 3] = [Kind::Trigger, Kind::Continuous, Kind::Gesture];

    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Trigger => "trigger",
            Kind::Continuous => "continuous",
            Kind::Gesture => "gesture",
        }
    }
}

/// The level of MCP v1 §2 (§1). A value the contract does not name makes the catalog invalid (`bad_level`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Read,
    Show,
    /// Changes what is the app's own, and the app's undo reverts it.
    Edit,
    /// Work outward, or what undo does not revert.
    Act,
}

impl Level {
    pub const ALL: [Level; 4] = [Level::Read, Level::Show, Level::Edit, Level::Act];

    pub fn as_str(self) -> &'static str {
        match self {
            Level::Read => "read",
            Level::Show => "show",
            Level::Edit => "edit",
            Level::Act => "act",
        }
    }
}

/// A named value of a command with one choosable argument (presets), as in surface §4.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Argument {
    pub value: String,
    pub title: String,
}

/// The engine method that runs a command, with its arguments as `params`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Run {
    pub method: String,
}

impl Run {
    pub fn new(method: impl Into<String>) -> Self {
        Self {
            method: method.into(),
        }
    }
}

/// One entry of the catalog (§1). Optional fields stay `None` when absent, so a catalog goes back out as it came;
/// the defaults the contract gives an absent field are in [`is_irreversible`](Command::is_irreversible),
/// [`is_long`](Command::is_long), [`offers_mcp`](Command::offers_mcp) and [`origin_or_app`](Command::origin_or_app).
/// Fields the contract does not name (an app's own, a later minor version's) are kept in `extra` and written
/// back; an `extra` key that §1 names is never written.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Command {
    pub id: String,
    pub title: String,
    pub group: String,
    pub kind: Kind,
    pub level: Level,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub irreversible: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub short: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keys: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_schema: Option<Map<String, Value>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_schema: Option<Map<String, Value>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arguments: Option<Vec<Argument>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub long: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<Run>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mcp: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<String>,
    /// Every other field of the command, as read.
    #[serde(flatten, serialize_with = "serialize_extra")]
    pub extra: Map<String, Value>,
}

fn serialize_extra<S: Serializer>(
    extra: &Map<String, Value>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serializer.collect_map(
        extra
            .iter()
            .filter(|(name, _)| !KNOWN_FIELDS.contains(&name.as_str())),
    )
}

impl Command {
    /// A command with the five fields §1 requires and nothing else.
    pub fn new(
        id: impl Into<String>,
        title: impl Into<String>,
        group: impl Into<String>,
        kind: Kind,
        level: Level,
    ) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            group: group.into(),
            kind,
            level,
            irreversible: None,
            short: None,
            keys: None,
            input_schema: None,
            output_schema: None,
            arguments: None,
            long: None,
            run: None,
            mcp: None,
            origin: None,
            extra: Map::new(),
        }
    }

    pub fn is_irreversible(&self) -> bool {
        self.irreversible.unwrap_or(false)
    }

    pub fn is_long(&self) -> bool {
        self.long.unwrap_or(false)
    }

    pub fn offers_mcp(&self) -> bool {
        self.mcp.unwrap_or(false)
    }

    pub fn origin_or_app(&self) -> &str {
        self.origin.as_deref().unwrap_or("app")
    }

    /// §4: the MCP tool name, the id with `.` changed to `_`, without the app prefix `nu9ve mcp` adds.
    pub fn tool_name(&self) -> String {
        tool_name(&self.id)
    }
}

/// §4: the MCP tool name of a command id.
pub fn tool_name(id: &str) -> String {
    id.replace('.', "_")
}

/// §4: the input schema of a command without one, `{"type":"object","properties":{},"additionalProperties":false}`.
pub fn empty_input_schema() -> Map<String, Value> {
    let mut schema = Map::new();
    schema.insert("type".into(), Value::from("object"));
    schema.insert("properties".into(), Value::Object(Map::new()));
    schema.insert("additionalProperties".into(), Value::Bool(false));
    schema
}

/// The data of a `commands` reply (§2): `{"contract": "nu9ve-commands/1", "revision", "commands"}`.
///
/// Deserializing ignores the catalog's unknown fields and checks nothing else: [`Catalog::parse`] and
/// [`problem`] check §1 and §2 with the reference's codes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Catalog {
    pub contract: String,
    pub revision: String,
    pub commands: Vec<Command>,
}

impl Catalog {
    /// A catalog whose revision is [`Catalog::revision_of`] its commands: it changes whenever a command changes.
    pub fn new(commands: Vec<Command>) -> Self {
        let revision = Self::revision_of(&commands);
        Self::with_revision(revision, commands)
    }

    /// A catalog with the revision the app keeps itself (a counter, a digest of its file).
    pub fn with_revision(revision: impl Into<String>, commands: Vec<Command>) -> Self {
        Self {
            contract: CONTRACT.to_owned(),
            revision: revision.into(),
            commands,
        }
    }

    /// Reads the data of a `commands` reply, after checking it as [`problem`] does.
    pub fn parse(bytes: impl AsRef<[u8]>) -> Result<Self, Problem> {
        let bytes = bytes.as_ref();
        if let Some(problem) = problem(bytes) {
            return Err(problem);
        }
        serde_json::from_slice(bytes).map_err(|_| Problem::WrongType)
    }

    /// The first problem of this catalog once written, or `None`: for a producer, before it serves the catalog.
    pub fn problem(&self) -> Option<Problem> {
        problem(self.encoded())
    }

    /// Compact JSON with sorted keys, non-ASCII as UTF-8 and unescaped slashes (nu9ve-json-v1): the same catalog
    /// always gives the same bytes.
    pub fn encoded(&self) -> Vec<u8> {
        nu9ve_json::canonical(&serde_json::to_value(self).unwrap_or_default())
    }

    /// A revision for these commands: the first [`REVISION_LEN`] hex characters of the SHA-256 of the commands
    /// written as [`Catalog::encoded`] writes them, the same as `CommandCatalog.revision(of:)` in Swift. Any change
    /// to a command, its order included, changes it.
    pub fn revision_of(commands: &[Command]) -> String {
        let value = serde_json::to_value(commands).unwrap_or_default();
        let mut hex = nu9ve_json::sha256_hex(&nu9ve_json::canonical(&value));
        hex.truncate(REVISION_LEN);
        hex
    }

    /// §4: one tool per command with `mcp: true` and a `run`, in catalog order.
    pub fn mcp_tools(&self) -> Vec<Tool> {
        self.commands
            .iter()
            .filter(|c| c.offers_mcp())
            .filter_map(|c| {
                let run = c.run.as_ref()?;
                Some(Tool {
                    name: c.tool_name(),
                    title: c.title.clone(),
                    level: c.level,
                    input_schema: c.input_schema.clone().unwrap_or_else(empty_input_schema),
                    method: run.method.clone(),
                    confirm_in_app: c.is_irreversible(),
                })
            })
            .collect()
    }

    /// §4: what the controller sees, every `trigger` and `continuous`.
    pub fn surface_catalog(&self) -> Vec<SurfaceEntry> {
        self.commands
            .iter()
            .filter(|c| c.kind != Kind::Gesture)
            .map(|c| SurfaceEntry {
                id: c.id.clone(),
                title: c.title.clone(),
                group: c.group.clone(),
                kind: c.kind,
                arguments: c.arguments.clone(),
            })
            .collect()
    }

    /// §4: the ids that can be a flow node, those with `run` that are not a `gesture`.
    pub fn flow_nodes(&self) -> Vec<String> {
        self.commands
            .iter()
            .filter(|c| c.run.is_some() && c.kind != Kind::Gesture)
            .map(|c| c.id.clone())
            .collect()
    }

    /// §4: the three faces together, as the reference's `faces` gives them.
    pub fn faces(&self) -> Faces {
        Faces {
            mcp_tools: self.mcp_tools(),
            surface_catalog: self.surface_catalog(),
            flow_nodes: self.flow_nodes(),
        }
    }
}

/// A command offered as an MCP tool (§4). `name` has no app prefix; `confirm_in_app` is true for an irreversible
/// command, which the app confirms in its window even with `grant: "act"`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Tool {
    pub name: String,
    pub title: String,
    pub level: Level,
    pub input_schema: Map<String, Value>,
    pub method: String,
    pub confirm_in_app: bool,
}

/// An entry of surface's `catalog` message (§4): the projection `{id, title, group, kind, arguments}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SurfaceEntry {
    pub id: String,
    pub title: String,
    pub group: String,
    pub kind: Kind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arguments: Option<Vec<Argument>>,
}

/// What a valid catalog gives each face (§4).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Faces {
    pub mcp_tools: Vec<Tool>,
    pub surface_catalog: Vec<SurfaceEntry>,
    pub flow_nodes: Vec<String>,
}
