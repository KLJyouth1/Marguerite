//! 自然语言 → 受限 JSON 计划 → ACP browser.evaluate 真实 UI 命令。
//!
//! 计划由生产 AgentRuntime 生成；浏览器调用经回环 ACP tools.invoke，
//! 与前面实测可用的 ToolRegistry 路径一致，不读取用户 token。

use anyhow::{anyhow, Result};
use chrono::Utc;
use marguerite_core::agent::runtime::AgentRuntime;
use marguerite_core::events::EventBus;
use marguerite_core::persistence::config::Config;
use serde_json::{json, Value};
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;

#[tokio::main]
async fn main() -> Result<()> {
    let session = "agent:main:cli:nl-six".to_string();
    let _preflight = marguerite_core::persistence::upgrade_guard::startup_preflight()?;
    let config = Config::load()?;
    marguerite_core::guard::elevated::global()
        .set(&session, Some("bypass"))
        .map_err(anyhow::Error::msg)?;

    let mut runtime = AgentRuntime::new(config);
    runtime.init()?;
    runtime.set_event_bus(Arc::new(EventBus::default()), session.clone());

    // 测试前置：先归一到 7 天，确保后面的自然语言命令产生可观察的 7 → 30 变化。
    // 该 setup 不属于模型计划；模型仍然只生成并执行下面白名单中的三条命令。
    let setup = acp_evaluate(
        "(async()=>{for(let i=0;i<100;i++){if(window.MargueriteWorkbenchCommands&&Number(document.querySelector('.tools-stats .tools-stat b')?.textContent)>0)break;await new Promise(r=>setTimeout(r,100))}return window.MargueriteWorkbenchCommands.execute({name:'preferences.set',args:{key:'usage.range',value:'7'},request_key:'nl-six-setup-'+Date.now()})})".to_string(),
    )
    .await?;
    println!("SETUP={setup}");

    let prompt = "把用户原话转换成 JSON 数组，只输出 JSON，不要 Markdown，不要解释。\
数组元素形如 {\"name\":\"workflow.select\",\"args\":{...}}。\
用户原话：工具页只显示 browser 工具并打开它的详情，然后去用量页把范围设为 30 天。\
必须且只能按顺序使用以下三个命令：\
1) workflow.select，参数 {\"query\":\"browser\",\"source\":\"builtin\",\"status\":\"all\",\"tool_name\":\"browser\",\"open_detail\":true}；\
2) ui.view.navigate，参数 {\"route\":\"/usage\"}；\
3) preferences.set，参数 {\"key\":\"usage.range\",\"value\":\"30\"}。";
    let raw = runtime.process_input(prompt).await?.to_string();
    let start = raw
        .find('[')
        .ok_or_else(|| anyhow!("模型未返回 JSON 数组：{raw}"))?;
    let end = raw
        .rfind(']')
        .ok_or_else(|| anyhow!("模型 JSON 数组未闭合：{raw}"))?;
    let plan: Vec<Value> = serde_json::from_str(&raw[start..=end])
        .map_err(|error| anyhow!("模型计划 JSON 无效：{error}；原文={raw}"))?;
    if plan.len() != 3 {
        return Err(anyhow!("模型计划必须恰好三条命令：{raw}"));
    }

    let run_id = format!(
        "nl-six-{}-{}",
        std::process::id(),
        Utc::now().timestamp_millis()
    );
    let mut receipts = Vec::new();
    for (index, command) in plan.iter().enumerate() {
        let name = command
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or_default();
        if !matches!(
            name,
            "workflow.select" | "ui.view.navigate" | "preferences.set"
        ) {
            return Err(anyhow!("模型计划含禁止命令：{name}"));
        }
        let args = command.get("args").cloned().unwrap_or_else(|| json!({}));
        if !args.is_object() {
            return Err(anyhow!("命令 args 必须是对象：{command}"));
        }
        let js = format!(
            "window.MargueriteWorkbenchCommands.execute({{name:{},args:{},request_key:'{}-{}'}})",
            serde_json::to_string(&name)?,
            serde_json::to_string(&args)?,
            run_id,
            index + 1,
        );
        let data = acp_evaluate(js).await?;
        println!("COMMAND_{}={}", index + 1, data);
        receipts.push(json!({"name": name, "args": args, "receipt": data}));
    }

    let verification = acp_evaluate(
        "(async()=>{for(let i=0;i<50&&!document.querySelector('.usage-stage');i++)await new Promise(r=>setTimeout(r,100));const usage=document.querySelector('.usage-stage');return {path:location.pathname,range:localStorage.getItem('Marguerite-usage-range'),usage_mounted:Boolean(usage),active_range:Array.from(document.querySelectorAll('.usage-stage .control-segmented__btn.is-active')).map(el=>el.textContent),usage_text:usage?.innerText.slice(0,800)||''}})()".to_string(),
    )
    .await?;
    let output = json!({
        "plan": plan,
        "receipts": receipts,
        "verification": verification,
    });
    println!("PLAN_EXECUTION={}", serde_json::to_string_pretty(&output)?);
    marguerite_core::guard::elevated::global()
        .set(&session, None)
        .map_err(anyhow::Error::msg)?;
    Ok(())
}

async fn acp_evaluate(js: String) -> Result<String> {
    let stream = TcpStream::connect("127.0.0.1:19191").await?;
    let (read_half, mut write_half) = stream.into_split();
    let request = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools.invoke",
        "params": {
            "name": "browser",
            "args": {"action": "evaluate", "browser_id": "nl-six", "js": js},
        },
    });
    write_half
        .write_all(serde_json::to_string(&request)?.as_bytes())
        .await?;
    write_half.write_all(b"\n").await?;
    write_half.flush().await?;
    let mut lines = BufReader::new(read_half).lines();
    let line = lines
        .next_line()
        .await?
        .ok_or_else(|| anyhow!("ACP 空回执"))?;
    let response: Value = serde_json::from_str(&line)?;
    if let Some(error) = response.get("error") {
        return Err(anyhow!("ACP browser.evaluate 失败：{error}"));
    }
    let data = response
        .get("result")
        .and_then(|result| result.get("data"))
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow!("ACP 回执缺少 data：{response}"))?;
    Ok(data.to_string())
}
