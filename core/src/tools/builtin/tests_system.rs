//! Tests for builtin tools (split from original tests.rs)

use super::*;

use super::tests::{put, setup};

#[tokio::test]
async fn memory_save_search_roundtrip() {
    let dir = std::env::temp_dir().join(format!("marguerite_mem_{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let db = dir.join("mem.db");
    let mut reg = ToolRegistry::new();
    for t in memory_tools(db.clone()) {
        reg.register_local(t);
    }

    let mut s = HashMap::new();
    put(
        &mut s,
        "body",
        "Rust 的所有权模型保证了内存安全，无需垃圾回收。",
    );
    put(&mut s, "title", "Rust 所有权");
    put(&mut s, "kind", "pattern");
    put(&mut s, "tags", "rust,memory");
    let r = reg.execute_local_tool("memory_save", &s).await.unwrap();
    assert!(r.is_success(), "save failed");

    let mut q = HashMap::new();
    put(&mut q, "query", "Rust 内存安全");
    let r = reg.execute_local_tool("memory_search", &q).await.unwrap();
    match r {
        ToolResult::Success { data, .. } => {
            assert!(data.contains("Rust 所有权"), "got: {data}")
        }
        _ => panic!("memory_search failed"),
    }

    let mut l = HashMap::new();
    put(&mut l, "kind", "pattern");
    let r = reg.execute_local_tool("memory_list", &l).await.unwrap();
    match r {
        ToolResult::Success { data, .. } => {
            assert!(data.contains("Rust 所有权"), "got: {data}")
        }
        _ => panic!("memory_list failed"),
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn memory_tools_open_sqlite_file_not_data_dir() {
    // 正控：工具打开的是**库文件**，与 gateway/memory.rs 的 ExperienceLedger 同源。
    // `memory_db_path()` 在 test 下优先读进程级 `MARGUERITE_DATA_DIR`；若与设置该
    // 环境变量的用例并行，会串到别人的目录。持全局串行闸，保证线程局部覆盖生效。
    let _serial = crate::tests::test_serialization::lock().await;
    let dir = std::env::temp_dir().join(format!("marguerite_mem_{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    crate::persistence::config::Config::set_config_dir_override(dir.clone());

    let db = memory_db_path();
    assert!(
        db.ends_with("marguerite_experience.db"),
        "记忆工具必须打开 SQLite 文件而不是数据目录：{}",
        db.display()
    );

    let mut reg = ToolRegistry::new();
    for t in memory_tools(db.clone()) {
        reg.register_local(t);
    }
    let mut s = HashMap::new();
    put(&mut s, "body", "记忆工具写入的正文：量子纠缠实验记录");
    put(&mut s, "title", "量子纠缠");
    put(&mut s, "kind", "pattern");
    let r = reg.execute_local_tool("memory_save", &s).await.unwrap();
    assert!(r.is_success(), "save failed: {r:?}");
    assert!(db.is_file(), "库文件必须真实落盘：{}", db.display());

    let mut q = HashMap::new();
    put(&mut q, "query", "量子纠缠");
    let r = reg.execute_local_tool("memory_search", &q).await.unwrap();
    match r {
        ToolResult::Success { data, .. } => {
            assert!(data.contains("量子纠缠实验记录"), "got: {data}")
        }
        _ => panic!("memory_search failed"),
    }

    crate::persistence::OVERRIDE_CONFIG_DIR.with(|c| *c.borrow_mut() = None);
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn rpc_ledger_and_memory_tools_share_one_db() {
    // 同库证明：RPC 侧（gateway/memory.rs 同一 open_ledger 口径）写入的记忆，
    // 记忆工具能直接搜到；两边路径只要分叉，这条就红。
    // 同 `memory_tools_open_sqlite_file_not_data_dir`：路径依赖线程局部覆盖，
    // 必须与修改 `MARGUERITE_DATA_DIR` 的用例串行，否则会读到被临时改写的全局目录。
    let _serial = crate::tests::test_serialization::lock().await;
    let dir = std::env::temp_dir().join(format!("marguerite_mem_{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    crate::persistence::config::Config::set_config_dir_override(dir.clone());

    let db = memory_db_path();
    let mut ledger = crate::memory::ExperienceLedger::new(&db);
    ledger.init().expect("RPC 侧台账应能打开");
    ledger
        .record(
            crate::memory::ExperienceKind::from_kind_str("pattern"),
            "RPC 写入的经验",
            "这条记忆由 memory.save 写入，工具侧必须能检索到。",
            &[],
            "rpc-shared-db",
        )
        .expect("RPC 侧写入");

    let mut reg = ToolRegistry::new();
    for t in memory_tools(db) {
        reg.register_local(t);
    }
    let mut q = HashMap::new();
    put(&mut q, "query", "RPC 写入的经验");
    let r = reg.execute_local_tool("memory_search", &q).await.unwrap();
    match r {
        ToolResult::Success { data, .. } => assert!(
            data.contains("RPC 写入的经验"),
            "工具与 RPC 必须共用同一个库，got: {data}"
        ),
        _ => panic!("memory_search failed"),
    }

    crate::persistence::OVERRIDE_CONFIG_DIR.with(|c| *c.borrow_mut() = None);
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn directory_path_makes_memory_tools_fail_loudly() {
    // 负控：把数据目录当库文件时，工具必须显式报错，不许伪装成成功或空结果。
    let dir = std::env::temp_dir().join(format!("marguerite_mem_{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut reg = ToolRegistry::new();
    for t in memory_tools(dir.clone()) {
        reg.register_local(t);
    }
    let mut s = HashMap::new();
    put(&mut s, "body", "不应写入任何地方");
    match reg.execute_local_tool("memory_save", &s).await {
        Ok(result) => assert!(result.is_error(), "目录当库文件必须报错，got: {result:?}"),
        Err(e) => assert!(
            e.to_string().contains("memory init"),
            "必须是打开库失败的明确错误，got: {e}"
        ),
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn memory_save_requires_body() {
    let dir = std::env::temp_dir().join(format!("marguerite_mem_{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut reg = ToolRegistry::new();
    for t in memory_tools(dir.join("mem.db")) {
        reg.register_local(t);
    }
    let r = reg
        .execute_local_tool("memory_save", &HashMap::new())
        .await
        .unwrap();
    assert!(r.is_error(), "empty body must be rejected");
    let _ = std::fs::remove_dir_all(&dir);
}

// ---- 系统级鼠标键盘控制（system_control）----

#[test]
fn sendkeys_for_maps_keys_and_combos() {
    assert_eq!(sendkeys_for("enter").as_deref(), Some("{ENTER}"));
    assert_eq!(sendkeys_for("f5").as_deref(), Some("{F5}"));
    assert_eq!(sendkeys_for("ctrl+c").as_deref(), Some("^c"));
    assert_eq!(sendkeys_for("alt+tab").as_deref(), Some("%{TAB}"));
    assert_eq!(sendkeys_for("ctrl+shift+p").as_deref(), Some("^+p"));
    assert_eq!(sendkeys_for("a").as_deref(), Some("a"));
    assert!(sendkeys_for("boguskey").is_none());
}

#[test]
fn system_control_ps_builds_scripts() {
    let mut a = HashMap::new();
    put(&mut a, "x", "100");
    put(&mut a, "y", "200");
    let ps = system_control_ps("mouse_move", &a).unwrap();
    assert!(ps.contains("[MgtSC]::SetCursorPos(100,200)"), "ps=[{ps}]");

    let mut a = HashMap::new();
    put(&mut a, "x", "10");
    put(&mut a, "y", "20");
    put(&mut a, "button", "right");
    put(&mut a, "double", "1");
    let ps = system_control_ps("mouse_click", &a).unwrap();
    assert!(ps.contains("SetCursorPos(10,20)"));
    assert!(ps.contains("0x8"));
    assert!(ps.contains("0x10"));
    // double → 两次 down/up（共 4 次 [MgtSC]::mouse_event 调用）
    assert_eq!(ps.matches("[MgtSC]::mouse_event").count(), 4);

    let mut a = HashMap::new();
    put(&mut a, "lines", "-3");
    let ps = system_control_ps("mouse_scroll", &a).unwrap();
    assert!(ps.contains("0x0800"));

    let ps = system_control_ps("mouse_pos", &HashMap::new()).unwrap();
    assert!(ps.contains("GetCursorPos"));
    let ps = system_control_ps("screen_size", &HashMap::new()).unwrap();
    assert!(ps.contains("GetSystemMetrics(0)"));

    let mut a = HashMap::new();
    put(&mut a, "key", "ctrl+s");
    let ps = system_control_ps("key_press", &a).unwrap();
    assert!(ps.contains("SendWait('^s')"));

    let mut a = HashMap::new();
    put(&mut a, "text", "hello 'world'");
    let ps = system_control_ps("type_text", &a).unwrap();
    // 文本直接内联（单引号字面量），不再经进程级 env；`'` 须被转义为 `''`
    assert!(ps.contains("SetText('hello ''world''')"), "ps=[{ps}]");
    assert!(!ps.contains("MARG_SYS_TEXT"), "不应再依赖进程级 env: {ps}");

    // monitors：应枚举 AllScreens
    let ps = system_control_ps("monitors", &HashMap::new()).unwrap();
    assert!(ps.contains("AllScreens"), "ps=[{ps}]");

    // screenshot 无 out → 报错
    assert!(system_control_ps("screenshot", &HashMap::new()).is_err());
    // screenshot：默认全屏 + 无 OCR
    let mut a = HashMap::new();
    put(&mut a, "out", "shot.png");
    let ps = system_control_ps("screenshot", &a).unwrap();
    assert!(ps.contains("CopyFromScreen"), "ps=[{ps}]");
    // 输出路径直接内联（单引号字面量），不再经进程级 env
    assert!(ps.contains("$out='shot.png'"), "ps=[{ps}]");
    assert!(!ps.contains("MARG_SYS_OUT"), "不应再依赖进程级 env: {ps}");
    assert!(!ps.contains("Windows.Media.Ocr"), "默认不应含 OCR: {ps}");
    // screenshot + monitor + ocr
    let mut a = HashMap::new();
    put(&mut a, "out", "shot.png");
    put(&mut a, "monitor", "1");
    put(&mut a, "ocr", "1");
    let ps = system_control_ps("screenshot", &a).unwrap();
    assert!(ps.contains("$screens[$monitor]"), "应支持指定显示器: {ps}");
    assert!(ps.contains("Windows.Media.Ocr"), "ocr=1 应含 OCR 逻辑");

    assert!(system_control_ps("bogus", &HashMap::new()).is_err());
    // 缺参数路径应报错（不触发 PowerShell）
    assert!(system_control_ps("mouse_move", &HashMap::new()).is_err());
}

#[tokio::test]
async fn system_control_rejects_invalid_params_before_powershell() {
    let (reg, dir) = setup();
    assert!(reg.has_tool("system_control"), "system_control 应已注册");
    // 缺 action → INVALID_PARAMS
    let r = reg
        .execute_local_tool("system_control", &HashMap::new())
        .await
        .unwrap();
    assert!(r.is_error());
    // mouse_move 缺 x/y → INVALID_PARAMS（在启动 PowerShell 前拦截，无副作用）
    let mut a = HashMap::new();
    put(&mut a, "action", "mouse_move");
    let r = reg.execute_local_tool("system_control", &a).await.unwrap();
    match r {
        ToolResult::Error { code, .. } => assert_eq!(code, "INVALID_PARAMS"),
        _ => panic!("expected INVALID_PARAMS"),
    }
    let _ = std::fs::remove_dir_all(&dir);
}
