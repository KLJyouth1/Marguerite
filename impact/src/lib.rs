mod cache;
mod graph;
mod refresh;
mod report;
mod server;
mod syntax;

#[cfg(test)]
mod measure;

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

pub use graph::ImpactIndex;
pub use report::render_report;
pub use server::{serve, ResidentIndex};
pub use syntax::parse_source;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SymbolKind {
    Function,
    Method,
    Struct,
    Class,
    Interface,
    Trait,
    Enum,
    Type,
}

impl SymbolKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Function => "function",
            Self::Method => "method",
            Self::Struct => "struct",
            Self::Class => "class",
            Self::Interface => "interface",
            Self::Trait => "trait",
            Self::Enum => "enum",
            Self::Type => "type",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Symbol {
    pub file: String,
    pub name: String,
    pub kind: SymbolKind,
    pub line: usize,
    pub container: Option<String>,
    pub public: bool,
    pub default_export: bool,
    pub(crate) references: BTreeSet<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Import {
    pub source: String,
    pub imported: String,
    pub local: String,
}

#[derive(Debug, Clone)]
pub struct ParsedFile {
    pub path: String,
    pub symbols: Vec<Symbol>,
    pub imports: Vec<Import>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct IndexStats {
    pub files: usize,
    pub symbols: usize,
    pub edges: usize,
    pub skipped_files: usize,
    pub unresolved_imports: usize,
    pub parsed_files: usize,
    pub reused_files: usize,
    pub removed_files: usize,
    pub cache_hit: bool,
    pub elapsed_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Impact {
    pub symbol: Symbol,
    pub depth: usize,
    pub high_risk: bool,
    pub reasons: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Relation {
    Modified,
    Direct,
    Indirect,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FileImpact {
    pub file: String,
    pub relation: Relation,
    pub high_risk: bool,
    pub reasons: Vec<String>,
    pub symbols: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ImpactReport {
    pub target: Symbol,
    pub graph_fingerprint: String,
    pub dependencies: Vec<Impact>,
    pub dependents: Vec<Impact>,
    pub files: Vec<FileImpact>,
    pub stats: IndexStats,
    pub diagnostics: Vec<String>,
}
