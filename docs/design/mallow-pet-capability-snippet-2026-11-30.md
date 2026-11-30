# Mallow 桌宠 — capability allowlist 补法（staged，未推送，未编译）

> 只写补法与配置文本，不要直接改桥上文件。合入时三处必须同步改，
> 缺一处就会在 release 下报 ACL 拒绝（REVIEW.md §1.6 第 4 笔债务的教训：
> batch-9 的 approval_decide / task_overlay_create 就是 allowlist 漏补）。

## 1. `gui/src-tauri/capabilities/default.json`（在既有内容上加）

既有文件（toolchain-probe 副本）里 `windows` 只有 `["main"]`，
`permissions` 里已有 `allow-pet-overlay-*`（那是鲸鱼娘桌宠的，不要动）。
Mallow 加下面这些：

```json
{
  "identifier": "com.marguerite.workbench",
  "windows": [
    "main",
    "mallow-pet"
  ],
  "permissions": [
    "core:default",
    "core:window:allow-show",
    "core:window:allow-hide",
    "core:window:allow-set-position",
    "core:window:allow-outer-position",
    "core:window:allow-start-dragging",
    "core:window:allow-set-always-on-top",
    "core:window:allow-set-focus",
    "core:window:allow-set-ignore-cursor-events",
    "allow-mallow-pet-show",
    "allow-mallow-pet-hide",
    "allow-mallow-pet-toggle",
    "allow-mallow-pet-open-chat"
  ]
}
```

说明：

- `windows` 加 `"mallow-pet"`：窗口级权限只对这两个 label 生效，
  Mallow 窗口之外的窗口拿不到这些能力。
- `core:window:allow-*` 是 Tauri 内置窗口能力：show/hide（显隐）、
  set-position / outer-position（拖拽后读位置、持久化）、
  start-dragging（原生拖拽）、set-always-on-top（置顶）、set-focus
  （open-chat 聚焦主窗口）、set-ignore-cursor-events（将来做
  “点穿透明区”时才用，现在先列上、不调用——见设计稿 §2.4）。
- `allow-mallow-pet-*` 是本批 4 个自定义命令的权限名，
  与 `mallow_pet.rs` 里的 `MALLOW_PET_COMMANDS` 逐条对齐：
  `mallow_pet_show` / `mallow_pet_hide` / `mallow_pet_toggle` /
  `mallow_pet_open_chat`。命名沿用 `pet-overlay` 的既有惯例
  （`allow-pet-overlay-show` 等），只是前缀换成 `mallow-pet`，
  不复用、不混淆。
- 没有给 Mallow 加任何文件读写、子进程、网络、剪贴板权限：
  桌宠窗口只需要显隐、拖拽、置顶、聚焦主窗口，不该有别的。

## 2. `gui/src-tauri/build.rs`（AppManifest 命令清单）

按 `device_control.rs` 文件头写明的范例（同目录 `toolchain_probe` 的
`build.rs`），把 4 个命令名加进 `AppManifest::commands` 清单，
与 `MALLOW_PET_COMMANDS` 逐条对齐。清单与 capabilities 两处不同步，
release 下命令会被 ACL 拦掉（dev 下不拦，所以本地 dev 跑得通不等于
release 行——必须在 Windows 上跑 release 门禁验证）。

## 3. `tauri.conf.json` 窗口配置（二选一，不可两处都建窗）

- 首选：运行时建窗（`mallow_pet_show` 里的 `WebviewWindowBuilder`），
  与既有 `pet-overlay` 同一模式；`tauri.conf.json` 里**不要**再声明
  `mallow-pet` 窗口。
- 备选：静态声明（同目录 `tauri.conf.json.pet-window-snippet.json`，
  `visible: false`，由 `mallow_pet_show` 只做 show + 置前）；
  选这条路时 `mallow_pet_show` 里的 Builder 分支要删掉，只留
  “已存在则 show” 的分支。
- 两处都建窗会报 label 重复，启动即错。合并时二选一，写进提交说明。

## 4. 验证（Windows 本机，见设计稿 §7 与 CLOSED-LOOP.md）

1. `cargo check -p marguerite-core`（或工作区对应包名）0 报错；
2. `cargo test mallow_pet`：3 个 `#[cfg(test)]` 单测通过
   （右下角位置、无显示器回退、与 pet-overlay 不重名）；
3. release 打包后实测：托盘“显示 Mallow”能建窗、`mallow_pet_hide`
   后托盘能恢复、未补 allowlist 时命令应报 ACL 拒绝（反向验证
   allowlist 真的在生效，而不是 dev 下的假通过）。
