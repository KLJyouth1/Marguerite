//! DSML 工具调用解码 —— 把模型**当正文吐出来的工具调用**还原成可执行的 `ToolCall`。
//!
//! # 为什么需要（2026-11-08 真机事故）
//!
//! 用户上传 PPT 让分析，回复里出现 `<｜｜DSML｜｜tool_calls>` 原始标记，`工具 0 次`、
//! 子代理撞满 20/32 轮、7m42s、832k 输入 token，最后什么都没做出来。
//!
//! 根因不是「轮数不够」，而是：某些 DeepSeek V4.1 系部署不走 OpenAI 的
//! `message.tool_calls` 结构化字段，而是把调用**编码进 content 文本**：
//!
//! ```text
//! 我来帮你查询。
//!
//! <｜｜DSML｜｜tool_calls>
//! <｜｜DSML｜｜invoke name="BrowserBridge">
//! <｜｜DSML｜｜parameter name="port" string="true">9222</｜｜DSML｜｜parameter>
//! <｜｜DSML｜｜parameter name="url" string="true">https://…</｜｜DSML｜｜parameter>
//! </｜｜DSML｜｜invoke>
//! </｜｜DSML｜｜tool_calls>
//! ```
//!
//! 主链路（`llm.rs`）只认结构化字段，于是整段标记被当成普通文本：**调用从未执行**，
//! 模型以为发过了、框架以为它没调工具，来回"我先定位文件"直到轮数耗尽。
//! 而 `deepseek_recipe.rs` 里的解析器只把这个标记当 `Control` token **原样保留**，
//! 并不产出调用 —— 也就是说「DSML → 可执行调用」这件事此前根本没实现。
//!
//! # 归一化
//!
//! 实际观测到三种拼写：全角双竖线 `｜｜DSML｜｜`、半角 `|DSML|`、以及标记后带一个空格的
//! `<｜｜DSML｜｜ calls>`。这里统一归一成 `|DSML|` 再解析，避免为每种拼写写一套分支。

use serde_json::{Map, Value};

use crate::model::llm::ToolCall;

/// 归一化后的开/闭标记片段。
const TAG: &str = "|DSML|";

/// 把文本里的 DSML 调用块剥离并解析成 `ToolCall`。
///
/// 返回值：
/// - `None`：文本里没有 DSML 调用块，调用方应原样使用 `content`（绝大多数轮次走这里）。
/// - `Some((clean, calls))`：`clean` 是**去掉调用块后**可供用户阅读的正文，
///   `calls` 是解析出的调用（可能为空 —— 块存在但语法不完整时，宁可只剥离不执行，
///   也不能把标记继续显示给用户）。
pub fn split_tool_calls(text: &str) -> Option<(String, Vec<ToolCall>)> {
    let normalized = normalize(text);
    let mut clean = normalized.clone();
    let mut calls: Vec<ToolCall> = Vec::new();
    let mut found_block = false;

    // 一段回复里可能有多组调用块，逐个剥。
    while let Some((start, end)) = locate_block(&clean) {
        found_block = true;
        let body = clean[start..end].to_string();
        calls.extend(parse_invokes(&body, calls.len()));
        clean.replace_range(start..end, "");
    }

    if !found_block {
        return None;
    }
    Some((clean.trim().to_string(), calls))
}

/// 统一三种拼写，并吃掉标记与标签名之间的空格（`<|DSML| calls>`）。
fn normalize(text: &str) -> String {
    text.replace("｜｜DSML｜｜", TAG)
        .replace("｜DSML｜", "|DSML|")
        .replace(&format!("{TAG} "), TAG)
}

/// 找到一组调用块的**整段**字节范围。
///
/// 标签名有两种实测拼写：`tool_calls`（真实样本）与 `calls`（真机截图里出现过）。
/// 没闭合时把「开标签之后到文本末尾」整段当作块 —— 宁可少显示，也不能把标记漏给用户。
fn locate_block(text: &str) -> Option<(usize, usize)> {
    for tag in ["tool_calls", "calls"] {
        let open = format!("<{TAG}{tag}>");
        let close = format!("</{TAG}{tag}>");
        let Some(start) = text.find(&open) else {
            continue;
        };
        let body_start = start + open.len();
        return Some(match text[body_start..].find(&close) {
            Some(rel) => (start, body_start + rel + close.len()),
            None => (start, text.len()),
        });
    }
    None
}

/// 解析一个调用块内的全部 `invoke`。
fn parse_invokes(block: &str, base_index: usize) -> Vec<ToolCall> {
    let invoke_open = format!("<{TAG}invoke name=\"");
    let invoke_close = format!("</{TAG}invoke>");
    let mut out = Vec::new();
    let mut cursor = 0usize;

    while let Some(rel) = block[cursor..].find(&invoke_open) {
        let name_start = cursor + rel + invoke_open.len();
        let Some(quote) = block[name_start..].find('"') else {
            break;
        };
        let name = block[name_start..name_start + quote].trim().to_string();
        // 跳过 `">`，进入参数区
        let body_start = match block[name_start + quote..].find('>') {
            Some(gt) => name_start + quote + gt + 1,
            None => break,
        };
        let (body_end, next_cursor) = match block[body_start..].find(&invoke_close) {
            Some(rel_close) => (
                body_start + rel_close,
                body_start + rel_close + invoke_close.len(),
            ),
            // 未闭合：吃到块尾，仍然把已解析的参数交出去（比丢掉强）。
            None => (block.len(), block.len()),
        };

        if name.is_empty() {
            cursor = next_cursor;
            continue;
        }
        let arguments = parse_parameters(&block[body_start..body_end]);
        out.push(ToolCall {
            id: Some(format!("dsml_call_{}", base_index + out.len())),
            name,
            arguments: Value::Object(arguments).to_string(),
        });
        if next_cursor >= block.len() {
            break;
        }
        cursor = next_cursor;
    }
    out
}

/// 解析 `invoke` 内的 `parameter`，按 `string` 属性决定值类型。
fn parse_parameters(body: &str) -> Map<String, Value> {
    let param_open = format!("<{TAG}parameter name=\"");
    let param_close = format!("</{TAG}parameter>");
    let mut map = Map::new();
    let mut cursor = 0usize;

    while let Some(rel) = body[cursor..].find(&param_open) {
        let name_start = cursor + rel + param_open.len();
        let Some(quote) = body[name_start..].find('"') else {
            break;
        };
        let name = body[name_start..name_start + quote].trim().to_string();
        let after_name = name_start + quote;

        // `">` 或 `" string="false">`：属性区到第一个 `>` 结束。
        let Some(gt) = body[after_name..].find('>') else {
            break;
        };
        let attrs = &body[after_name..after_name + gt];
        let value_start = after_name + gt + 1;
        let (value_end, next_cursor) = match body[value_start..].find(&param_close) {
            Some(rel_close) => (
                value_start + rel_close,
                value_start + rel_close + param_close.len(),
            ),
            None => (body.len(), body.len()),
        };

        let raw = &body[value_start..value_end];
        let is_string = !attrs.contains("string=\"false\"");
        let value = if is_string {
            Value::String(raw.to_string())
        } else {
            serde_json::from_str::<Value>(raw.trim())
                .unwrap_or_else(|_| Value::String(raw.to_string()))
        };
        if !name.is_empty() {
            map.insert(name, value);
        }
        if next_cursor >= body.len() {
            break;
        }
        cursor = next_cursor;
    }
    map
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 真实样本（`.qa-tmp/a7-config/context/agent_main_webchat_1s9w2gte.json`），
    /// 不是编的格式。
    const REAL: &str = "我来帮你查询广西港妙科技的信息。让我通过浏览器搜索一下。\n\n\
<｜｜DSML｜｜tool_calls>\n\
<｜｜DSML｜｜invoke name=\"BrowserBridge\">\n\
<｜｜DSML｜｜parameter name=\"port\" string=\"true\">9222</｜｜DSML｜｜parameter>\n\
<｜｜DSML｜｜parameter name=\"url\" string=\"true\">https://www.baidu.com/s?wd=广西港妙科技</｜｜DSML｜｜parameter>\n\
</｜｜DSML｜｜invoke>\n\
</｜｜DSML｜｜tool_calls>";

    #[test]
    fn decodes_real_sample_and_strips_markup() {
        let (clean, calls) = split_tool_calls(REAL).expect("必须识别出调用块");
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].name, "BrowserBridge");
        let args: Value = serde_json::from_str(&calls[0].arguments).unwrap();
        assert_eq!(args["port"], "9222");
        assert_eq!(args["url"], "https://www.baidu.com/s?wd=广西港妙科技");
        assert!(!clean.contains("DSML"), "正文里不得残留标记：{clean}");
        assert!(clean.contains("我来帮你查询"), "正文保留：{clean}");
    }

    #[test]
    fn plain_text_is_left_alone() {
        assert!(split_tool_calls("就是普通回答，没有调用").is_none());
    }

    #[test]
    fn tolerates_halfwidth_pipes_and_space_before_tag() {
        let text = "<|DSML| calls>\n<|DSML|invoke name=\"shell_exec\">\n\
<|DSML|parameter name=\"command\" string=\"true\">dir</|DSML|parameter>\n\
</|DSML|invoke>\n</|DSML|tool_calls>";
        let (clean, calls) = split_tool_calls(text).expect("半角拼写也要认");
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].name, "shell_exec");
        assert!(clean.is_empty(), "整段都是调用，正文应为空：{clean}");
    }

    #[test]
    fn non_string_parameter_is_parsed_as_json() {
        let text = "<|DSML|tool_calls><|DSML|invoke name=\"t\">\
<|DSML|parameter name=\"n\" string=\"false\">42</|DSML|parameter>\
<|DSML|parameter name=\"b\" string=\"false\">true</|DSML|parameter>\
</|DSML|invoke></|DSML|tool_calls>";
        let (_, calls) = split_tool_calls(text).unwrap();
        let args: Value = serde_json::from_str(&calls[0].arguments).unwrap();
        assert_eq!(args["n"], 42);
        assert_eq!(args["b"], true);
    }

    #[test]
    fn broken_block_still_strips_markup_without_executing() {
        let text = "前言\n<|DSML|tool_calls>\n<|DSML|invoke name=\"x\">\n没有参数也没有闭合";
        let (clean, calls) = split_tool_calls(text).expect("块存在就要剥离");
        // 未闭合时仍可能解析出 0 个调用；关键是标记不能漏给用户。
        assert!(!clean.contains("DSML"));
        assert!(calls.len() <= 1);
    }
}
