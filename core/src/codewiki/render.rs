//! 事实 → Markdown 渲染。
//!
//! 输出 9 篇（README + 01–08），与仓库既有 `code-wiki/` 的篇章结构对齐：
//!
//! | slug | 主题 |
//! |---|---|
//! | `README` | 导览 + 诚实边界 |
//! | `01-architecture` | 入口点 / 顶层构成 / 分层观测 |
//! | `02-repository-layout` | 目录 / 语言 / 扫描边界 |
//! | `03-modules` | 模块（目录）+ 符号证据 |
//! | `04-gateway-rpc` | 网关方法声明与分组 |
//! | `05-stacks` | 多栈清单（Rust / Node / Python）|
//! | `06-dependencies` | 依赖清单明细 |
//! | `07-run-and-verify` | 脚本与门禁候选（未执行）|
//! | `08-business-cards` | 业务卡（**待人工填写**）|
//!
//! 渲染层只读 [`RepoFacts`]，不碰磁盘、不执行命令 —— 同一批事实一定得到逐字节
//! 相同的正文（时间戳除外），便于 diff 审计。

use super::facts::RepoFacts;
use super::model::{Evidence, PageStatus, WikiPageMeta, WikiSection};

/// 渲染结果：正文 + 元信息。
#[derive(Debug, Clone)]
pub struct RenderedPage {
    pub meta: WikiPageMeta,
    pub markdown: String,
}

/// 渲染全部 9 篇（README 恒在第一篇）。
pub fn render_all(facts: &RepoFacts) -> Vec<RenderedPage> {
    let mut pages = vec![
        architecture_page(facts),
        layout_page(facts),
        modules_page(facts),
        gateway_page(facts),
        stacks_page(facts),
        dependencies_page(facts),
        verify_page(facts),
        business_page(facts),
    ];
    for page in &mut pages {
        page.markdown.push_str(&footer(facts));
        page.meta.bytes = page.markdown.len();
    }
    let mut readme = readme_page(facts, &pages);
    readme.markdown.push_str(&footer(facts));
    readme.meta.bytes = readme.markdown.len();

    let mut all = vec![readme];
    all.extend(pages);
    all
}

// ── 各篇 ────────────────────────────────────────────────────────────────────

fn readme_page(facts: &RepoFacts, pages: &[RenderedPage]) -> RenderedPage {
    let mut index_rows = Vec::new();
    for page in pages {
        index_rows.push(vec![
            format!("`{}`", page.meta.slug),
            page.meta.title.clone(),
            page.meta.status.label().to_string(),
            page.meta.summary.clone(),
        ]);
    }

    let stats = &facts;
    let stat_rows = vec![
        vec!["扫描文件".to_string(), stats.files_scanned.to_string()],
        vec!["扫描字节".to_string(), fmt_bytes(stats.bytes_scanned)],
        vec!["代码行（可读文本）".to_string(), stats.lines_scanned.to_string()],
        vec!["扫描目录".to_string(), stats.dirs_scanned.to_string()],
        vec!["顶层条目".to_string(), stats.dirs.len().to_string()],
        vec!["符号".to_string(), stats.symbols.len().to_string()],
        vec!["网关方法声明".to_string(), stats.gateway.methods.to_string()],
        vec!["依赖条目（去重）".to_string(), stats.dependencies.to_string()],
        vec!["脚本".to_string(), stats.scripts.len().to_string()],
        vec!["页面".to_string(), (pages.len() + 1).to_string()],
    ];

    let mut boundary = String::new();
    boundary.push_str("- **未运行**：构建、测试、类型检查、任何门禁脚本都没有执行，本文不含任何「通过 / 已修复」结论。\n");
    boundary.push_str("- **扫描口径**：统计磁盘上本次可见的文件（按跳过目录过滤），不是 `git ls-files`；未跟踪文件也计入。\n");
    boundary.push_str("- **符号来源**：静态提取（行首关键字 + 可选 tree-sitter 注入），不做语义解析与调用链推断。\n");
    boundary.push_str("- **业务内容**：商业模式 / 用户 / 路线图一律在 `08-business-cards` 标为「待人工填写」，生成器不编造。\n");
    if facts.truncated {
        boundary.push_str("- **结果不完整**：本次触达扫描上限，已截断，请以源码为准。\n");
    }
    boundary.push_str(&format!(
        "- **git 版本**：`{}`（读取 `.git/HEAD`，读不到就留空）。\n",
        facts
            .git_head
            .as_deref()
            .map(short_sha)
            .unwrap_or_else(|| "未解析".to_string())
    ));

    let mut warnings = String::new();
    if facts.warnings.is_empty() {
        warnings.push_str("无。\n");
    } else {
        for warning in &facts.warnings {
            warnings.push_str(&format!("- {warning}\n"));
        }
    }

    let reproduce = format!(
        "```json\n{{\n  \"method\": \"codewiki.generate\",\n  \"params\": {{ \"project\": \"{}\", \"maxFiles\": {} }}\n}}\n```\n",
        facts.project_root, facts.max_files
    );

    let sections = vec![
        WikiSection {
            title: "导览".to_string(),
            body: format!(
                "{}\n",
                table(
                    &["页面", "标题", "状态", "摘要"],
                    &index_rows
                )
            ),
            evidence: Vec::new(),
        },
        WikiSection {
            title: "关键数字（本次扫描）".to_string(),
            body: table(&["指标", "值"], &stat_rows),
            evidence: Vec::new(),
        },
        WikiSection {
            title: "诚实边界".to_string(),
            body: boundary,
            evidence: Vec::new(),
        },
        WikiSection {
            title: "生成警告".to_string(),
            body: warnings,
            evidence: Vec::new(),
        },
        WikiSection {
            title: "复现".to_string(),
            body: reproduce,
            evidence: Vec::new(),
        },
    ];

    assemble(
        "README",
        &format!("Code Wiki · {}", facts.project_name),
        PageStatus::Generated,
        "导览、关键数字、诚实边界与复现方式",
        sections,
    )
}

fn architecture_page(facts: &RepoFacts) -> RenderedPage {
    let mut entry_rows = Vec::new();
    let mut evidence = Vec::new();
    for entry in &facts.entry_points {
        entry_rows.push(vec![
            entry.kind.clone(),
            format!("`{}`", entry.path),
            entry.note.clone().unwrap_or_default(),
        ]);
        evidence.push(Evidence::file(entry.path.clone()));
    }
    let entry_body = if entry_rows.is_empty() {
        "未检测到可执行入口（`main.rs` / 清单 bin / npm scripts）。\n".to_string()
    } else {
        table(&["类型", "路径", "说明"], &entry_rows)
    };

    let mut dir_rows = Vec::new();
    for dir in &facts.dirs {
        dir_rows.push(vec![
            format!("`{}`", dir.name),
            dir.files.to_string(),
            fmt_bytes(dir.bytes),
        ]);
    }

    let layering = "本页只列**观测事实**：入口点来自文件名与清单声明，顶层构成来自扫描计数。\n\n\
         生成器**不推断**模块间调用链、线程模型或运行期装配关系 —— 这些需要动态验证，\
         任何凭文件名猜出来的「分层」都会在评审时失真，因此不写。\n";

    let sections = vec![
        WikiSection {
            title: "入口点".to_string(),
            body: entry_body,
            evidence,
        },
        WikiSection {
            title: "顶层构成".to_string(),
            body: table(&["顶层条目", "文件数", "字节"], &dir_rows),
            evidence: Vec::new(),
        },
        WikiSection {
            title: "分层与边界".to_string(),
            body: layering.to_string(),
            evidence: Vec::new(),
        },
    ];

    assemble(
        "01-architecture",
        "架构：入口点与顶层构成",
        PageStatus::Generated,
        "观测到的入口点、顶层目录构成与不推断声明",
        sections,
    )
}

fn layout_page(facts: &RepoFacts) -> RenderedPage {
    let mut dir_rows = Vec::new();
    for dir in &facts.dirs {
        let share = if facts.bytes_scanned == 0 {
            0.0
        } else {
            dir.bytes as f64 * 100.0 / facts.bytes_scanned as f64
        };
        dir_rows.push(vec![
            format!("`{}`", dir.name),
            dir.files.to_string(),
            fmt_bytes(dir.bytes),
            format!("{share:.1}%"),
        ]);
    }

    let mut lang_rows = Vec::new();
    for lang in &facts.langs {
        lang_rows.push(vec![
            lang.name.clone(),
            lang.files.to_string(),
            lang.lines.to_string(),
            fmt_bytes(lang.bytes),
        ]);
    }

    let boundary = format!(
        "- 文件上限：{}（触达即截断）\n- 单文件读取上限：{}\n- 相对深度上限：{}\n- 跳过目录名：{}\n- 跳过文件：{}（超大 / 非文本）\n- 不可读文件：{}\n",
        facts.max_files,
        fmt_bytes(facts.max_file_bytes),
        super::facts::MAX_DEPTH,
        super::facts::SKIP_DIRS
            .iter()
            .map(|d| format!("`{d}`"))
            .collect::<Vec<_>>()
            .join("、"),
        facts.skipped_files,
        facts.unreadable_files,
    );

    let sections = vec![
        WikiSection {
            title: "顶层目录".to_string(),
            body: table(&["目录", "文件数", "字节", "字节占比"], &dir_rows),
            evidence: Vec::new(),
        },
        WikiSection {
            title: "语言分布".to_string(),
            body: table(&["语言", "文件数", "行数", "字节"], &lang_rows),
            evidence: Vec::new(),
        },
        WikiSection {
            title: "扫描边界".to_string(),
            body: boundary,
            evidence: Vec::new(),
        },
    ];

    assemble(
        "02-repository-layout",
        "仓库结构：目录、语言与扫描边界",
        PageStatus::Generated,
        "顶层目录 / 语言分布 / 截断与跳过口径",
        sections,
    )
}

fn modules_page(facts: &RepoFacts) -> RenderedPage {
    let mut rows = Vec::new();
    for module in facts.modules.iter().take(60) {
        rows.push(vec![
            format!("`{}`", module.path),
            module.files.to_string(),
            module.symbols.to_string(),
            module.doc.clone().unwrap_or_else(|| "—".to_string()),
        ]);
    }
    let table_body = if rows.is_empty() {
        "未扫描到任何模块目录。\n".to_string()
    } else {
        table(&["模块（目录）", "文件数", "符号数", "模块文档"], &rows)
    };

    let mut detail = String::new();
    let mut evidence = Vec::new();
    for module in facts.modules.iter().take(20) {
        if module.samples.is_empty() && module.doc.is_none() {
            continue;
        }
        detail.push_str(&format!("### `{}`\n\n", module.path));
        if let Some(doc) = &module.doc {
            detail.push_str(&format!("{doc}\n\n"));
            evidence.push(Evidence::file(module.path.clone()).with_note("模块文档来源"));
        }
        for sample in &module.samples {
            detail.push_str(&format!(
                "- `{}` {} — `{}:{}`\n",
                sample.kind, sample.name, sample.path, sample.line
            ));
            evidence.push(Evidence::at(sample.path.clone(), sample.line));
        }
        detail.push('\n');
    }
    if detail.is_empty() {
        detail.push_str("没有可展示的模块文档或符号样例。\n");
    }

    let method = "符号由静态提取得到：先按行首关键字（`fn` / `struct` / `class` / `def` 等）扫描，\
                  生产路径再合并 `codeintel`（tree-sitter）的解析结果，按 `路径 + 行号 + 名称` 去重。\
                  生成器不解析类型、不做跨文件解析，因此这里证明的是「符号存在」，不是「调用关系」。\n";

    let sections = vec![
        WikiSection {
            title: "模块清单".to_string(),
            body: table_body,
            evidence: Vec::new(),
        },
        WikiSection {
            title: "模块文档与符号取样".to_string(),
            body: detail,
            evidence,
        },
        WikiSection {
            title: "符号提取方法".to_string(),
            body: method.to_string(),
            evidence: Vec::new(),
        },
    ];

    assemble(
        "03-modules",
        "模块：目录、文档与符号证据",
        PageStatus::Generated,
        "按目录聚合的模块清单、模块文档与符号行号",
        sections,
    )
}

fn gateway_page(facts: &RepoFacts) -> RenderedPage {
    let gateway = &facts.gateway;
    let mut rows = Vec::new();
    for group in &gateway.groups {
        rows.push(vec![
            format!("`{}`", group.prefix),
            group.count.to_string(),
            group
                .examples
                .iter()
                .map(|e| format!("`{e}`"))
                .collect::<Vec<_>>()
                .join("、"),
        ]);
    }

    let mut body = String::new();
    match &gateway.source {
        Some(source) => {
            body.push_str(&format!("方法声明来源：`{source}`（静态解析常量数组）。\n\n"));
            body.push_str(&format!("声明总数：**{}**。\n\n", gateway.methods));
            body.push_str(&table(&["前缀", "方法数", "示例（最多 4 条）"], &rows));
        }
        None => {
            body.push_str(
                "未在本项目中检测到 `const SUPPORTED_METHODS` 声明；本页只保留骨架，\
                 不猜测方法名。\n",
            );
        }
    }

    let mut evidence = Vec::new();
    if let Some(source) = &gateway.source {
        evidence.push(Evidence::file(source.clone()).with_note("常量数组位置（文件:行号）"));
    }

    let caveat = "本页只证明「声明存在」，**不证明运行期可达**：生成器没有启动网关、\
                  没有调用 `dispatch`、没有做请求-响应冒烟。可达性需要门禁或真机验证，\
                  相关结论不得从本页推断。\n";

    let sections = vec![
        WikiSection {
            title: "声明与分组".to_string(),
            body,
            evidence,
        },
        WikiSection {
            title: "未验证项".to_string(),
            body: caveat.to_string(),
            evidence: Vec::new(),
        },
    ];

    assemble(
        "04-gateway-rpc",
        "网关 RPC：声明与分组",
        PageStatus::Generated,
        "SUPPORTED_METHODS 的来源、总数与按前缀分组",
        sections,
    )
}

fn stacks_page(facts: &RepoFacts) -> RenderedPage {
    let mut rows = Vec::new();
    for manifest in &facts.manifests {
        rows.push(vec![
            format!("`{}`", manifest.file),
            manifest.kind.clone(),
            manifest.version.clone().unwrap_or_else(|| "—".to_string()),
            manifest.packages.len().to_string(),
            manifest.members.len().to_string(),
        ]);
    }
    let manifest_body = if rows.is_empty() {
        "根目录没有检测到受支持的清单文件。\n".to_string()
    } else {
        table(
            &["清单", "类型", "版本", "依赖数", "成员数"],
            &rows,
        )
    };

    let mut marker_rows = Vec::new();
    for marker in facts.stack_markers.iter().filter(|m| m.path.contains('/')).take(60) {
        marker_rows.push(vec![
            format!("`{}`", marker.path),
            marker.kind.clone(),
        ]);
    }
    let marker_body = if marker_rows.is_empty() {
        "未在子目录中发现清单文件。\n".to_string()
    } else {
        table(&["清单路径", "类型"], &marker_rows)
    };

    let mut evidence = Vec::new();
    for manifest in &facts.manifests {
        evidence.push(Evidence::file(manifest.file.clone()).with_note(&manifest.kind));
    }
    for marker in facts.stack_markers.iter().take(20) {
        evidence.push(Evidence::file(marker.path.clone()).with_note(&marker.kind));
    }

    let note = "只识别四类清单：`Cargo.toml`、`package.json`、`requirements.txt`、`pyproject.toml`（最多 40 份）。\
                其它包管理器（go.mod / Gemfile / composer.json 等）未接入，页面不会假装识别。\
                同一份清单可能同时出现在两张表里：上表给解析结果，下表给位置。\n";

    let sections = vec![
        WikiSection {
            title: "检测到的清单".to_string(),
            body: manifest_body,
            evidence,
        },
        WikiSection {
            title: "子目录清单位置".to_string(),
            body: marker_body,
            evidence: Vec::new(),
        },
        WikiSection {
            title: "识别范围".to_string(),
            body: note.to_string(),
            evidence: Vec::new(),
        },
    ];

    assemble(
        "05-stacks",
        "多栈：清单、版本与子工程",
        PageStatus::Generated,
        "Rust / Node / Python 清单与子目录栈标记",
        sections,
    )
}

fn dependencies_page(facts: &RepoFacts) -> RenderedPage {
    let mut body = format!("跨清单去重后的依赖条目：**{}**。\n\n", facts.dependencies);
    let mut evidence = Vec::new();
    for manifest in &facts.manifests {
        body.push_str(&format!(
            "### `{}`（{}）\n\n",
            manifest.file, manifest.kind
        ));
        if let Some(version) = &manifest.version {
            body.push_str(&format!("版本：`{version}`\n\n"));
        }
        if !manifest.members.is_empty() {
            body.push_str(&format!(
                "成员：{}\n\n",
                manifest
                    .members
                    .iter()
                    .map(|m| format!("`{m}`"))
                    .collect::<Vec<_>>()
                    .join("、")
            ));
        }
        if manifest.packages.is_empty() {
            body.push_str("（未列出依赖条目）\n\n");
        } else {
            let listed: Vec<String> = manifest
                .packages
                .iter()
                .take(40)
                .map(|p| format!("`{p}`"))
                .collect();
            body.push_str(&format!("依赖（最多 40 条）：{}\n\n", listed.join("、")));
        }
        evidence.push(Evidence::file(manifest.file.clone()).with_note("依赖清单"));
    }

    let caveat = "- 不解析锁文件（`Cargo.lock` / `package-lock.json` / lock 文件）。\n\
                  - 不做版本冲突、许可证或漏洞分析。\n\
                  - 页面里的「依赖数」是清单声明条数，不等于实际编译进产物的 crate 数。\n";

    let sections = vec![
        WikiSection {
            title: "依赖明细".to_string(),
            body,
            evidence,
        },
        WikiSection {
            title: "未覆盖范围".to_string(),
            body: caveat.to_string(),
            evidence: Vec::new(),
        },
    ];

    assemble(
        "06-dependencies",
        "依赖：清单明细与未覆盖范围",
        PageStatus::Generated,
        "各清单的版本、成员与依赖条目（不含锁文件解析）",
        sections,
    )
}

fn verify_page(facts: &RepoFacts) -> RenderedPage {
    let mut rows = Vec::new();
    for script in facts.scripts.iter().take(60) {
        rows.push(vec![
            format!("`{}`", script.path),
            fmt_bytes(script.bytes),
        ]);
    }
    let scripts_body = if rows.is_empty() {
        "未检测到 `scripts/` 下的脚本文件。\n".to_string()
    } else {
        table(&["脚本", "字节"], &rows)
    };

    let mut gates: Vec<&str> = facts
        .scripts
        .iter()
        .map(|s| s.path.as_str())
        .filter(|p| {
            let name = p.rsplit('/').next().unwrap_or(p);
            name.starts_with("verify") || name.starts_with("check-") || name.starts_with("audit")
        })
        .collect();
    gates.sort();
    let gates_body = if gates.is_empty() {
        "未检测到 `verify*` / `check-*` / `audit*` 命名的门禁脚本。\n".to_string()
    } else {
        gates
            .iter()
            .map(|p| format!("- `{p}` — 存在，**未执行**\n"))
            .collect()
    };

    let mut evidence: Vec<Evidence> = facts
        .scripts
        .iter()
        .take(20)
        .map(|s| Evidence::file(s.path.clone()))
        .collect();
    if let Some(first) = gates.first() {
        evidence.push(Evidence::file((*first).to_string()).with_note("门禁脚本（未执行）"));
    }

    let disclaimer = "本页**没有运行**任何脚本。脚本存在 ≠ 通过；`[SKIP]` 与「没跑」都不算证据。\
                      要获得完成凭据，必须由人或 CI 实际执行门禁并附输出。\n";

    let sections = vec![
        WikiSection {
            title: "脚本清单".to_string(),
            body: scripts_body,
            evidence,
        },
        WikiSection {
            title: "门禁候选（存在但未执行）".to_string(),
            body: gates_body,
            evidence: Vec::new(),
        },
        WikiSection {
            title: "未验证声明".to_string(),
            body: disclaimer.to_string(),
            evidence: Vec::new(),
        },
    ];

    assemble(
        "07-run-and-verify",
        "运行与验证：脚本与门禁候选",
        PageStatus::Generated,
        "检测到的脚本与门禁候选，明确未执行任何命令",
        sections,
    )
}

fn business_page(_facts: &RepoFacts) -> RenderedPage {
    let cards = [
        ("业务定位", "一句话说明产品解决什么问题"),
        ("目标用户", "核心用户画像与使用场景"),
        ("核心价值", "与替代方案相比的差异点"),
        ("商业模式", "收费方式 / 成本结构 / 单位经济"),
        ("路线图", "未来两个版本的关键里程碑"),
        ("责任人", "业务与验收责任人"),
    ];
    let mut rows = Vec::new();
    for (card, hint) in cards {
        rows.push(vec![
            card.to_string(),
            "待人工填写".to_string(),
            hint.to_string(),
        ]);
    }

    let body = table(&["卡片", "状态", "需要填写什么"], &rows);
    let discipline = "业务事实无法从源码静态推导。生成器只出骨架，**不编造**用户、收入、\
                      竞品或路线图 —— 这与服务端 `repo_wiki` 的纪律一致（业务卡强制\
                      `status=\"待人工填写\"`）。填完后请把卡片与代码证据（PR、指标看板、\
                      合同编号）关联，避免二次失真。\n";

    let sections = vec![
        WikiSection {
            title: "业务卡".to_string(),
            body,
            evidence: Vec::new(),
        },
        WikiSection {
            title: "为什么必须人工".to_string(),
            body: discipline.to_string(),
            evidence: Vec::new(),
        },
    ];

    assemble(
        "08-business-cards",
        "业务卡（待人工填写）",
        PageStatus::NeedsHuman,
        "业务定位/用户/商业模式/路线图等，生成器不编造",
        sections,
    )
}

// ── 渲染工具 ────────────────────────────────────────────────────────────────

/// 组装一页：标题 + 各节 + 证据清单。
fn assemble(
    slug: &str,
    title: &str,
    status: PageStatus,
    summary: &str,
    sections: Vec<WikiSection>,
) -> RenderedPage {
    let mut markdown = format!("# {title}\n\n");
    let mut evidence_count = 0usize;
    for section in &sections {
        markdown.push_str(&format!(
            "## {}\n\n{}\n\n",
            section.title,
            section.body.trim_end()
        ));
        if section.evidence.is_empty() {
            continue;
        }
        markdown.push_str("**证据**\n\n");
        for item in &section.evidence {
            match &item.note {
                Some(note) => markdown.push_str(&format!("- `{}` — {}\n", item.label(), note)),
                None => markdown.push_str(&format!("- `{}`\n", item.label())),
            }
            evidence_count += 1;
        }
        markdown.push('\n');
    }
    let meta = WikiPageMeta {
        slug: slug.to_string(),
        title: title.to_string(),
        status,
        summary: summary.to_string(),
        bytes: markdown.len(),
        sections: sections.len(),
        evidence: evidence_count,
    };
    RenderedPage { meta, markdown }
}

/// 每篇页脚：把「未验证」写死在产物里，避免被单独摘出去当结论。
fn footer(facts: &RepoFacts) -> String {
    let mut out = String::from("\n---\n\n");
    out.push_str("> **生成口径**：本文由 Code Wiki 生成器静态扫描产出，证据形如 `文件:行号`。\n");
    out.push_str("> **未验证**：生成器未运行构建、测试、类型检查或门禁脚本；页面数字只代表扫描时点。\n");
    if facts.truncated {
        out.push_str("> **不完整**：本次扫描触达上限，结果已截断，请以源码为准。\n");
    }
    out.push_str(&format!("> 生成时间：{}（UTC）\n", facts.generated_at));
    out
}

/// Markdown 表格单元格转义。
fn esc(text: &str) -> String {
    text.replace('|', "\\|").replace(['\n', '\r'], " ")
}

/// 渲染 Markdown 表格。
fn table(headers: &[&str], rows: &[Vec<String>]) -> String {
    let mut out = String::new();
    out.push('|');
    for header in headers {
        out.push(' ');
        out.push_str(&esc(header));
        out.push_str(" |");
    }
    out.push('\n');
    out.push('|');
    for _ in headers {
        out.push_str(" --- |");
    }
    out.push('\n');
    for row in rows {
        out.push('|');
        for cell in row {
            out.push(' ');
            out.push_str(&esc(cell));
            out.push_str(" |");
        }
        out.push('\n');
    }
    out
}

/// 人类可读字节数。
fn fmt_bytes(bytes: u64) -> String {
    const KIB: f64 = 1024.0;
    const MIB: f64 = KIB * 1024.0;
    const GIB: f64 = MIB * 1024.0;
    let value = bytes as f64;
    if value >= GIB {
        format!("{:.1} GiB", value / GIB)
    } else if value >= MIB {
        format!("{:.1} MiB", value / MIB)
    } else if value >= KIB {
        format!("{:.1} KiB", value / KIB)
    } else {
        format!("{bytes} B")
    }
}

/// 短 SHA（7 位）；不足 7 位原样返回。
fn short_sha(sha: &str) -> String {
    sha.chars().take(7).collect()
}

/// 页面 slug 白名单：只允许 `[A-Za-z0-9._-]`，拒绝路径分隔符与 `..`。
pub fn is_valid_slug(slug: &str) -> bool {
    !slug.is_empty()
        && slug.len() <= 64
        && !slug.contains("..")
        && slug
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.')
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codewiki::facts::{collect, CollectOptions};
    use std::path::{Path, PathBuf};
    use std::time::UNIX_EPOCH;

    fn tmp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "codewiki_render_{tag}_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write(root: &Path, rel: &str, content: &str) {
        let path = root.join(rel);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(path, content).unwrap();
    }

    fn facts() -> crate::codewiki::facts::RepoFacts {
        let root = tmp_dir("fixture");
        write(&root, "Cargo.toml", "[package]\nname = \"demo\"\nversion = \"0.2.0\"\n");
        write(&root, "src/lib.rs", "//! 库门面。\npub fn build() {}\n");
        write(
            &root,
            "core/src/gateway/protocol.rs",
            "pub const SUPPORTED_METHODS: &[&str] = &[\n    \"alpha.one\",\n];\n",
        );
        write(&root, "scripts/verify.sh", "#!/usr/bin/env bash\ntrue\n");
        collect(&root, &CollectOptions::default(), &[]).unwrap()
    }

    #[test]
    fn renders_nine_pages_with_readme_first() {
        let pages = render_all(&facts());
        assert_eq!(pages.len(), 9);
        assert_eq!(pages[0].meta.slug, "README");
        let slugs: Vec<&str> = pages.iter().map(|p| p.meta.slug.as_str()).collect();
        assert!(slugs.contains(&"01-architecture"));
        assert!(slugs.contains(&"08-business-cards"));
        assert!(pages.iter().all(|p| p.markdown.starts_with("# ")));
    }

    #[test]
    fn every_page_states_it_is_unverified() {
        for page in render_all(&facts()) {
            assert!(
                page.markdown.contains("未运行构建"),
                "{} 缺未验证声明",
                page.meta.slug
            );
            assert!(
                page.markdown.contains("生成时间："),
                "{} 缺生成时间",
                page.meta.slug
            );
        }
    }

    #[test]
    fn business_page_is_needs_human_and_never_fabricates() {
        let pages = render_all(&facts());
        let business = pages
            .iter()
            .find(|p| p.meta.slug == "08-business-cards")
            .unwrap();
        assert_eq!(business.meta.status, PageStatus::NeedsHuman);
        assert!(business.markdown.contains("待人工填写"));
        assert!(!business.markdown.contains("营收"));
    }

    #[test]
    fn gateway_page_reports_declared_method_count_and_source() {
        let pages = render_all(&facts());
        let gateway = pages
            .iter()
            .find(|p| p.meta.slug == "04-gateway-rpc")
            .unwrap();
        assert!(gateway.markdown.contains("声明总数：**1**"));
        assert!(gateway.markdown.contains("core/src/gateway/protocol.rs:"));
        assert!(gateway.markdown.contains("不证明运行期可达"));
    }

    #[test]
    fn slug_whitelist_rejects_traversal() {
        assert!(is_valid_slug("01-architecture"));
        assert!(is_valid_slug("README"));
        assert!(!is_valid_slug("../etc/passwd"));
        assert!(!is_valid_slug("a/b"));
        assert!(!is_valid_slug(""));
        assert!(!is_valid_slug(&"x".repeat(65)));
    }
}
