//! dsh 插件工具：把 `@deepseek-ai/dsh` 生态里的**真插件方法**暴露成工具。
//!
//! 与 `harness::dsh_bridge`（把 dsh 插件的声明翻译成我们自己的 hook）不同，
//! 这里走的是**真执行**：起 Node 宿主、加载包、调用方法。宿主的行为契约见
//! `tools/dsh-host/host.mjs`；超时与失败关闭的语义见
//! `harness::dsh_plugin_host`。

use super::*;

/// 构造 `dsh_plugin` 工具。
///
/// `workspace` 只用于发现宿主脚本（`<ws>/tools/dsh-host/host.mjs`）与插件根
/// （`<ws>/.dsh/node_modules`）；两者都可用环境变量覆盖，见 `DshPluginHost::discover`。
pub(crate) fn dsh_plugin_tool(workspace: PathBuf) -> Box<dyn ToolExecutor> {
    boxed(
        "dsh_plugin",
        "调用 dsh（DeepSeek Harness）插件包的一个方法（真执行：Node 宿主加载该包并调用）。\
         参数: plugin(包名或绝对路径，必填), method(方法名，必填), \
         args(位置参数 JSON 数组，默认 []), timeout_ms(默认 8000，200..120000)。\
         失败关闭：加载失败/方法不存在/抛错/超时都会返回错误码，不会给空结果。",
        json!({
            "type": "object",
            "properties": {
                "plugin": {"type": "string"},
                "method": {"type": "string"},
                "args": {"type": "string", "description": "位置参数 JSON 数组，例如 [{\"role\":\"user\",\"content\":[]}]"},
                "timeout_ms": {"type": "number"}
            },
            "required": ["plugin", "method"]
        }),
        Arc::new(move |args| {
            let workspace = workspace.clone();
            Box::pin(async move {
                let plugin = args.get("plugin").cloned().unwrap_or_default();
                if plugin.trim().is_empty() {
                    return err("dsh_plugin 需要非空 plugin".into(), "INVALID_PARAMS");
                }
                let method = args.get("method").cloned().unwrap_or_default();
                if method.trim().is_empty() {
                    return err("dsh_plugin 需要非空 method".into(), "INVALID_PARAMS");
                }
                let call_args: serde_json::Value = match args.get("args") {
                    Some(raw) if !raw.trim().is_empty() => match serde_json::from_str(raw) {
                        Ok(value) => value,
                        Err(error) => {
                            return err(
                                format!("args 必须是合法 JSON（位置参数数组）: {error}"),
                                "INVALID_PARAMS",
                            )
                        }
                    },
                    _ => json!([]),
                };
                if !call_args.is_array() {
                    return err("args 必须是 JSON 数组".into(), "INVALID_PARAMS");
                }
                let timeout_ms = args
                    .get("timeout_ms")
                    .and_then(|raw| raw.parse::<u64>().ok())
                    .unwrap_or(8_000)
                    .clamp(200, 120_000);

                let host =
                    match crate::harness::dsh_plugin_host::DshPluginHost::discover(&workspace) {
                        Ok(host) => host,
                        Err(error) => return err(error.to_string(), error.code()),
                    };
                match host
                    .call(
                        &plugin,
                        &method,
                        call_args,
                        Duration::from_millis(timeout_ms),
                    )
                    .await
                {
                    Ok(value) => {
                        ok(serde_json::to_string(&value).unwrap_or_else(|_| value.to_string()))
                    }
                    Err(error) => err(error.to_string(), error.code()),
                }
            })
        }),
    )
}
