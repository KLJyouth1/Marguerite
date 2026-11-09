use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use walkdir::WalkDir;

use crate::cache::{self, CachedFailure, FileMetadata};
use crate::graph::{
    import_candidates, is_ignored, is_local_import, python_module_map, resolve_reference,
    supported_path, ImpactIndex, ResolvedImport,
};
use crate::{parse_source, Import, ParsedFile};

#[derive(Default)]
struct RefreshOutcome {
    parsed_files: usize,
    reused_files: usize,
    removed_files: usize,
    dirty: bool,
}

pub(crate) fn build(
    root: &Path,
    cache_path: &Path,
    force_full: bool,
) -> Result<ImpactIndex, String> {
    let started = Instant::now();
    let root = root
        .canonicalize()
        .map_err(|error| format!("无法读取仓库根目录 {}: {error}", root.display()))?;
    if !root.is_dir() {
        return Err(format!("仓库根路径不是目录: {}", root.display()));
    }

    let (mut index, cache_hit, load_warning) = if force_full {
        (ImpactIndex::default(), false, None)
    } else {
        match cache::load(cache_path, &root) {
            Ok(Some(index)) => (index, true, None),
            Ok(None) => (ImpactIndex::default(), false, None),
            Err(error) => (
                ImpactIndex::default(),
                false,
                Some(format!("缓存不可用，已全量重建: {error}")),
            ),
        }
    };
    let paths = collect_paths(&root)?;
    let outcome = refresh(&mut index, &root, &paths, cache_hit)?;
    if index.files.is_empty() {
        return Err("没有可索引的 Rust / TypeScript / Vue / Python 文件".to_string());
    }
    index.stats.cache_hit = cache_hit;
    index.stats.parsed_files = outcome.parsed_files;
    index.stats.reused_files = outcome.reused_files;
    index.stats.removed_files = outcome.removed_files;
    if let Some(warning) = load_warning {
        index.diagnostics.insert(0, warning);
    }

    if outcome.dirty {
        index.invalidate_fingerprint();
    }
    if outcome.dirty || !cache_hit {
        cache::save(cache_path, &root, &index)?;
    }
    index.stats.elapsed_ms = started.elapsed().as_millis().min(u128::from(u64::MAX)) as u64;
    Ok(index)
}

pub(crate) fn reload(
    index: &mut ImpactIndex,
    root: &Path,
    cache_path: &Path,
) -> Result<(), String> {
    let started = Instant::now();
    let paths = collect_paths(root)?;
    let outcome = refresh(index, root, &paths, true)?;
    index.stats.cache_hit = true;
    index.stats.parsed_files = outcome.parsed_files;
    index.stats.reused_files = outcome.reused_files;
    index.stats.removed_files = outcome.removed_files;
    if outcome.dirty {
        index.invalidate_fingerprint();
        cache::save(cache_path, root, index)?;
    }
    index.stats.elapsed_ms = started.elapsed().as_millis().min(u128::from(u64::MAX)) as u64;
    Ok(())
}

fn collect_paths(root: &Path) -> Result<Vec<PathBuf>, String> {
    let mut paths = Vec::new();
    for entry in WalkDir::new(root)
        .follow_links(false)
        .into_iter()
        .filter_entry(|entry| !is_ignored(entry))
    {
        let entry = entry.map_err(|error| format!("遍历仓库失败: {error}"))?;
        if entry.file_type().is_file() && supported_path(entry.path()) {
            paths.push(entry.into_path());
        }
    }
    paths.sort();
    Ok(paths)
}

fn refresh(
    index: &mut ImpactIndex,
    root: &Path,
    paths: &[PathBuf],
    cache_hit: bool,
) -> Result<RefreshOutcome, String> {
    let mut outcome = RefreshOutcome::default();
    let current_paths: BTreeSet<String> = paths
        .iter()
        .map(|path| relative_path(root, path))
        .collect::<Result<_, _>>()?;
    let removed_files: BTreeSet<String> = index.files.difference(&current_paths).cloned().collect();
    outcome.removed_files = removed_files.len();
    let mut changed_files = removed_files;
    let old_failed = index.failed_files.clone();
    outcome.dirty =
        !changed_files.is_empty() || old_failed.keys().any(|path| !current_paths.contains(path));

    let mut new_metadata = HashMap::new();
    let mut new_failed = BTreeMap::new();
    let mut new_parsed = BTreeMap::new();
    for path in paths {
        let relative = relative_path(root, path)?;
        let mut metadata = FileMetadata::from_path(path)?;
        let old_success = index.file_metadata.get(&relative).cloned();
        let old_failure = index.failed_files.get(&relative).cloned();
        if cache_hit {
            if let Some(cached) = old_success.as_ref() {
                if cached.same_location(&metadata) {
                    new_metadata.insert(relative.clone(), cached.clone());
                    outcome.reused_files += 1;
                    continue;
                }
            }
            if let Some(cached) = old_failure.as_ref() {
                if cached.metadata.same_location(&metadata) {
                    new_failed.insert(relative.clone(), cached.clone());
                    outcome.reused_files += 1;
                    continue;
                }
            }
        }

        outcome.dirty = true;
        let source = match fs::read_to_string(path) {
            Ok(source) => source,
            Err(error) => {
                if old_success.is_some() {
                    changed_files.insert(relative.clone());
                }
                new_failed.insert(
                    relative.clone(),
                    CachedFailure {
                        metadata,
                        error: format!("读取 UTF-8 源码失败: {error}"),
                    },
                );
                continue;
            }
        };
        metadata.sha256 = cache::content_hash(&source);
        if let Some(cached) = old_success {
            if cached.sha256 == metadata.sha256 {
                new_metadata.insert(relative.clone(), metadata);
                outcome.reused_files += 1;
                continue;
            }
        }
        if let Some(cached) = old_failure {
            if cached.metadata.sha256 == metadata.sha256 {
                new_failed.insert(
                    relative.clone(),
                    CachedFailure {
                        metadata,
                        error: cached.error,
                    },
                );
                outcome.reused_files += 1;
                continue;
            }
        }

        match parse_source(&relative, &source) {
            Ok(parsed) => {
                new_metadata.insert(relative.clone(), metadata);
                new_parsed.insert(relative.clone(), parsed);
                changed_files.insert(relative);
                outcome.parsed_files += 1;
            }
            Err(error) => {
                if index.file_metadata.contains_key(&relative) {
                    changed_files.insert(relative.clone());
                }
                new_failed.insert(relative, CachedFailure { metadata, error });
            }
        }
    }

    index.files = new_metadata.keys().cloned().collect();
    index.file_metadata = new_metadata;
    index.failed_files = new_failed;
    index
        .file_imports
        .retain(|path, _| index.files.contains(path));
    for (path, parsed) in &new_parsed {
        index
            .file_imports
            .insert(path.clone(), parsed.imports.clone());
    }

    if outcome.dirty {
        let old_resolved = index.resolved_imports.clone();
        let (new_resolved, unresolved_imports, import_diagnostics) =
            resolve_imports(&index.files, &index.file_imports);
        let mut affected_files = changed_files.clone();
        for (file, imports) in &old_resolved {
            if imports.iter().any(|import| {
                import
                    .target_files
                    .iter()
                    .any(|target| changed_files.contains(target))
            }) || new_resolved.get(file) != Some(imports)
            {
                affected_files.insert(file.clone());
            }
        }
        for (file, imports) in &new_resolved {
            if old_resolved.get(file) != Some(imports) {
                affected_files.insert(file.clone());
            }
        }
        index.resolved_imports = new_resolved;
        relink_graph(index, &changed_files, &affected_files, new_parsed);
        index.stats.unresolved_imports = unresolved_imports;
        index.diagnostics = index
            .failed_files
            .iter()
            .map(|(path, failure)| format!("{path}: {}", failure.error))
            .chain(import_diagnostics)
            .collect();
    }

    index.stats.files = index.files.len();
    index.stats.symbols = index.symbols.iter().flatten().count();
    index.stats.edges = index.outgoing.iter().map(BTreeSet::len).sum();
    index.stats.skipped_files = index.failed_files.len();
    Ok(outcome)
}

fn resolve_imports(
    files: &BTreeSet<String>,
    file_imports: &HashMap<String, Vec<Import>>,
) -> (HashMap<String, Vec<ResolvedImport>>, usize, Vec<String>) {
    let python_modules = python_module_map(files);
    let mut resolved_imports = HashMap::new();
    let mut unresolved_imports = 0usize;
    let mut diagnostics = Vec::new();
    let ordered: BTreeMap<_, _> = file_imports.iter().collect();
    for (file, imports) in ordered {
        let mut resolved = Vec::new();
        for import in imports {
            let target_files = import_candidates(file, import, files, &python_modules);
            if target_files.is_empty() {
                if is_local_import(file, import) {
                    unresolved_imports += 1;
                    diagnostics.push(format!(
                        "{file}: 未解析本地导入 {}（{}）",
                        import.local, import.source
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
        resolved_imports.insert(file.clone(), resolved);
    }
    (resolved_imports, unresolved_imports, diagnostics)
}

fn relink_graph(
    index: &mut ImpactIndex,
    changed_files: &BTreeSet<String>,
    affected_files: &BTreeSet<String>,
    new_parsed: BTreeMap<String, ParsedFile>,
) {
    let mut affected_ids = BTreeSet::new();
    for file in affected_files {
        if let Some(ids) = index.by_file.get(file) {
            affected_ids.extend(ids.iter().copied());
        }
    }
    for id in &affected_ids {
        clear_outgoing(index, *id);
    }
    for file in changed_files {
        remove_file_symbols(index, file);
    }
    for parsed in new_parsed.into_values() {
        for symbol in parsed.symbols {
            let id = index.symbols.len();
            index
                .by_key
                .entry((symbol.file.clone(), symbol.name.clone()))
                .or_default()
                .push(id);
            index
                .by_file
                .entry(symbol.file.clone())
                .or_default()
                .push(id);
            index.symbols.push(Some(symbol));
            index.outgoing.push(BTreeSet::new());
            index.incoming.push(BTreeSet::new());
        }
    }

    let mut relink_ids = affected_ids;
    for file in affected_files {
        if let Some(ids) = index.by_file.get(file) {
            relink_ids.extend(ids.iter().copied());
        }
    }
    for id in relink_ids {
        if index.symbols[id].is_some() {
            relink_source(index, id);
        }
    }
}

fn clear_outgoing(index: &mut ImpactIndex, source: usize) {
    for target in std::mem::take(&mut index.outgoing[source]) {
        if let Some(incoming) = index.incoming.get_mut(target) {
            incoming.remove(&source);
        }
    }
}

fn remove_file_symbols(index: &mut ImpactIndex, file: &str) {
    let ids = index.by_file.remove(file).unwrap_or_default();
    for id in ids {
        clear_outgoing(index, id);
        for source in std::mem::take(&mut index.incoming[id]) {
            if let Some(outgoing) = index.outgoing.get_mut(source) {
                outgoing.remove(&id);
            }
        }
        if let Some(symbol) = index.symbols[id].take() {
            let key = (symbol.file.clone(), symbol.name.clone());
            if let Some(matches) = index.by_key.get_mut(&key) {
                matches.retain(|candidate| *candidate != id);
                if matches.is_empty() {
                    index.by_key.remove(&key);
                }
            }
        }
    }
}

fn relink_source(index: &mut ImpactIndex, source_id: usize) {
    let symbol = index.symbols[source_id]
        .as_ref()
        .expect("active symbol")
        .clone();
    let empty = Vec::new();
    let imports = index.resolved_imports.get(&symbol.file).unwrap_or(&empty);
    let mut targets = BTreeSet::new();
    for reference in &symbol.references {
        if let Some(target) = resolve_reference(
            &symbol,
            reference,
            imports,
            &index.by_key,
            &index.by_file,
            &index.symbols,
        ) {
            if target != source_id {
                targets.insert(target);
            }
        }
    }
    for target in &targets {
        index.incoming[*target].insert(source_id);
    }
    index.outgoing[source_id] = targets;
}

fn relative_path(root: &Path, path: &Path) -> Result<String, String> {
    Ok(path
        .strip_prefix(root)
        .map_err(|error| format!("计算相对路径失败 {}: {error}", path.display()))?
        .to_string_lossy()
        .replace('\\', "/"))
}
