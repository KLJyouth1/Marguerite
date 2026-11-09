use crate::{Impact, ImpactReport, Relation};

pub fn render_report(report: &ImpactReport) -> String {
    let mut output = String::new();
    output.push_str("变更影响域报告\n");
    output.push_str("================\n");
    output.push_str(&format!(
        "目标: {} ({}) — {}:{}\n",
        report.target.name,
        report.target.kind.as_str(),
        report.target.file,
        report.target.line
    ));
    output.push_str(&format!(
        "公开 API: {}\n",
        if report.target.public { "是" } else { "否" }
    ));
    output.push_str(&format!(
        "索引: {} 文件 / {} 符号 / {} 条静态依赖边；跳过 {} 文件；未解析本地导入 {}\n",
        report.stats.files,
        report.stats.symbols,
        report.stats.edges,
        report.stats.skipped_files,
        report.stats.unresolved_imports
    ));
    output.push_str(&format!(
        "增量: 解析 {} / 复用 {} / 删除 {} 文件；缓存{}；耗时 {} ms\n",
        report.stats.parsed_files,
        report.stats.reused_files,
        report.stats.removed_files,
        if report.stats.cache_hit {
            "命中"
        } else {
            "未命中"
        },
        report.stats.elapsed_ms
    ));
    output.push_str(&format!("图指纹: {}\n", report.graph_fingerprint));
    output.push_str("口径: tree-sitter 语法 + 显式导入的静态解析，未做类型检查或宏展开。\n\n");

    output.push_str("正向依赖（它依赖谁）\n");
    output.push_str("--------------------\n");
    render_impacts(&mut output, &report.dependencies);
    output.push_str("\n反向影响（谁依赖它）\n");
    output.push_str("--------------------\n");
    render_impacts(&mut output, &report.dependents);

    output.push_str("\n影响文件清单\n");
    output.push_str("------------\n");
    for file in &report.files {
        let relation = match file.relation {
            Relation::Modified => "直接修改",
            Relation::Direct => "直接受影响",
            Relation::Indirect => "间接关联",
        };
        output.push_str(&format!("- [{relation}] {}", file.file));
        if file.high_risk {
            output.push_str(&format!(" [高风险: {}]", file.reasons.join("；")));
        }
        output.push_str(&format!(" — {}\n", file.symbols.join(", ")));
    }

    if !report.diagnostics.is_empty() {
        output.push_str("\n索引诊断（最多显示 12 条）\n");
        output.push_str("--------------------------\n");
        for diagnostic in report.diagnostics.iter().take(12) {
            output.push_str(&format!("- {diagnostic}\n"));
        }
        if report.diagnostics.len() > 12 {
            output.push_str(&format!("- …另有 {} 条\n", report.diagnostics.len() - 12));
        }
    }
    output
}

fn render_impacts(output: &mut String, impacts: &[Impact]) {
    if impacts.is_empty() {
        output.push_str("- （两级内无已解析关系）\n");
        return;
    }
    for impact in impacts {
        output.push_str(&format!(
            "- 第 {} 级: {} ({}) — {}:{}",
            impact.depth,
            impact.symbol.name,
            impact.symbol.kind.as_str(),
            impact.symbol.file,
            impact.symbol.line
        ));
        if impact.high_risk {
            output.push_str(&format!(" [高风险: {}]", impact.reasons.join("；")));
        }
        output.push('\n');
    }
}
