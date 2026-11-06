# RPC 契约钉版 v2（2026-11-01 第二批 · 主理人签发）

> 覆盖线 B（小程序）与线 D（注册表）。**文件归属见 §0，谁越界谁负责回滚。**
> 共享面（`lib.rs` / 六份 locale / 模块挂载）已由主理人在 T0 预接线，两包**都不许碰**。

## 0. 文件归属（并行零交集）

| 工作包 | 独占文件集 | 禁止触碰 |
|---|---|---|
| **WP-B（miniapp）** | `core/src/miniapp/**` · `templates/miniapp/**` · `plugins/manifests/dsh-miniapp.plugin.json`（新）· `core/src/gateway/protocol.rs` · `core/src/gateway/methods.rs` · `webui/src/views/MiniappView.vue`（新）· `webui/src/views/MiniappView.test.ts`（新）· `webui/src/router/sharedRoutes.ts` | `core/src/platform/**` · `core/src/lib.rs` · `webui/src/locales/**` · `gui/**` |
| **WP-D（registry）** | `core/src/platform/registry.rs`（新，可拆多文件但都在 `core/src/platform/` 内） | `core/src/gateway/**` · `core/src/lib.rs` · `webui/**` · `gui/**` · `plugins/**` |
| **主理人（T3 汇总期）** | `core/src/gateway/protocol.rs` + `methods.rs` 的 `registry.*` 3 条臂 · `webui/src/router/sharedRoutes.ts` 的 `/registry` 段（若 WP-D 需要） | — |

**`core/src/lib.rs` 已含** `pub mod miniapp;` 与 `pub mod platform;`（空 `mod.rs` 已在，编译过）。
**六份 locale 已含** `miniapp.*`（13 键）与 `registry.*`（10 键），两包**只引用、不修改**。

## 1. 通用约定（沿袭 v1）

- 错误码只用 `INVALID_REQUEST` / `NOT_FOUND` / `UNAVAILABLE` / `INTERNAL`；语义性空结果回 `ok:true` + 空数组。
- 声明进 `SUPPORTED_METHODS` 且 `methods.rs` 有**显式 `"name" =>` 臂**；`miniapp.*`/`registry.*` 不命中 `PY_ENGINE_PREFIXES`，**不动** `RUST_OWNED_METHODS`。
- 验证命令退出码一律 `cmd > log 2>&1; echo EXIT=$?`。

## 2. 线 B · miniapp（WP-B 独占实现 + 接线）

### `miniapp.scaffold`
```jsonc
// 入参 { "platform": "wechat"|"douyin"|"alipay", "brief": "…", "root": "D:/path" }
//   root 可选：缺省写到 workspace_root/generated/miniapp/<platform>-<slug>/
//   brief 空 或 platform 非法 → INVALID_REQUEST
// 出参 data
{ "root": "<绝对路径>", "platform": "wechat",
  "files": ["app.json","project.config.json","pages/index/index.js", …],   // 相对路径，必含平台入口三件套
  "overwritten": [],                                                       // 重跑同 brief 不覆盖 → 恒 []
  "skipped_existing": ["…"] }                                              // 已存在而跳过的文件
```
- 三平台模板放 `templates/miniapp/{wechat,douyin,alipay}/`，由构建期 `include_str!`/`include_dir` 或运行时相对路径二选一（**运行时路径必须以 CARGO_MANIFEST_DIR 为基准并在单测里断言存在**，不要假设 cwd）。
- 模板 JS 必须**语法自洽**：生成后对 `root` 递归跑 `node --check`（有 node 则跑并回传结果；无 node 时 `checked:false` 如实标注，不谎报通过）。
- 同一 `root` 重跑：不覆盖任何已存在文件（`overwritten` 恒空），已在 `skipped_existing` 列出。

### `miniapp.diagnose` / `miniapp.fix`
```jsonc
// diagnose 入参 { "root": "…" } → { "issues": [ { "file","line","rule","message" } ] }
// fix 入参 { "root": "…" } → { "fixed": n, "remaining": n }
```
- 诊断规则（离线、纯文本，不联网）：`app.json` 缺 `pages` 或首页不存在、`project.config.json` 缺 `appid` 占位、页面 js 空、`wx.`/`tt.`/`my.` API 前缀与平台不符、js 语法错误（node 可用时）。
- 硬验收：**`fix` 之后同一 `root` 再 `diagnose`，`issues.len()` 必须严格减少**（防假修复）；修不了的要留在 remaining 里并给 reason，不许静默吞。

### 插件清单
`plugins/manifests/dsh-miniapp.plugin.json`：name `dsh-miniapp`，capabilities 三条方法名，`slash_commands` 含 `/miniapp`，`dependencies:["dsh-harness-core"]`，字段风格照抄 `dsh-code-review.plugin.json`。

### 前端
`MiniappView.vue`：平台三选一 + brief 输入 + 生成/诊断/修复三按钮 + 文件树列表（只读）+ 结果提示；RPC 失败走 `miniapp.failed`，不弹窗不报错崩页面。路由注册进 `sharedRoutes.ts`（`group:'Work'`，`navOrder` 取 40，`navLabelKey:'miniapp.navLabel'`，照 `/review` 那条的写法，含注释）。

### 自测（全绿才交付）
```
cargo test -p marguerite-core --lib miniapp            # ≥10 条：三平台生成/幂等/INVALID_REQUEST/node --check/fix 后严格减少
node webui/scripts/check-rpc-contract.mjs              # 幽灵 0、双实现不新增
cd webui && npm run typecheck                          # 13 守卫全过
cd webui && npx vitest run src/views/MiniappView.test.ts
```

## 3. 线 D · registry（WP-D 只做模块与单测；RPC 臂由主理人汇总期接）

### 必须导出的三个函数（签名钉死，主理人按此写臂）
```rust
pub fn register(ctx: &GatewayContext) -> Value;        // ok:{ registered:true, path, version }
pub fn status(ctx: &GatewayContext) -> Value;          // ok:{ registered:bool, path?, version?, reason? }
pub fn unregister(ctx: &GatewayContext) -> Value;      // ok:{ removed:bool, reason?:"ABSENT" }
```
（`ctx` 里取 exe 路径与版本；拿不到就 `UNAVAILABLE`，不猜。）

### 行为红线（每条都要有对应用例）
1. **只写 `HKCU\Software\Marguerite`** 三值：`AppId`(REG_SZ)、`Version`(REG_SZ)、`InstallPath`(REG_SZ，= `current_exe` 的 canonicalize 父目录)。
2. **绝不写 HKLM**；**绝不写** `HKCU\...\CurrentVersion\Run`。测试在 CI 无注册表写权限时也要能验证「拒绝路径」：把写操作收进 `fn write_hkcu(...) -> Result`，非 windows 编译目标整个模块降级为 `status` 恒 `registered:false, reason:"UNSUPPORTED_PLATFORM"`，单测用条件编译覆盖两分支。
3. 幂等：`register` 重复调用覆盖同值返回 `registered:true`；`unregister` 二次调用 `{removed:false, reason:"ABSENT"}` 且 `ok:true`。
4. 失败 fail-closed：任何 `RegKey` 错误必须向上带 `error` 文案，禁止吞成 ok。
5. 真写注册表的行为**不在单测里跑**（污染机器）：单测全部走 `#[cfg(test)]` 的 mock trait（`RegWriter` trait，生产 impl 用 winreg，测试 impl 用内存 HashMap 断言 key/值/删除）。**依赖放法**：`winreg` 加在 `core/Cargo.toml` 的 `[target.'cfg(windows)'.dependencies]`，非 windows 不编译。

### 自测（全绿才交付）
```
cargo test -p marguerite-core --lib platform           # ≥8 条：三值齐/幂等/ABSENT/拒写 HKLM/拒写 Run/非 windows 分支
cargo clippy -p marguerite-core --lib -- -D warnings   # 只看本模块命中 0
```

## 4. 汇总期（主理人 T3）将做

1. `protocol.rs` 加 `miniapp.scaffold|diagnose|fix`（WP-B 已加）+ `registry.register|status|unregister` 3 条声明；`methods.rs` 加 3 条臂调 `crate::platform::registry::*`。
2. 全量门禁：rpc 契约 / i18n 齐平 / typecheck / 定向 cargo 测试 / 文件边界核查（git status 比对 §0）。
3. 输出整体一致性与完整性报告。
