use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::path::Path;
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use walkdir::DirEntry;

use crate::cache::{CachedFailure, FileMetadata};
use crate::{
    parse_source, FileImpact, Impact, ImpactReport, Import, IndexStats, ParsedFile, Relation,
    Symbol,
};

mod symbol_key_map {
    use std::collections::HashMap;

    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    type SymbolKeyMap = HashMap<(String, String), Vec<usize>>;

    pub fn serialize<S>(map: &SymbolKeyMap, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        map.iter().collect::<Vec<_>>().serialize(serializer)
    }

    pub fn deserialize<'de, D>(deserializer: D) -> Result<SymbolKeyMap, D::Error>
    where
        D: Deserializer<'de>,
    {
        Ok(
            Vec::<((String, String), Vec<usize>)>::deserialize(deserializer)?
                .into_iter()
                .collect(),
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ResolvedImport {
    pub imported: String,
    pub local: String,
    pub target_files: Vec<String>,
}

#[derive(Serialize, Deserialize, Default)]
pub struct ImpactIndex {
    pub(crate) files: BTreeSet<String>,
    pub(crate) symbols: Vec<Option<Symbol>>,
    #[serde(with = "symbol_key_map")]
    pub(crate) by_key: HashMap<(String, String), Vec<usize>>,
    pub(crate) by_file: HashMap<String, Vec<usize>>,
    pub(crate) outgoing: Vec<BTreeSet<usize>>,
    pub(crate) incoming: Vec<BTreeSet<usize>>,
    pub(crate) resolved_imports: HashMap<String, Vec<ResolvedImport>>,
    pub(crate) file_imports: HashMap<String, Vec<Import>>,
    pub(crate) file_metadata: HashMap<String, FileMetadata>,
    pub(crate) failed_files: BTreeMap<String, CachedFailure>,
    pub(crate) stats: IndexStats,
    pub(crate) diagnostics: Vec<String>,
    #[serde(skip)]
    fingerprint_cache: OnceLock<String>,
}

impl ImpactIndex {
    pub fn from_sources(sources: &[(&str, &str)]) -> Result<Self, String> {
        let mut parsed = Vec::new();
        for (path, source) in sources {
            parsed.push(parse_source(path, source)?);
        }
        Ok(Self::from_parsed(parsed, 0, Vec::new()))
    }

    pub fn build(root: &Path) -> Result<Self, String> {
        Self::build_with_cache(root, &root.join(".impact-cache/index.json"), false)
    }

    fn from_parsed(
        parsed: Vec<ParsedFile>,
        skipped_files: usize,
        mut diagnostics: Vec<String>,
    ) -> Self {
        let mut files = BTreeSet::new();
        let mut symbols = Vec::new();
        let mut by_key: HashMap<(String, String), Vec<usize>> = HashMap::new();
        let mut by_file: HashMap<String, Vec<usize>> = HashMap::new();
        let mut file_imports = HashMap::new();
        for file in &parsed {
            files.insert(file.path.clone());
            file_imports.insert(file.path.clone(), file.imports.clone());
            for symbol in &file.symbols {
                let id = symbols.len();
                by_key
                    .entry((symbol.file.clone(), symbol.name.clone()))
                    .or_default()
                    .push(id);
                by_file.entry(symbol.file.clone()).or_default().push(id);
                symbols.push(Some(symbol.clone()));
            }
        }

        let python_modules = python_module_map(&files);
        let mut resolved_imports: HashMap<String, Vec<ResolvedImport>> = HashMap::new();
        let mut unresolved_imports = 0usize;
        for file in &parsed {
            let mut resolved = Vec::new();
            for import in &file.imports {
                let target_files = import_candidates(&file.path, import, &files, &python_modules);
                if target_files.is_empty() {
                    if is_local_import(&file.path, import) {
                        unresolved_imports += 1;
                        diagnostics.push(format!(
                            "{}: 未解析本地导入 {}（{}）",
                            file.path, import.local, import.source
                        ));
                    }
                } else {
                    resolved.push(ResolvedImport {
                        imported: import.imported.clone(),
                        local: import.local.clone(),
                        target_files,
                    });
                }
            }
            resolved_imports.insert(file.path.clone(), resolved);
        }

        let mut outgoing = vec![BTreeSet::new(); symbols.len()];
        for (source_id, symbol) in symbols.iter().enumerate() {
            let Some(symbol) = symbol.as_ref() else {
                continue;
            };
            let empty = Vec::new();
            let imports = resolved_imports.get(&symbol.file).unwrap_or(&empty);
            for reference in &symbol.references {
                if let Some(target) =
                    resolve_reference(symbol, reference, imports, &by_key, &by_file, &symbols)
                {
                    if target != source_id {
                        outgoing[source_id].insert(target);
                    }
                }
            }
        }
        let mut incoming = vec![BTreeSet::new(); symbols.len()];
        for (source, targets) in outgoing.iter().enumerate() {
            for target in targets {
                incoming[*target].insert(source);
            }
        }
        let stats = IndexStats {
            files: files.len(),
            symbols: symbols.iter().flatten().count(),
            edges: outgoing.iter().map(BTreeSet::len).sum(),
            skipped_files,
            unresolved_imports,
            ..IndexStats::default()
        };
        Self {
            files,
            symbols,
            by_key,
            by_file,
            outgoing,
            incoming,
            resolved_imports,
            file_imports,
            stats,
            diagnostics,
            ..Self::default()
        }
    }

    pub fn build_with_cache(
        root: &Path,
        cache_path: &Path,
        force_full: bool,
    ) -> Result<Self, String> {
        crate::refresh::build(root, cache_path, force_full)
    }

    pub fn load_cached(root: &Path, cache_path: &Path) -> Result<Self, String> {
        let root = root
            .canonicalize()
            .map_err(|error| format!("无法读取仓库根目录 {}: {error}", root.display()))?;
        let mut index = crate::cache::load(cache_path, &root)?
            .ok_or_else(|| format!("索引缓存不存在: {}", cache_path.display()))?;
        index.stats.cache_hit = true;
        index.stats.parsed_files = 0;
        index.stats.reused_files = index.files.len() + index.failed_files.len();
        index.stats.removed_files = 0;
        index.stats.elapsed_ms = 0;
        Ok(index)
    }

    pub fn refresh_from_disk(&mut self, root: &Path, cache_path: &Path) -> Result<(), String> {
        let root = root
            .canonicalize()
            .map_err(|error| format!("无法读取仓库根目录 {}: {error}", root.display()))?;
        crate::refresh::reload(self, &root, cache_path)
    }

    pub(crate) fn invalidate_fingerprint(&mut self) {
        self.fingerprint_cache = OnceLock::new();
    }

    pub fn graph_fingerprint(&self) -> String {
        self.fingerprint_cache
            .get_or_init(|| self.compute_graph_fingerprint())
            .clone()
    }

    fn compute_graph_fingerprint(&self) -> String {
        let mut order: Vec<usize> = self
            .symbols
            .iter()
            .enumerate()
            .filter_map(|(id, symbol)| symbol.as_ref().map(|_| id))
            .collect();
        order.sort_by(|left, right| {
            let left = self.symbols[*left].as_ref().expect("active symbol");
            let right = self.symbols[*right].as_ref().expect("active symbol");
            (
                &left.file,
                &left.name,
                left.line,
                &left.container,
                left.kind.as_str(),
            )
                .cmp(&(
                    &right.file,
                    &right.name,
                    right.line,
                    &right.container,
                    right.kind.as_str(),
                ))
        });
        let positions: HashMap<usize, usize> = order
            .iter()
            .enumerate()
            .map(|(position, id)| (*id, position))
            .collect();
        let mut hasher = Sha256::new();
        for id in &order {
            let symbol = self.symbols[*id].as_ref().expect("active symbol");
            hash_text(&mut hasher, &symbol.file);
            hash_text(&mut hasher, &symbol.name);
            hash_text(&mut hasher, symbol.kind.as_str());
            hasher.update((symbol.line as u64).to_le_bytes());
            hash_text(&mut hasher, symbol.container.as_deref().unwrap_or(""));
            hasher.update([u8::from(symbol.public), u8::from(symbol.default_export)]);
            for reference in &symbol.references {
                hash_text(&mut hasher, reference);
            }
            hasher.update([0]);
        }
        let mut edges = BTreeSet::new();
        for (source, targets) in self.outgoing.iter().enumerate() {
            if let Some(source_position) = positions.get(&source) {
                for target in targets {
                    if let Some(target_position) = positions.get(target) {
                        edges.insert((*source_position, *target_position));
                    }
                }
            }
        }
        hasher.update((edges.len() as u64).to_le_bytes());
        for (source, target) in edges {
            hasher.update((source as u64).to_le_bytes());
            hasher.update((target as u64).to_le_bytes());
        }
        hasher
            .finalize()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect()
    }

    pub fn query(&self, file: &str, name: &str, depth: usize) -> Result<ImpactReport, String> {
        if !(1..=2).contains(&depth) {
            return Err("查询深度仅支持 1 或 2".to_string());
        }
        let file = file.replace('\\', "/");
        let Some(matches) = self.by_key.get(&(file.clone(), name.to_string())) else {
            return Err(format!("未找到符号 {file}::{name}"));
        };
        if matches.len() != 1 {
            let locations = matches
                .iter()
                .map(|id| {
                    let symbol = self.symbols[*id].as_ref().expect("active symbol");
                    format!(
                        "{} ({})",
                        symbol.line,
                        symbol.container.as_deref().unwrap_or("顶层")
                    )
                })
                .collect::<Vec<_>>()
                .join(", ");
            return Err(format!(
                "符号 {file}::{name} 不唯一，请改用唯一名称；候选行: {locations}"
            ));
        }
        let start = matches[0];
        let target = self.symbols[start].as_ref().expect("active symbol").clone();
        let dependencies = self.walk(start, &self.outgoing, depth, &target);
        let dependents = self.walk(start, &self.incoming, depth, &target);
        let files = affected_files(&target, &dependents);
        Ok(ImpactReport {
            target,
            graph_fingerprint: self.graph_fingerprint(),
            dependencies,
            dependents,
            files,
            stats: self.stats,
            diagnostics: self.diagnostics.clone(),
        })
    }

    fn walk(
        &self,
        start: usize,
        adjacency: &[BTreeSet<usize>],
        max_depth: usize,
        target: &Symbol,
    ) -> Vec<Impact> {
        let mut seen = BTreeSet::from([start]);
        let mut queue = VecDeque::from([(start, 0usize)]);
        let mut result = Vec::new();
        while let Some((current, depth)) = queue.pop_front() {
            if depth == max_depth {
                continue;
            }
            for next in &adjacency[current] {
                if seen.insert(*next) {
                    let Some(symbol) = self.symbols[*next].as_ref().cloned() else {
                        continue;
                    };
                    let (high_risk, reasons) = risk(target, &symbol);
                    result.push(Impact {
                        symbol,
                        depth: depth + 1,
                        high_risk,
                        reasons,
                    });
                    queue.push_back((*next, depth + 1));
                }
            }
        }
        result.sort_by(|left, right| {
            left.depth
                .cmp(&right.depth)
                .then_with(|| left.symbol.file.cmp(&right.symbol.file))
                .then_with(|| left.symbol.line.cmp(&right.symbol.line))
                .then_with(|| left.symbol.name.cmp(&right.symbol.name))
        });
        result
    }
}

fn hash_text(hasher: &mut Sha256, text: &str) {
    hasher.update((text.len() as u64).to_le_bytes());
    hasher.update(text.as_bytes());
}

pub(crate) fn resolve_reference(
    source: &Symbol,
    reference: &str,
    imports: &[ResolvedImport],
    by_key: &HashMap<(String, String), Vec<usize>>,
    by_file: &HashMap<String, Vec<usize>>,
    symbols: &[Option<Symbol>],
) -> Option<usize> {
    if let Some(target) = unique_symbol(by_key, by_file, symbols, &source.file, reference, false) {
        return Some(target);
    }
    for prefix in ["self::", "Self::", "self.", "this."] {
        if let Some(member) = reference.strip_prefix(prefix) {
            return unique_symbol(by_key, by_file, symbols, &source.file, member, false);
        }
    }
    for separator in ["::", "."] {
        if let Some((qualifier, member)) = reference.split_once(separator) {
            if by_key.contains_key(&(source.file.clone(), qualifier.to_string())) {
                return unique_symbol(by_key, by_file, symbols, &source.file, member, false);
            }
        }
    }
    for import in imports {
        let imported_name = if reference == import.local {
            Some(import.imported.as_str())
        } else {
            ["::", "."].iter().find_map(|separator| {
                reference
                    .strip_prefix(&import.local)
                    .and_then(|rest| rest.strip_prefix(separator))
                    .and_then(|rest| rest.rsplit(separator).next())
            })
        };
        let Some(imported_name) = imported_name else {
            continue;
        };
        for file in &import.target_files {
            let use_default = import.imported == "default";
            let target_name = if use_default { "" } else { imported_name };
            if let Some(target) =
                unique_symbol(by_key, by_file, symbols, file, target_name, use_default)
            {
                return Some(target);
            }
        }
    }
    None
}

fn unique_symbol(
    by_key: &HashMap<(String, String), Vec<usize>>,
    by_file: &HashMap<String, Vec<usize>>,
    symbols: &[Option<Symbol>],
    file: &str,
    name: &str,
    default_export: bool,
) -> Option<usize> {
    if default_export {
        let mut defaults = by_file.get(file)?.iter().copied().filter(|id| {
            symbols[*id]
                .as_ref()
                .is_some_and(|symbol| symbol.default_export)
        });
        return defaults.next().filter(|_| defaults.next().is_none());
    }
    let matches = by_key.get(&(file.to_string(), name.to_string()))?;
    (matches.len() == 1).then_some(matches[0])
}

fn risk(target: &Symbol, symbol: &Symbol) -> (bool, Vec<String>) {
    let mut reasons = Vec::new();
    if target.public && target.file != symbol.file {
        reasons.push("公开 API 被跨文件使用".to_string());
    }
    if module_of(&target.file) != module_of(&symbol.file) {
        reasons.push("跨模块".to_string());
    }
    if symbol.public && target.file != symbol.file {
        reasons.push("受影响符号也是公开 API".to_string());
    }
    reasons.dedup();
    (!reasons.is_empty(), reasons)
}

fn affected_files(target: &Symbol, dependents: &[Impact]) -> Vec<FileImpact> {
    let cross_module = dependents
        .iter()
        .any(|item| module_of(&target.file) != module_of(&item.symbol.file));
    let mut target_reasons = Vec::new();
    if target.public {
        target_reasons.push("公开 API".to_string());
    }
    if cross_module {
        target_reasons.push("存在跨模块反向影响".to_string());
    }
    let mut files = vec![FileImpact {
        file: target.file.clone(),
        relation: Relation::Modified,
        high_risk: !target_reasons.is_empty(),
        reasons: target_reasons,
        symbols: vec![target.name.clone()],
    }];
    let mut grouped: BTreeMap<String, (usize, BTreeSet<String>, BTreeSet<String>)> =
        BTreeMap::new();
    for impact in dependents {
        let entry = grouped
            .entry(impact.symbol.file.clone())
            .or_insert_with(|| (impact.depth, BTreeSet::new(), BTreeSet::new()));
        entry.0 = entry.0.min(impact.depth);
        entry.1.insert(impact.symbol.name.clone());
        entry.2.extend(impact.reasons.iter().cloned());
    }
    files.extend(
        grouped
            .into_iter()
            .map(|(file, (depth, symbols, reasons))| FileImpact {
                file,
                relation: if depth == 1 {
                    Relation::Direct
                } else {
                    Relation::Indirect
                },
                high_risk: !reasons.is_empty(),
                reasons: reasons.into_iter().collect(),
                symbols: symbols.into_iter().collect(),
            }),
    );
    files
}

fn module_of(file: &str) -> &str {
    file.rsplit_once('/').map_or("", |(parent, _)| parent)
}

pub(crate) fn import_candidates(
    importer: &str,
    import: &Import,
    files: &BTreeSet<String>,
    python_modules: &HashMap<String, Vec<String>>,
) -> Vec<String> {
    if importer.ends_with(".rs") {
        return rust_import_candidates(importer, import, files);
    }
    if importer.ends_with(".ts") || importer.ends_with(".tsx") || importer.ends_with(".vue") {
        if !import.source.starts_with('.') {
            return Vec::new();
        }
        let base = join_relative(&parent(importer), &import.source);
        return existing_candidates(&base, &["ts", "tsx", "vue"], files);
    }
    if importer.ends_with(".py") {
        return python_import_candidates(importer, import, files, python_modules);
    }
    Vec::new()
}

fn rust_import_candidates(
    importer: &str,
    import: &Import,
    files: &BTreeSet<String>,
) -> Vec<String> {
    let mut bases = Vec::new();
    if let Some(module) = import.source.strip_prefix("mod ") {
        let directory = parent(importer);
        bases.push(join_relative(&directory, module));
        let stem = Path::new(importer)
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or("");
        if !matches!(stem, "lib" | "main" | "mod") {
            bases.push(join_relative(&format!("{directory}/{stem}"), module));
        }
    } else if import.source == "crate" || import.source.starts_with("crate::") {
        let root = rust_crate_root(importer);
        let suffix = import
            .source
            .strip_prefix("crate")
            .unwrap_or("")
            .trim_start_matches("::");
        if !suffix.is_empty() {
            bases.push(join_relative(&root, &suffix.replace("::", "/")));
        }
    } else if import.source.starts_with("self::") || import.source.starts_with("super::") {
        let mut directory = parent(importer);
        let mut rest = import.source.as_str();
        while let Some(next) = rest.strip_prefix("super::") {
            directory = parent(&directory);
            rest = next;
        }
        rest = rest.strip_prefix("self::").unwrap_or(rest);
        bases.push(join_relative(&directory, &rest.replace("::", "/")));
    }

    let mut candidates = Vec::new();
    for base in bases {
        let submodule = format!("{base}/{}", import.imported);
        candidates.extend(existing_candidates(&submodule, &["rs"], files));
        candidates.extend(existing_candidates(&base, &["rs"], files));
    }
    dedup(candidates)
}

fn rust_crate_root(file: &str) -> String {
    let components: Vec<&str> = file.split('/').collect();
    if let Some(index) = components.iter().rposition(|component| *component == "src") {
        components[..=index].join("/")
    } else {
        parent(file)
    }
}

fn python_import_candidates(
    importer: &str,
    import: &Import,
    files: &BTreeSet<String>,
    python_modules: &HashMap<String, Vec<String>>,
) -> Vec<String> {
    let mut candidates = Vec::new();
    let mut source_bases = Vec::new();
    if import.source.starts_with('.') {
        let dots = import.source.chars().take_while(|ch| *ch == '.').count();
        let mut directory = parent(importer);
        for _ in 1..dots {
            directory = parent(&directory);
        }
        let suffix = import.source[dots..].replace('.', "/");
        let base = if suffix.is_empty() {
            directory
        } else {
            join_relative(&directory, &suffix)
        };
        source_bases.push(base);
    } else {
        if let Some(paths) = python_modules.get(&import.source) {
            candidates.extend(paths.iter().cloned());
        }
        let local = join_relative(&parent(importer), &import.source.replace('.', "/"));
        source_bases.push(local);
    }
    for base in source_bases {
        candidates.extend(existing_candidates(&base, &["py"], files));
        if import.imported != "*" {
            let submodule = format!("{base}/{}", import.imported);
            candidates.extend(existing_candidates(&submodule, &["py"], files));
        }
    }
    dedup(candidates)
}

pub(crate) fn python_module_map(files: &BTreeSet<String>) -> HashMap<String, Vec<String>> {
    let mut modules: HashMap<String, Vec<String>> = HashMap::new();
    for file in files.iter().filter(|file| file.ends_with(".py")) {
        let mut base = file.trim_end_matches(".py").to_string();
        if base.ends_with("/__init__") {
            base.truncate(base.len() - "/__init__".len());
        }
        let dotted = base.replace('/', ".");
        modules.entry(dotted).or_default().push(file.clone());
        if let Some(index) = base.rfind("/src/") {
            let suffix = base[index + 5..].replace('/', ".");
            modules.entry(suffix).or_default().push(file.clone());
        } else if let Some(suffix) = base.strip_prefix("src/") {
            modules
                .entry(suffix.replace('/', "."))
                .or_default()
                .push(file.clone());
        }
    }
    modules
}

fn existing_candidates(base: &str, extensions: &[&str], files: &BTreeSet<String>) -> Vec<String> {
    let normalized = normalize_relative(base);
    let mut candidates = Vec::new();
    if extensions
        .iter()
        .any(|extension| normalized.ends_with(&format!(".{extension}")))
    {
        candidates.push(normalized.clone());
    } else {
        for extension in extensions {
            candidates.push(format!("{normalized}.{extension}"));
        }
        if extensions == ["rs"] {
            candidates.push(format!("{normalized}/mod.rs"));
        } else if extensions == ["py"] {
            candidates.push(format!("{normalized}/__init__.py"));
        } else {
            for extension in extensions {
                candidates.push(format!("{normalized}/index.{extension}"));
            }
        }
    }
    candidates
        .into_iter()
        .filter(|path| files.contains(path))
        .collect()
}

pub(crate) fn is_local_import(importer: &str, import: &Import) -> bool {
    if importer.ends_with(".rs") {
        import.source.starts_with("mod ")
            || import.source == "crate"
            || import.source.starts_with("crate::")
            || import.source.starts_with("self::")
            || import.source.starts_with("super::")
    } else {
        import.source.starts_with('.')
    }
}

fn parent(path: &str) -> String {
    path.rsplit_once('/')
        .map_or(String::new(), |(parent, _)| parent.to_string())
}

fn join_relative(base: &str, relative: &str) -> String {
    normalize_relative(&format!("{base}/{relative}"))
}

fn normalize_relative(path: &str) -> String {
    let normalized = path.replace('\\', "/");
    let mut components = Vec::new();
    for component in normalized.split('/') {
        match component {
            "" | "." => {}
            ".." => {
                components.pop();
            }
            value => components.push(value),
        }
    }
    components.join("/")
}

fn dedup(paths: Vec<String>) -> Vec<String> {
    paths
        .into_iter()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

pub(crate) fn supported_path(path: &Path) -> bool {
    matches!(
        path.extension().and_then(|extension| extension.to_str()),
        Some("rs" | "ts" | "tsx" | "vue" | "py")
    )
}

pub(crate) fn is_ignored(entry: &DirEntry) -> bool {
    if !entry.file_type().is_dir() {
        return false;
    }
    let Some(name) = entry.file_name().to_str() else {
        return true;
    };
    (entry.depth() > 0 && name.starts_with('.'))
        || name.starts_with("target-")
        || name.starts_with("target_")
        || matches!(
            name,
            "target"
                | "marguerite_build_target"
                | "_archive"
                | "node_modules"
                | "dist"
                | "build"
                | "out"
                | "artifacts"
                | "coverage"
                | "deliverables"
                | "resources"
                | "docs"
                | "third_party"
                | "venv"
                | "test-results"
                | "playwright-report"
                | "__pycache__"
        )
}
