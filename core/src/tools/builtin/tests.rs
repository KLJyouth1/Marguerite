//! Tests for builtin tools (split from original tests.rs)

use super::*;

/// Shared test fixture: creates a temp workspace + fully-registered tool registry.
/// Sibling test modules import this via `use super::tests::{setup, put};`.
pub(super) fn setup() -> (ToolRegistry, PathBuf) {
    let dir = std::env::temp_dir().join(format!("marguerite_tools_{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("hello.txt"), "line1\nline2\nline3\n").unwrap();
    std::fs::write(dir.join("data.json"), r#"{"a":{"b":[10,20,30]}}"#).unwrap();
    let mut reg = ToolRegistry::new();
    register_builtin_tools(&mut reg, &dir, None, None, None).unwrap();
    (reg, dir)
}

pub(super) fn put(m: &mut HashMap<String, String>, k: &str, v: &str) {
    m.insert(k.to_string(), v.to_string());
}

#[tokio::test]
async fn registers_all_tools() {
    let (reg, dir) = setup();
    assert!(
        reg.local_tool_count() >= 20,
        "expected >=20 tools, got {}",
        reg.local_tool_count()
    );
    for name in [
        "read_file",
        "write_file",
        "grep",
        "shell_exec",
        "web_fetch",
        "json_query",
        "diff",
        "browser",
        "web_search",
        "system_control",
        "memory_save",
        "memory_search",
        "memory_list",
        "apply_patch",
        "glob_file_search",
        "todo_write",
        // R14：媒体域必须真的注册进注册表（否则工具存在但模型永远看不到它）
        "media",
        // M1-T3：截流留底的取回入口（承诺「原文可取回」的那个工具）
        "tool_output_retrieve",
    ] {
        assert!(reg.has_tool(name), "missing tool: {}", name);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

// ─────────────────────────────────────────────────────────────────────
// M1-T3：入口截流的取回工具（假承诺 → 真兑现）
// ─────────────────────────────────────────────────────────────────────

/// 取不到必须是**明确的失败**：回 `ok("")` 会被模型读成「原文就是空的」。
#[tokio::test]
async fn tool_output_retrieve_fails_loudly_instead_of_returning_empty() {
    let (reg, dir) = setup();
    let mut args = HashMap::new();
    put(&mut args, "fingerprint", &"0".repeat(32));
    let r = reg
        .execute_local_tool("tool_output_retrieve", &args)
        .await
        .expect("工具本身应正常返回");
    assert!(
        matches!(r, ToolResult::Error { .. }),
        "取不到必须是失败：{r:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// 端到端：真实截断场景 → 提示里的指纹 → 工具取回逐字节原文。
///
/// 这条覆盖的不只是工具本体，还覆盖「提示里写的工具名/参数与真实可见面一致」：
/// 提示说 `tool_output_retrieve("<fp>")`，模型照做必须能成功。
#[tokio::test]
async fn truncated_tool_output_is_retrievable_end_to_end() {
    let (reg, dir) = setup();
    let raw = format!("头\n{}\n尾", "z".repeat(100_000));
    let truncated = crate::context::middle_truncate::truncate_for_context("bash", &raw);
    assert!(
        truncated.contains("tool_output_retrieve(\""),
        "截断标记必须给出可执行的取回指引：{}",
        &truncated[..truncated.len().min(300)]
    );
    let marker = "tool_output_retrieve(\"";
    let start = truncated.find(marker).unwrap() + marker.len();
    let end = start + truncated[start..].find('"').unwrap();
    let fingerprint = &truncated[start..end];

    let mut args = HashMap::new();
    put(&mut args, "fingerprint", fingerprint);
    let r = reg
        .execute_local_tool("tool_output_retrieve", &args)
        .await
        .expect("工具本身应正常返回");
    match r {
        ToolResult::Success { data, .. } => assert_eq!(data, raw, "必须取回逐字节原文"),
        other => panic!("取回失败：{other:?}"),
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// 端到端正向：留底 → 工具取回，逐字节等于原文。
#[tokio::test]
async fn tool_output_retrieve_returns_the_exact_spooled_text() {
    let (reg, dir) = setup();
    let raw = format!("原文起\n{}\n原文止", "q".repeat(50_000));
    let fp = crate::context::spool::spool(&raw).expect("留底应成功");
    let mut args = HashMap::new();
    put(&mut args, "fingerprint", &fp);
    let r = reg
        .execute_local_tool("tool_output_retrieve", &args)
        .await
        .expect("工具本身应正常返回");
    match r {
        ToolResult::Success { data, .. } => assert_eq!(data, raw),
        other => panic!("应取回原文：{other:?}"),
    }
    let _ = std::fs::remove_dir_all(&dir);
}

// ─────────────────────────────────────────────────────────────────────
// P1-E 回归：内置工具名必须「首次注册即合法」，不得刷「非法字符已自动修正」
// ─────────────────────────────────────────────────────────────────────

/// 捕获 tracing 输出的最小 `MakeWriter`（线程本地，不干扰并行用例）。
#[derive(Clone, Default)]
struct CaptureWriter(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);

impl std::io::Write for CaptureWriter {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for CaptureWriter {
    type Writer = CaptureWriter;
    fn make_writer(&'a self) -> Self::Writer {
        self.clone()
    }
}

/// 全部内置工具名必须满足 OpenAI/DeepSeek function name 规范 `^[a-zA-Z0-9_-]+$`。
///
/// 修复前 14 个 baota 工具用点号名（`baota.system_info`）注册，`register_local`
/// 每次都要「非法名 → 自动修正」，于是**干净首启**的 stderr 被 14 行 WARN 刷屏。
/// 本用例从三个面机械守卫根因不再复发：
/// 1. 注册表不得产生任何历史别名（别名非空 ⇔ 走过自动修正分支 ⇔ 会刷告警）；
/// 2. `tools.catalog` 对外名与 `list_tools` 派发键都必须合法且可派发；
/// 3. 真实注册过程的 tracing 输出里不得出现「非法字符」告警文本。
#[tokio::test]
async fn all_builtin_tool_names_are_legal_at_registration() {
    let dir = std::env::temp_dir().join(format!("marguerite_names_{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();

    let sink = std::sync::Arc::new(std::sync::Mutex::new(Vec::<u8>::new()));
    let subscriber = tracing_subscriber::fmt()
        .with_writer(CaptureWriter(sink.clone()))
        .with_ansi(false)
        .with_max_level(tracing::Level::TRACE)
        .finish();

    let mut reg = ToolRegistry::new();
    {
        let _guard = tracing::subscriber::set_default(subscriber);
        register_builtin_tools(&mut reg, &dir, None, None, None).unwrap();
    }

    let logged = String::from_utf8(sink.lock().unwrap().clone()).unwrap();
    assert!(
        !logged.contains("非法字符"),
        "内置工具注册不得再刷「非法字符」告警（P1-E 首启噪音）。实际 tracing 输出:\n{logged}"
    );

    // 1) 没有任何工具走过「注册后修正」。
    assert!(
        reg.legacy_aliases().is_empty(),
        "内置工具名必须在首次注册即合法，实际别名: {:?}",
        reg.legacy_aliases()
    );

    // 2) 对外目录名（raw name）合法且可派发。
    let catalog = reg.catalog();
    assert!(catalog.len() >= 20, "内置工具数异常: {}", catalog.len());
    for item in &catalog {
        for c in item.name.chars() {
            assert!(
                c.is_ascii_alphanumeric() || c == '_' || c == '-',
                "工具名 {:?} 含非法字符 {:?}（规范 ^[a-zA-Z0-9_-]+$）",
                item.name,
                c
            );
        }
        assert!(reg.has_tool(&item.name), "目录名必须可派发: {}", item.name);
    }

    // 3) 派发键集合同样合法（与 catalog 同集合，且含全部 baota 工具）。
    let keys = reg.list_tools();
    for n in &keys {
        assert_eq!(
            crate::mcp::registry::sanitize_tool_name(n),
            *n,
            "派发键 {:?} 非法",
            n
        );
    }
    assert!(
        keys.iter().any(|n| n == "baota_system_info"),
        "缺少 baota_system_info（baota 工具应以下划线名注册）"
    );
    assert!(
        !keys.iter().any(|n| n.starts_with("baota.")),
        "不得存在点号形式的 baota 工具名"
    );
    // 便于 `--nocapture` 人工核对（默认被 libtest 捕获，不污染常规输出）
    println!(
        "内置工具名 {} 个，全部合法（^[a-zA-Z0-9_-]+$），其中 baota: {}",
        keys.len(),
        keys.iter()
            .filter(|n| n.starts_with("baota"))
            .cloned()
            .collect::<Vec<_>>()
            .join(", ")
    );

    let _ = std::fs::remove_dir_all(&dir);
}

/// 能力域必须整体可用：任何「可选域」缺失都不得连累核心工具面。
///
/// 事故背景（2026-10-23 真机）：`BlenderTool::with_discovered_binary(...)?` 在
/// **未安装 Blender** 的机器上返回 Err，错误发生在构造工具向量的过程中 ——
/// 于是 `for t in tools { register_local(t) }` 一行都没执行，注册表为空。
/// 用户侧表现就是「没有 Office 生成、没有文件写入、没有浏览器自动化、
/// 没有电脑操控 / 系统操控、没有脚本运行」，而日志只有一句「部分工具不可用」。
///
/// 本用例按**用户能感知到的能力域**逐个断言，机器上有没有 Blender 都必须通过。
#[tokio::test]
async fn core_capability_domains_survive_optional_tool_failures() {
    let dir = std::env::temp_dir().join(format!("marguerite_caps_{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut reg = ToolRegistry::new();
    register_builtin_tools(&mut reg, &dir, None, None, None)
        .expect("可选域（如 Blender）缺失不得让整体注册失败");

    for (domain, tool) in [
        ("文件写入", "write_file"),
        ("文件编辑", "str_replace_editor"),
        ("脚本 / 命令运行", "shell_exec"),
        ("代码执行", "code_exec"),
        ("浏览器自动化", "browser"),
        ("联网抓取", "web_fetch"),
        ("联网搜索", "web_search"),
        ("系统操控", "system_control"),
        ("窗口管理", "window_manage"),
        ("进程管理", "process_manage"),
        ("剪贴板", "clipboard"),
        ("Office 生成", "office_automation"),
        ("电脑操控（键鼠）", "computer_use"),
        // 2026-10-23：多模态与 RPA 录放必须和上面同口径守门 —— 这六个工具
        // 是「AI 有电脑、有眼睛、有嘴巴、有记性」的落点，缺一个就是用户侧断链。
        ("多模态生图", "image_generate"),
        ("多模态生视频", "video_generate"),
        ("音频转写", "audio_transcribe"),
        ("语音合成", "audio_speak"),
        ("操作录制", "auto_record"),
        ("操作回放", "auto_replay"),
        // 2026-10-24：本地生视频三条路径（代码打字 / 网页逐帧 / Manim）
        ("代码生视频", "code_video"),
        ("网页动效视频", "web_video"),
        ("Manim 动画", "manim_video"),
    ] {
        assert!(
            reg.has_tool(tool),
            "能力域「{domain}」缺失：{tool} 未注册进工具面"
        );
    }

    let _ = std::fs::remove_dir_all(&dir);
}

/// 历史别名兼容：注册非法名后，**旧名与新名都必须可派发**，且不再 WARN。
#[tokio::test]
async fn illegal_registration_name_keeps_legacy_alias_callable() {
    let mut reg = ToolRegistry::new();
    reg.register_local(crate::tools::make_local_tool(
        "legacy.dotted_name",
        "历史别名回归用工具",
        serde_json::json!({"type": "object", "properties": {}}),
        std::sync::Arc::new(|_args: &HashMap<String, String>| {
            Box::pin(async {
                Ok(ToolResult::Success {
                    data: "alias-ok".to_string(),
                    metadata: HashMap::new(),
                })
            })
        }),
    ));

    assert_eq!(
        reg.legacy_aliases().get("legacy.dotted_name"),
        Some(&"legacy_dotted_name".to_string()),
        "非法名必须被登记为历史别名"
    );
    for name in ["legacy.dotted_name", "legacy_dotted_name"] {
        assert!(reg.has_tool(name), "{name} 应可派发");
        let r = reg
            .execute_local_tool(name, &HashMap::new())
            .await
            .unwrap_or_else(|e| panic!("{name} 派发失败: {e}"));
        assert!(r.is_success(), "{name} 应执行成功");
    }

    // 移除后别名不得悬垂
    reg.remove_tool("legacy.dotted_name");
    assert!(!reg.has_tool("legacy_dotted_name"));
    assert!(!reg.has_tool("legacy.dotted_name"));
    assert!(
        reg.execute_local_tool("legacy.dotted_name", &HashMap::new())
            .await
            .is_err(),
        "移除后旧名不应再可派发"
    );
}

/// 回归：无论绑定 1 / 2 / 3 个工作区根，核心工具面都不得为空。
///
/// 真机事故（2026-10-23）：Blender 未安装让 `register_builtin_tools` 提前返回
/// Err，调用方只打一行日志，结果**一个工具都没注册**，子智能体退化成只能聊天。
/// 多根化之后再出现同类「注册链路静默失效」会更难发现，所以钉住这条不变量。
#[test]
fn tool_surface_is_never_empty_regardless_of_root_count() {
    let base = std::env::temp_dir().join(format!("mgt_roots_matrix_{}", uuid::Uuid::new_v4()));
    let roots: Vec<PathBuf> = (0..3)
        .map(|i| {
            let p = base.join(format!("r{i}"));
            std::fs::create_dir_all(&p).unwrap();
            p
        })
        .collect();
    for n in 1..=roots.len() {
        let mut reg = ToolRegistry::new();
        register_builtin_tools_with_roots(&mut reg, &roots[..n], None, None, None)
            .expect("注册不得失败");
        assert!(
            reg.local_tool_count() >= 20,
            "{n} 个根时工具数应 ≥20，实际 {}",
            reg.local_tool_count()
        );
        for name in ["read_file", "write_file", "shell_exec", "browser", "grep"] {
            assert!(reg.has_tool(name), "{n} 个根时缺少核心工具：{name}");
        }
    }
    let _ = std::fs::remove_dir_all(&base);
}

#[tokio::test]
async fn read_and_write_roundtrip() {
    let (reg, dir) = setup();
    let mut a = HashMap::new();
    put(&mut a, "path", "out.txt");
    put(&mut a, "content", "hello world");
    let r = reg.execute_local_tool("write_file", &a).await.unwrap();
    assert!(r.is_success(), "write should succeed");

    let mut b = HashMap::new();
    put(&mut b, "path", "out.txt");
    let r = reg.execute_local_tool("read_file", &b).await.unwrap();
    match r {
        ToolResult::Success { data, .. } => assert_eq!(data, "hello world"),
        _ => panic!("read failed"),
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// P0#1：同会话内重复读同一文件、且文件未改动时，第二次只回存根，不再重复下发全文。
///
/// 这条用例守的是**省 token 不许改变可读性**：
/// - 存根必须是 `Success`（"内容没变"不是"读取失败"，回 Err 会让模型去重试）；
/// - 存根不得夹带正文（否则省下来的 token 又花回去了）；
/// - `force=true` 必须能拿回全文（用户/模型要复核时不能被缓存挡住）；
/// - 文件一旦改动必须回全文（存根只对「真没变」生效，且 limit 要进键）。
#[tokio::test]
async fn read_file_dedupes_unchanged_reread_and_force_bypasses() {
    let (reg, dir) = setup();

    let mut a = HashMap::new();
    put(&mut a, "path", "hello.txt");
    match reg.execute_local_tool("read_file", &a).await.unwrap() {
        ToolResult::Success { data, .. } => assert_eq!(data, "line1\nline2\nline3\n"),
        other => panic!("首读应成功: {other:?}"),
    }

    // 第二次：文件没变、limit 也没变 → 存根（成功，但不带正文）
    match reg.execute_local_tool("read_file", &a).await.unwrap() {
        ToolResult::Success { data, .. } => {
            assert!(
                data.starts_with("[FILE_UNCHANGED]"),
                "未改动的重复读应回存根，实际: {data}"
            );
            assert!(
                !data.contains("line2"),
                "存根不得夹带正文，否则等于没省: {data}"
            );
        }
        other => panic!("重复读应是成功结果（存根不是错误）: {other:?}"),
    }

    // force=true：拒绝去重，必须拿回全文
    let mut f = HashMap::new();
    put(&mut f, "path", "hello.txt");
    put(&mut f, "force", "true");
    match reg.execute_local_tool("read_file", &f).await.unwrap() {
        ToolResult::Success { data, .. } => assert_eq!(data, "line1\nline2\nline3\n"),
        other => panic!("force=true 应拿回全文: {other:?}"),
    }

    // 文件改动后必须回全文 —— 存根只对「真没变」生效
    std::fs::write(dir.join("hello.txt"), "line1\nline2\nline3\nline4\n").unwrap();
    match reg.execute_local_tool("read_file", &a).await.unwrap() {
        ToolResult::Success { data, .. } => {
            assert!(data.contains("line4"), "改动后应回全文，实际: {data}")
        }
        other => panic!("改动后读应成功: {other:?}"),
    }

    // 不同 limit 是不同 payload，不得被去重吃掉
    std::fs::write(dir.join("hello.txt"), "line1\nline2\nline3\n").unwrap();
    let mut l = HashMap::new();
    put(&mut l, "path", "hello.txt");
    put(&mut l, "limit", "1");
    match reg.execute_local_tool("read_file", &l).await.unwrap() {
        ToolResult::Success { data, .. } => assert_eq!(data, "line1"),
        other => panic!("limit=1 读应成功: {other:?}"),
    }

    let _ = std::fs::remove_dir_all(&dir);
}

/// P2-9 多项目工作区：文件域工具跨根读写；新建文件仍落主根。
///
/// 这是「工具侧多根」的端到端证据：读附加根已有文件 → 改附加根文件 →
/// 写新文件落主根 → list_dir 无参时能看到两个根。
#[tokio::test]
async fn multi_root_tools_rw_across_roots() {
    let base = std::env::temp_dir().join(format!("marguerite_multiroot_{}", uuid::Uuid::new_v4()));
    let primary = base.join("primary");
    let extra = base.join("extra");
    std::fs::create_dir_all(&primary).unwrap();
    std::fs::create_dir_all(&extra).unwrap();
    std::fs::write(primary.join("mine.txt"), "primary\n").unwrap();
    std::fs::write(extra.join("theirs.txt"), "line-extra\n").unwrap();

    let mut reg = ToolRegistry::new();
    register_builtin_tools_with_roots(
        &mut reg,
        &[primary.clone(), extra.clone()],
        None,
        None,
        None,
    )
    .unwrap();

    // 1) 读附加根已有文件（相对路径按根顺序命中真实存在的根）
    let mut a = HashMap::new();
    put(&mut a, "path", "theirs.txt");
    match reg.execute_local_tool("read_file", &a).await.unwrap() {
        ToolResult::Success { data, .. } => assert!(data.contains("line-extra"), "{data}"),
        other => panic!("read extra root failed: {other:?}"),
    }

    // 2) 改附加根文件：必须写回附加根，不能在主根造一个同名空文件
    let mut e = HashMap::new();
    put(&mut e, "path", "theirs.txt");
    put(&mut e, "old_string", "line-extra");
    put(&mut e, "new_string", "line-edited");
    assert!(reg
        .execute_local_tool("edit_file", &e)
        .await
        .unwrap()
        .is_success());
    let extra_text = std::fs::read_to_string(extra.join("theirs.txt")).unwrap();
    assert!(extra_text.contains("line-edited"), "{extra_text}");
    assert!(
        !primary.join("theirs.txt").exists(),
        "不得在主根凭空创建同名文件"
    );

    // 3) 新文件落主根（与单根时代的语义一致）
    let mut w = HashMap::new();
    put(&mut w, "path", "brand-new.txt");
    put(&mut w, "content", "new");
    assert!(reg
        .execute_local_tool("write_file", &w)
        .await
        .unwrap()
        .is_success());
    assert!(primary.join("brand-new.txt").exists());
    assert!(!extra.join("brand-new.txt").exists());

    // 4) 无参 list_dir 同时展示两个根
    let r = reg
        .execute_local_tool("list_dir", &HashMap::new())
        .await
        .unwrap();
    match r {
        ToolResult::Success { data, .. } => {
            assert!(data.contains("mine.txt"), "{data}");
            assert!(data.contains("theirs.txt"), "{data}");
        }
        other => panic!("list_dir multi-root failed: {other:?}"),
    }

    let _ = std::fs::remove_dir_all(&base);
}

#[tokio::test]
async fn edit_file_replaces() {
    let (reg, dir) = setup();
    let mut e = HashMap::new();
    put(&mut e, "path", "hello.txt");
    put(&mut e, "old_string", "line2");
    put(&mut e, "new_string", "LINE_TWO");
    let r = reg.execute_local_tool("edit_file", &e).await.unwrap();
    assert!(r.is_success());

    let mut b = HashMap::new();
    put(&mut b, "path", "hello.txt");
    let r = reg.execute_local_tool("read_file", &b).await.unwrap();
    match r {
        ToolResult::Success { data, .. } => assert!(data.contains("LINE_TWO")),
        _ => panic!("read failed"),
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn apply_patch_applies_hunks() {
    let (reg, dir) = setup();
    let mut w = HashMap::new();
    put(&mut w, "path", "src/app.rs");
    put(
        &mut w,
        "content",
        "fn main() {\n    println!(\"a\");\n    println!(\"b\");\n}\n",
    );
    assert!(reg
        .execute_local_tool("write_file", &w)
        .await
        .unwrap()
        .is_success());

    let patch = "--- a/src/app.rs\n+++ b/src/app.rs\n@@ -2,3 +2,4 @@\n-    println!(\"b\");\n+    println!(\"B\");\n+    println!(\"c\");\n }\n";
    let mut a = HashMap::new();
    put(&mut a, "patch", patch);
    let r = reg.execute_local_tool("apply_patch", &a).await.unwrap();
    assert!(r.is_success(), "apply_patch 应成功: {r:?}");

    let mut b = HashMap::new();
    put(&mut b, "path", "src/app.rs");
    let r = reg.execute_local_tool("read_file", &b).await.unwrap();
    match r {
        ToolResult::Success { data, .. } => {
            assert!(data.contains("println!(\"B\")"), "got: {data}");
            assert!(data.contains("println!(\"c\")"), "got: {data}");
            assert!(!data.contains("println!(\"b\")"), "got: {data}");
        }
        _ => panic!("read failed"),
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn apply_hunks_rejects_mismatched_context() {
    let patch = "@@ -1,1 +1,1 @@\n-不存在的行\n+替换行\n";
    assert!(apply_hunks("fn main() {}", patch).is_err());
}

/// 上游 freeform 语法必须在解析前被识别，并给出「改用 unified diff」的可执行指令。
#[test]
fn codex_freeform_patch_is_rejected_with_actionable_hint() {
    let patch =
        "*** Begin Patch\n*** Update File: src/app.rs\n@@\n-    old\n+    new\n*** End Patch\n";
    let hint = reject_codex_freeform_patch(patch).expect("必须识别为 freeform 误用");
    assert!(
        hint.contains("unified diff"),
        "提示必须指明正确语法: {hint}"
    );
    assert!(hint.contains("@@ -"), "提示必须给出 hunk 头形状: {hint}");

    // 首行直接是文件段（漏了 Begin Patch）同样要拦。
    let no_envelope = "*** Update File: a.rs\n@@\n-a\n+b\n";
    assert!(reject_codex_freeform_patch(no_envelope).is_some());
}

/// 合法 unified diff 的新增行内容即使长得像 envelope 标记，也不得误判。
#[test]
fn codex_marker_inside_added_line_is_not_treated_as_freeform() {
    let patch =
        "--- a/src/a.rs\n+++ b/src/a.rs\n@@ -1,1 +1,2 @@\n fn main() {}\n+// *** Begin Patch\n";
    assert!(
        reject_codex_freeform_patch(patch).is_none(),
        "正文里的同名字符串不是 envelope，不能误杀"
    );
}

/// 端到端：模型投递 freeform 补丁时，工具返回 INVALID_PARAMS 而不是含糊的 hunk 错误。
#[tokio::test]
async fn apply_patch_rejects_codex_freeform_with_structured_code() {
    let (reg, dir) = setup();
    let mut a = HashMap::new();
    put(
        &mut a,
        "patch",
        "*** Begin Patch\n*** Add File: src/new.rs\n+fn main() {}\n*** End Patch\n",
    );
    let r = reg.execute_local_tool("apply_patch", &a).await.unwrap();
    match r {
        ToolResult::Error { code, message } => {
            assert_eq!(code, "INVALID_PARAMS");
            assert!(
                message.contains("unified diff"),
                "错误必须可照做，实际: {message}"
            );
        }
        other => panic!("freeform 补丁必须被拒，实际: {other:?}"),
    }
    assert!(
        !dir.join("src/new.rs").exists(),
        "被拒的补丁不得产生任何落盘副作用"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/* ── B1-02：todo_write 契约密度（原生数组 / 兼容旧字符串 / status 校验 / explanation） ── */

/// token 读数：描述扩写后的 schema 占用不得超过原占用的 4 倍（=增量 ≤ 原 token 的 3 倍）。
#[test]
fn todo_write_schema_token_delta_within_budget() {
    use crate::agent::tool_schema::estimate_tool_schema_tokens;
    use crate::model::llm::ToolDef;

    let old_desc = "写入/读取结构化任务清单（对齐 todo_write 机制）。action=set(替换清单)|get(读取)。set 时 items 为 JSON 数组 [{step,status}]，status=completed|in_progress|pending。持久化到 .marguerite/todos.json。参数: action(必填), items(set 时必填，JSON 数组字符串)";
    let old_schema = json!({"type":"object","properties":{
        "action":{"type":"string","enum":["set","get"]},
        "items":{"type":"string"}
    },"required":["action"]});
    let tool = todo_write_tool(RootSet::new(vec![std::env::temp_dir()]));
    let before = estimate_tool_schema_tokens(&[ToolDef {
        name: "todo_write".to_string(),
        description: old_desc.to_string(),
        parameters: old_schema,
    }]);
    let after = estimate_tool_schema_tokens(&[ToolDef {
        name: "todo_write".to_string(),
        description: tool.description().to_string(),
        parameters: tool.input_schema(),
    }]);
    println!(
        "todo_write_token_delta before={before} after={after} delta={}",
        after.saturating_sub(before)
    );
    assert!(
        after <= before.saturating_mul(4),
        "描述扩写超预算：before={before}, after={after}（上限 4x）"
    );
}

/// 原生数组（模型按 schema 直接给 array）必须可解析，落盘为 {items, explanation}。
#[tokio::test]
async fn todo_write_accepts_native_array() {
    let (reg, dir) = setup();
    let mut a = HashMap::new();
    put(&mut a, "action", "set");
    put(
        &mut a,
        "items",
        r#"[{"step":"读需求","status":"completed"},{"step":"写代码","status":"in_progress"},{"step":"验证","status":"pending"}]"#,
    );
    let r = reg.execute_local_tool("todo_write", &a).await.unwrap();
    match r {
        ToolResult::Success { data, .. } => {
            assert!(data.contains("completed 1"), "{data}");
            assert!(data.contains("in_progress 1"), "{data}");
        }
        other => panic!("原生数组应可写入，实际: {other:?}"),
    }
    let saved: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join(".marguerite/todos.json")).unwrap())
            .unwrap();
    assert_eq!(saved["items"].as_array().unwrap().len(), 3);
    let _ = std::fs::remove_dir_all(&dir);
}

/// 旧调用习惯（JSON 字符串 / 双重编码 / {items:[...]} 包装）必须继续可用。
#[tokio::test]
async fn todo_write_accepts_legacy_json_string() {
    let (reg, dir) = setup();
    // 双重编码：值本身是「一段 JSON 数组文本」。
    let double_encoded =
        serde_json::to_string(r#"[{"step":"旧格式","status":"completed"}]"#).unwrap();
    assert!(double_encoded.starts_with('"'));
    let parsed = parse_todo_items(&double_encoded).expect("双重编码必须兼容");
    assert_eq!(parsed.len(), 1);
    assert_eq!(parsed[0]["status"], "completed");

    // 包装对象 + 字符串简写项。
    let wrapped = parse_todo_items(r#"{"items":["只写一段文本"]}"#).expect("包装对象必须兼容");
    assert_eq!(wrapped[0]["step"], "只写一段文本");
    assert_eq!(wrapped[0]["status"], "pending");

    let mut a = HashMap::new();
    put(&mut a, "action", "set");
    put(
        &mut a,
        "items",
        r#"[{"step":"旧格式","status":"completed"}]"#,
    );
    assert!(reg
        .execute_local_tool("todo_write", &a)
        .await
        .unwrap()
        .is_success());
    let _ = std::fs::remove_dir_all(&dir);
}

/// 描述承诺「同一时刻最多一个 in_progress」，解析层必须真的兑现。
///
/// 反例价值：只在描述里写、代码不校验时，模型可以交出一份两个 in_progress 的清单，
/// 看板会如实显示成「同时在推两件事」—— 用户看到的就是假进度。
#[test]
fn todo_items_reject_multiple_in_progress() {
    let two = r#"[{"step":"甲","status":"in_progress"},{"step":"乙","status":"in_progress"}]"#;
    let err = parse_todo_items(two).expect_err("两个 in_progress 必须拒绝");
    assert!(err.contains("只能有一个"), "报错要说清规则：{err}");
    assert!(
        err.contains("甲") && err.contains("乙"),
        "要点名冲突项：{err}"
    );

    // 一个 in_progress + 若干其它状态仍然合法。
    let ok_one = r#"[{"step":"甲","status":"in_progress"},{"step":"乙","status":"pending"},{"step":"丙","status":"completed"}]"#;
    let parsed = parse_todo_items(ok_one).expect("单个 in_progress 必须通过");
    assert_eq!(parsed.len(), 3);

    // 零个 in_progress 也合法（全部完成或全部未开始）。
    assert!(parse_todo_items(r#"[{"step":"甲","status":"completed"}]"#).is_ok());
}

/// 非法 status 必须拒绝且不落盘；explanation 缺省不报错、给出时随清单保存。
#[tokio::test]
async fn todo_write_rejects_invalid_status_and_optional_explanation() {
    let (reg, dir) = setup();
    let mut bad = HashMap::new();
    put(&mut bad, "action", "set");
    put(&mut bad, "items", r#"[{"step":"x","status":"blocked"}]"#);
    match reg.execute_local_tool("todo_write", &bad).await.unwrap() {
        ToolResult::Error { code, message } => {
            assert_eq!(code, "INVALID_PARAMS");
            assert!(message.contains("blocked"), "{message}");
            assert!(
                message.contains("completed|in_progress|pending"),
                "{message}"
            );
        }
        other => panic!("非法 status 必须被拒，实际: {other:?}"),
    }
    assert!(
        !dir.join(".marguerite/todos.json").exists(),
        "被拒的清单不得落盘"
    );

    let mut ok_args = HashMap::new();
    put(&mut ok_args, "action", "set");
    put(&mut ok_args, "items", r#"[{"step":"x"}]"#);
    let r = reg
        .execute_local_tool("todo_write", &ok_args)
        .await
        .unwrap();
    assert!(r.is_success(), "explanation 缺省不应报错: {r:?}");

    let mut with_note = HashMap::new();
    put(&mut with_note, "action", "set");
    put(
        &mut with_note,
        "items",
        r#"[{"step":"y","status":"pending"}]"#,
    );
    put(&mut with_note, "explanation", "范围变化");
    assert!(reg
        .execute_local_tool("todo_write", &with_note)
        .await
        .unwrap()
        .is_success());
    let saved: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join(".marguerite/todos.json")).unwrap())
            .unwrap();
    assert_eq!(saved["explanation"], "范围变化");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn glob_matches_patterns() {
    assert!(glob_matches("**/*.rs", "src/main.rs"));
    assert!(glob_matches("**/*.rs", "main.rs"));
    assert!(glob_matches("src/*.ts", "src/app.ts"));
    assert!(!glob_matches("src/*.ts", "src/nested/app.ts"));
    assert!(glob_matches("src/**/*.ts", "src/nested/app.ts"));
    assert!(glob_matches("*.md", "README.md"));
    assert!(glob_matches("f?o.rs", "foo.rs"));
    assert!(!glob_matches("f?o.rs", "fooo.rs"));
}

#[tokio::test]
async fn todo_write_roundtrip() {
    let (reg, dir) = setup();
    let mut s = HashMap::new();
    put(&mut s, "action", "set");
    put(
        &mut s,
        "items",
        r#"[{"step":"读测试","status":"completed"},{"step":"写代码","status":"in_progress"}]"#,
    );
    let r = reg.execute_local_tool("todo_write", &s).await.unwrap();
    assert!(r.is_success(), "todo_write set 应成功: {r:?}");

    let mut g = HashMap::new();
    put(&mut g, "action", "get");
    let r = reg.execute_local_tool("todo_write", &g).await.unwrap();
    match r {
        ToolResult::Success { data, .. } => {
            assert!(data.contains("写代码"), "get 应读回清单: {data}");
            assert!(data.contains("in_progress"), "get 应含状态: {data}");
        }
        _ => panic!("todo_write get 失败"),
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn grep_finds_match() {
    let (reg, dir) = setup();
    let mut g = HashMap::new();
    put(&mut g, "pattern", "line3");
    let r = reg.execute_local_tool("grep", &g).await.unwrap();
    match r {
        ToolResult::Success { data, .. } => {
            assert!(data.contains("hello.txt:3:line3"), "got: {}", data)
        }
        _ => panic!("grep failed"),
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// 回归：`path` 指向单个文件时必须搜该文件本身。
/// 旧实现对 file 调 read_dir 静默失败 → 恒 0 match(es)（审计场景高频踩坑）。
#[tokio::test]
async fn grep_path_can_point_to_single_file() {
    let (reg, dir) = setup();
    let mut g = HashMap::new();
    put(&mut g, "pattern", "line2");
    put(&mut g, "path", "hello.txt");
    let r = reg.execute_local_tool("grep", &g).await.unwrap();
    match r {
        ToolResult::Success { data, .. } => {
            assert!(data.contains("hello.txt:2:line2"), "got: {}", data);
            assert!(data.starts_with("1 match(es)"), "got: {}", data);
        }
        _ => panic!("grep failed"),
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn json_query_extracts() {
    let (reg, dir) = setup();
    let mut q = HashMap::new();
    put(&mut q, "json", r#"{"a":{"b":[10,20,30]}}"#);
    put(&mut q, "path", "a.b.1");
    let r = reg.execute_local_tool("json_query", &q).await.unwrap();
    match r {
        ToolResult::Success { data, .. } => assert_eq!(data, "20"),
        _ => panic!("json_query failed"),
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn diff_produces_change_lines() {
    let (reg, dir) = setup();
    let mut d = HashMap::new();
    put(&mut d, "old", "a\nb\nc");
    put(&mut d, "new", "a\nB\nc\nd");
    let r = reg.execute_local_tool("diff", &d).await.unwrap();
    match r {
        ToolResult::Success { data, .. } => {
            assert!(data.contains("- b"));
            assert!(data.contains("+ B"));
            assert!(data.contains("+ d"));
        }
        _ => panic!("diff failed"),
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn path_escape_rejected() {
    let (reg, dir) = setup();
    let mut a = HashMap::new();
    put(&mut a, "path", "../../etc/passwd");
    put(&mut a, "content", "x");
    let r = reg.execute_local_tool("write_file", &a).await;
    assert!(r.is_err(), "path escape must be rejected");
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn list_and_find_work() {
    let (reg, dir) = setup();
    let r = reg
        .execute_local_tool("list_dir", &HashMap::new())
        .await
        .unwrap();
    assert!(r.is_success());

    let mut f = HashMap::new();
    put(&mut f, "name", "hello.txt");
    let r = reg.execute_local_tool("find_files", &f).await.unwrap();
    match r {
        ToolResult::Success { data, .. } => assert!(data.contains("hello.txt")),
        _ => panic!("find failed"),
    }
    let _ = std::fs::remove_dir_all(&dir);
}
