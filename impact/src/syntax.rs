use std::collections::BTreeSet;

use tree_sitter::{Node, Parser};

use crate::{Import, ParsedFile, Symbol, SymbolKind};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Language {
    Rust,
    TypeScript,
    Tsx,
    Python,
}

pub fn parse_source(path: &str, source: &str) -> Result<ParsedFile, String> {
    let normalized_path = path.replace('\\', "/");
    let (language, prepared) = if normalized_path.ends_with(".rs") {
        (Language::Rust, source.to_string())
    } else if normalized_path.ends_with(".ts") {
        (Language::TypeScript, source.to_string())
    } else if normalized_path.ends_with(".tsx") {
        (Language::Tsx, source.to_string())
    } else if normalized_path.ends_with(".py") {
        (Language::Python, source.to_string())
    } else if normalized_path.ends_with(".vue") {
        (Language::TypeScript, extract_vue_scripts(source)?)
    } else {
        return Err(format!("不支持的文件类型: {normalized_path}"));
    };

    let mut parser = Parser::new();
    match language {
        Language::Rust => parser.set_language(&tree_sitter_rust::LANGUAGE.into()),
        Language::TypeScript => {
            parser.set_language(&tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into())
        }
        Language::Tsx => parser.set_language(&tree_sitter_typescript::LANGUAGE_TSX.into()),
        Language::Python => parser.set_language(&tree_sitter_python::LANGUAGE.into()),
    }
    .map_err(|error| format!("设置 tree-sitter 语言失败: {error}"))?;
    let tree = parser
        .parse(&prepared, None)
        .ok_or_else(|| "tree-sitter 解析未返回语法树".to_string())?;
    if tree.root_node().has_error() {
        return Err("源码包含 tree-sitter 语法错误".to_string());
    }

    let mut extractor = Extractor {
        path: &normalized_path,
        source: &prepared,
        language,
        symbols: Vec::new(),
        imports: Vec::new(),
    };
    extractor.visit(tree.root_node(), None);
    Ok(ParsedFile {
        path: normalized_path.clone(),
        symbols: extractor.symbols,
        imports: extractor.imports,
    })
}

struct Extractor<'a> {
    path: &'a str,
    source: &'a str,
    language: Language,
    symbols: Vec<Symbol>,
    imports: Vec<Import>,
}

impl Extractor<'_> {
    fn visit(&mut self, node: Node, container: Option<&str>) {
        if self.extract_import(node) {
            return;
        }

        let mut next_container = container.map(str::to_string);
        if node.kind() == "impl_item" {
            next_container = node
                .child_by_field_name("type")
                .map(|child| node_text(child, self.source));
        }

        if is_symbol_node(node) {
            if let Some(name_node) = node.child_by_field_name("name") {
                let name = node_text(name_node, self.source);
                if !name.is_empty() {
                    let mut references = BTreeSet::new();
                    collect_references(node, node, self.source, &mut references);
                    let (public, default_export) =
                        visibility(node, self.language, &name, self.source);
                    let kind = symbol_kind(node, self.language, container);
                    self.symbols.push(Symbol {
                        file: self.path.to_string(),
                        name: name.clone(),
                        kind,
                        line: name_node.start_position().row + 1,
                        container: container.map(str::to_string),
                        public,
                        default_export,
                        references,
                    });
                    next_container = match kind {
                        SymbolKind::Class | SymbolKind::Interface | SymbolKind::Trait => Some(name),
                        SymbolKind::Function | SymbolKind::Method => None,
                        _ => next_container,
                    };
                }
            }
        }

        let mut cursor = node.walk();
        for child in node.children(&mut cursor) {
            self.visit(child, next_container.as_deref());
        }
    }

    fn extract_import(&mut self, node: Node) -> bool {
        let raw = match (self.language, node.kind()) {
            (Language::Rust, "use_declaration") => node_text(node, self.source),
            (Language::Rust, "mod_item") if node.child_by_field_name("body").is_none() => {
                let Some(name) = node.child_by_field_name("name") else {
                    return false;
                };
                let name = node_text(name, self.source);
                self.imports.push(Import {
                    source: format!("mod {name}"),
                    imported: name.clone(),
                    local: name,
                });
                return true;
            }
            (Language::TypeScript | Language::Tsx, "import_statement") => {
                self.extract_typescript_import(node);
                return true;
            }
            (Language::Python, "import_statement" | "import_from_statement") => {
                self.extract_python_import(node);
                return true;
            }
            _ => return false,
        };
        self.imports.extend(parse_rust_use(&raw));
        true
    }

    fn extract_typescript_import(&mut self, node: Node) {
        let Some(source_node) = node.child_by_field_name("source") else {
            return;
        };
        let source = unquote(&node_text(source_node, self.source));
        let raw = node_text(node, self.source);
        let prefix = &raw[..source_node.start_byte().saturating_sub(node.start_byte())];
        let clause = prefix.trim().trim_start_matches("import").trim();
        let clause = clause.strip_suffix("from").unwrap_or(clause).trim();
        if clause.is_empty() {
            return;
        }

        if let (Some(open), Some(close)) = (clause.find('{'), clause.rfind('}')) {
            let before = clause[..open].trim().trim_end_matches(',').trim();
            if !before.is_empty() {
                self.imports.push(Import {
                    source: source.clone(),
                    imported: "default".to_string(),
                    local: before.to_string(),
                });
            }
            for item in split_top_level(&clause[open + 1..close]) {
                let item = item.trim().trim_start_matches("type ").trim();
                if item.is_empty() {
                    continue;
                }
                let (imported, local) = alias(item);
                self.imports.push(Import {
                    source: source.clone(),
                    imported,
                    local,
                });
            }
            let after = clause[close + 1..].trim().trim_start_matches(',').trim();
            if let Some(local) = after.strip_prefix("* as ") {
                self.imports.push(Import {
                    source,
                    imported: "*".to_string(),
                    local: local.trim().to_string(),
                });
            }
        } else if let Some(local) = clause.strip_prefix("* as ") {
            self.imports.push(Import {
                source,
                imported: "*".to_string(),
                local: local.trim().to_string(),
            });
        } else {
            self.imports.push(Import {
                source,
                imported: "default".to_string(),
                local: clause.trim_end_matches(',').trim().to_string(),
            });
        }
    }

    fn extract_python_import(&mut self, node: Node) {
        let raw = node_text(node, self.source);
        let raw = raw.trim();
        if let Some(rest) = raw.strip_prefix("from ") {
            let Some((source, names)) = rest.split_once(" import ") else {
                return;
            };
            for item in split_top_level(names.trim().trim_matches(['(', ')'])) {
                let (imported, local) = alias(item.trim());
                if !imported.is_empty() {
                    self.imports.push(Import {
                        source: source.trim().to_string(),
                        imported,
                        local,
                    });
                }
            }
        } else if let Some(names) = raw.strip_prefix("import ") {
            for item in split_top_level(names) {
                let item = item.trim();
                let (module, local) = if let Some((module, alias)) = item.split_once(" as ") {
                    (module.trim(), alias.trim().to_string())
                } else {
                    (item, item.to_string())
                };
                let imported = module.rsplit('.').next().unwrap_or(module).to_string();
                self.imports.push(Import {
                    source: module.to_string(),
                    imported,
                    local,
                });
            }
        }
    }
}

fn is_symbol_node(node: Node) -> bool {
    match node.kind() {
        "function_item"
        | "function_signature_item"
        | "struct_item"
        | "enum_item"
        | "trait_item"
        | "type_item"
        | "function_declaration"
        | "class_declaration"
        | "interface_declaration"
        | "type_alias_declaration"
        | "method_definition"
        | "method_signature"
        | "function_signature"
        | "function_definition"
        | "class_definition" => true,
        "variable_declarator" => node
            .child_by_field_name("value")
            .is_some_and(|value| matches!(value.kind(), "arrow_function" | "function_expression")),
        _ => false,
    }
}

fn symbol_kind(node: Node, language: Language, container: Option<&str>) -> SymbolKind {
    match node.kind() {
        "function_item" | "function_signature_item" | "function_definition"
            if container.is_some() =>
        {
            SymbolKind::Method
        }
        "function_item"
        | "function_signature_item"
        | "function_definition"
        | "function_declaration"
        | "function_signature"
        | "variable_declarator" => SymbolKind::Function,
        "method_definition" | "method_signature" => SymbolKind::Method,
        "struct_item" => SymbolKind::Struct,
        "class_definition" | "class_declaration" => SymbolKind::Class,
        "interface_declaration" => SymbolKind::Interface,
        "trait_item" => SymbolKind::Trait,
        "enum_item" => SymbolKind::Enum,
        "type_item" | "type_alias_declaration" => SymbolKind::Type,
        _ if language == Language::Python && container.is_some() => SymbolKind::Method,
        _ => SymbolKind::Function,
    }
}

fn visibility(node: Node, language: Language, name: &str, source: &str) -> (bool, bool) {
    match language {
        Language::Rust => {
            let public = node.children(&mut node.walk()).any(|child| {
                child.kind() == "visibility_modifier" && node_text(child, source).starts_with("pub")
            });
            (public, false)
        }
        Language::Python => (!name.starts_with('_'), false),
        Language::TypeScript | Language::Tsx => {
            let mut current = Some(node);
            let mut public = false;
            let mut default_export = false;
            while let Some(item) = current {
                if item.kind() == "export_statement" {
                    public = true;
                    default_export = node_text(item, source)
                        .trim_start()
                        .starts_with("export default");
                    break;
                }
                if matches!(item.kind(), "statement_block" | "program" | "class_body") {
                    break;
                }
                current = item.parent();
            }
            (public, default_export)
        }
    }
}

fn collect_references(node: Node, root: Node, source: &str, references: &mut BTreeSet<String>) {
    if node.id() != root.id() && is_symbol_node(node) {
        return;
    }
    if matches!(
        node.kind(),
        "use_declaration" | "import_statement" | "import_from_statement"
    ) {
        return;
    }

    let is_qualified_terminal = matches!(node.kind(), "identifier" | "type_identifier")
        && node.parent().is_some_and(|parent| match parent.kind() {
            "scoped_identifier" | "scoped_type_identifier" => parent
                .child_by_field_name("name")
                .is_some_and(|name| name.id() == node.id()),
            "attribute" => parent
                .child_by_field_name("attribute")
                .is_some_and(|name| name.id() == node.id()),
            _ => false,
        });
    let reference = if is_qualified_terminal {
        None
    } else {
        match node.kind() {
            "identifier"
            | "type_identifier"
            | "shorthand_property_identifier"
            | "shorthand_property_identifier_pattern"
            | "scoped_identifier"
            | "scoped_type_identifier"
            | "member_expression"
            | "field_expression"
            | "attribute" => Some(node_text(node, source)),
            _ => None,
        }
    };
    if let Some(reference) = reference {
        if usable_reference(&reference) {
            references.insert(reference);
        }
    }

    let name_node = if node.id() == root.id() {
        root.child_by_field_name("name")
    } else {
        None
    };
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        if name_node.is_some_and(|name| name.id() == child.id()) {
            continue;
        }
        collect_references(child, root, source, references);
    }
}

fn usable_reference(reference: &str) -> bool {
    !reference.is_empty()
        && reference.len() <= 300
        && !reference.chars().any(char::is_whitespace)
        && reference
            .chars()
            .all(|ch| ch.is_alphanumeric() || matches!(ch, '_' | ':' | '.' | '$'))
}

fn parse_rust_use(raw: &str) -> Vec<Import> {
    let Some(raw) = raw.trim().strip_prefix("use ") else {
        return Vec::new();
    };
    let raw = raw
        .trim()
        .trim_end_matches(';')
        .replace(" :: ", "::")
        .replace(" ::", "::")
        .replace(":: ", "::");
    let mut imports = Vec::new();
    for path in expand_braces(&raw) {
        let path = path.trim();
        let (path, local_alias) = path
            .split_once(" as ")
            .map_or((path, None), |(path, alias)| (path, Some(alias.trim())));
        let mut segments: Vec<&str> = path.split("::").filter(|part| !part.is_empty()).collect();
        let Some(mut imported) = segments.pop() else {
            continue;
        };
        if imported == "self" {
            let Some(parent) = segments.pop() else {
                continue;
            };
            imported = parent;
        }
        let local = local_alias.unwrap_or(imported).to_string();
        imports.push(Import {
            source: segments.join("::"),
            imported: imported.to_string(),
            local,
        });
    }
    imports
}

fn expand_braces(raw: &str) -> Vec<String> {
    let Some(open) = raw.find('{') else {
        return vec![raw.trim().to_string()];
    };
    let mut depth = 0usize;
    let mut close = None;
    for (index, ch) in raw.char_indices().skip(open) {
        match ch {
            '{' => depth += 1,
            '}' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    close = Some(index);
                    break;
                }
            }
            _ => {}
        }
    }
    let Some(close) = close else {
        return Vec::new();
    };
    let prefix = raw[..open].trim();
    let suffix = raw[close + 1..].trim();
    let mut paths = Vec::new();
    for item in split_top_level(&raw[open + 1..close]) {
        for expanded in expand_braces(item) {
            paths.push(format!("{prefix}{expanded}{suffix}"));
        }
    }
    paths
}

fn split_top_level(raw: &str) -> Vec<&str> {
    let mut result = Vec::new();
    let mut depth = 0usize;
    let mut start = 0usize;
    for (index, ch) in raw.char_indices() {
        match ch {
            '{' | '(' | '[' => depth += 1,
            '}' | ')' | ']' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                result.push(raw[start..index].trim());
                start = index + 1;
            }
            _ => {}
        }
    }
    result.push(raw[start..].trim());
    result.into_iter().filter(|item| !item.is_empty()).collect()
}

fn alias(raw: &str) -> (String, String) {
    raw.split_once(" as ").map_or_else(
        || (raw.trim().to_string(), raw.trim().to_string()),
        |(imported, local)| (imported.trim().to_string(), local.trim().to_string()),
    )
}

fn unquote(raw: &str) -> String {
    raw.trim().trim_matches(['\'', '"']).to_string()
}

fn node_text(node: Node, source: &str) -> String {
    node.utf8_text(source.as_bytes()).unwrap_or("").to_string()
}

fn extract_vue_scripts(source: &str) -> Result<String, String> {
    let lower = source.to_ascii_lowercase();
    let mut ranges = Vec::new();
    let mut cursor = 0usize;
    while let Some(relative_start) = lower[cursor..].find("<script") {
        let start = cursor + relative_start;
        let Some(relative_open_end) = lower[start..].find('>') else {
            break;
        };
        let content_start = start + relative_open_end + 1;
        let Some(relative_close) = lower[content_start..].find("</script>") else {
            return Err("Vue <script> 缺少闭合标签".to_string());
        };
        let content_end = content_start + relative_close;
        ranges.push((content_start, content_end));
        cursor = content_end + "</script>".len();
    }
    if ranges.is_empty() {
        return Err("Vue 文件没有 <script> 块".to_string());
    }

    let mut output = String::new();
    let mut copied_until = 0usize;
    for (start, end) in ranges {
        push_blank_preserving_lines(&source[copied_until..start], &mut output);
        output.push_str(&source[start..end]);
        copied_until = end;
    }
    push_blank_preserving_lines(&source[copied_until..], &mut output);
    Ok(output)
}

fn push_blank_preserving_lines(raw: &str, output: &mut String) {
    for ch in raw.chars() {
        if matches!(ch, '\n' | '\r') {
            output.push(ch);
        } else {
            output.push(' ');
        }
    }
}
