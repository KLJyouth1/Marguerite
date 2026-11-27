//! 发行版标识与能力位：**内测版 / 正式版**的唯一真源。
//!
//! 判定全部在**构建期**完成，运行期没有任何切换入口：
//!
//! - **通道**由 cargo feature 决定，与 `licensing.rs` 的 `BUILD_CHANNEL` 同源同判据：
//!   - 正式版：`default = ["public"]`（默认即正式版）；
//!   - 内测版：`--no-default-features --features internal`。
//!
//! 由此两条口径不可能漂移，也不会出现「正式版里藏一个内测开关」的破解口。
//! - **构建标识**（`MARGUERITE_BUILD_ID` / `MARGUERITE_BUILD_TIME` /
//!   `MARGUERITE_GIT_SHA`）由打包脚本以环境变量注入，`option_env!` 在编译期
//!   固化进二进制；未注入时如实记为 `unspecified`，不伪造来源。
//!
//! 本文件不读运行时配置、不读进程环境变量、不碰注册表、不提供任何 setter。
//! [`scan`] 是这条约束的可执行版本，[`tests`] 里有三条**负控**证明它真的会红。
//!
//! 能力位的语义（正式版 / 内测版）：
//!
//! | 能力位 | 正式版 | 内测版 | 消费方 |
//! |---|---|---|---|
//! | `requires_license_service` | true | **false** | 授权激活/刷新、私有资产 |
//! | `enforces_entitlements` | true | **false** | `licenseMarket.ts` 的 `requireFeature` |
//! | `enforces_tier_limits` | true | **false** | 档位 / RPM / 并发（服务端） |
//! | `allows_update_check` | true | **false** | Tauri updater、侧车更新检查 |
//! | `allows_passive_telemetry` | true | **false** | 安装/用量遥测、令牌关联 |
//! | `requires_watermark` | true | **false** | 市场档位 `watermark_level`、媒体产物 |
//!
//! `requires_watermark` 是**策略位**，当前桌面端没有 UI 水印消费方；正式版的水印
//! 由市场档位的 `watermark_level` 与媒体工具的 `watermark=True` 承担，此处不重复实现。

#[cfg(all(feature = "public", feature = "internal"))]
compile_error!("features `public` and `internal` are mutually exclusive");

/// 发行版通道。
///
/// 故意**不实现** `FromStr` / `Serialize` / `Deserialize`：任何「从字符串解析出通道」
/// 的能力都会变成运行期开关的入口。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edition {
    /// 内测版：断网可用，不校验授权/权益/档位，不自动更新，不被动上报。
    Internal,
    /// 正式版：付费、权益、更新、水印与追踪照常。
    Public,
}

/// 编译期常量：与 `licensing::BUILD_CHANNEL` 同一条 cfg 判据。
pub const EDITION: Edition = if cfg!(feature = "public") {
    Edition::Public
} else {
    Edition::Internal
};

/// 构建批次标识。由打包脚本注入；未注入时明确写 `unspecified`。
pub const BUILD_ID: &str = match option_env!("MARGUERITE_BUILD_ID") {
    Some(value) => value,
    None => "unspecified",
};

/// 构建时间（ISO 8601，打包机时钟）。未注入时 `unspecified`。
pub const BUILD_TIME: &str = match option_env!("MARGUERITE_BUILD_TIME") {
    Some(value) => value,
    None => "unspecified",
};

/// 源码版本（git sha）。未注入时 `unspecified`。
pub const GIT_SHA: &str = match option_env!("MARGUERITE_GIT_SHA") {
    Some(value) => value,
    None => "unspecified",
};

impl Edition {
    /// 是否内测版。
    pub const fn is_internal(self) -> bool {
        matches!(self, Edition::Internal)
    }

    /// 机器可读通道名，与 `webui/src/platform/types.ts` 的 `LicenseBuildChannel` 一致。
    pub const fn channel(self) -> &'static str {
        match self {
            Edition::Internal => "internal",
            Edition::Public => "public",
        }
    }

    /// 中文标注。界面可自行本地化，但取值必须来自这里，不允许各处自造文案。
    pub const fn label_zh(self) -> &'static str {
        match self {
            Edition::Internal => "内测版",
            Edition::Public => "正式版",
        }
    }

    /// 是否必须联网向授权服务校验（激活 / 刷新 / 私有资产）。
    pub const fn requires_license_service(self) -> bool {
        matches!(self, Edition::Public)
    }

    /// 是否执行权益（feature key）判定。
    pub const fn enforces_entitlements(self) -> bool {
        matches!(self, Edition::Public)
    }

    /// 是否执行档位 / RPM / 并发限制。
    pub const fn enforces_tier_limits(self) -> bool {
        matches!(self, Edition::Public)
    }

    /// 是否允许发起更新检查（Tauri updater / 侧车更新检查）。
    pub const fn allows_update_check(self) -> bool {
        matches!(self, Edition::Public)
    }

    /// 是否允许非用户发起的被动遥测（安装、用量、令牌关联）。
    pub const fn allows_passive_telemetry(self) -> bool {
        matches!(self, Edition::Public)
    }

    /// 是否要求水印（策略位，见模块头注释）。
    pub const fn requires_watermark(self) -> bool {
        matches!(self, Edition::Public)
    }

    /// 是否受任何商业限制。内测版恒为 `false`。
    pub const fn is_restricted(self) -> bool {
        self.requires_license_service()
            || self.enforces_entitlements()
            || self.enforces_tier_limits()
    }

    /// 一行可读标识，用于标题栏 / 关于面 / 启动画面 / 日志。
    pub const fn badge(self) -> &'static str {
        match self {
            Edition::Internal => "内测版 · 无需联网 · 无限制",
            Edition::Public => "正式版",
        }
    }
}

/// 发行版指纹：给前端 `app_version_info`、安装包清单和官网下载页共用。
///
/// 字段只放**能追溯来源**的事实，不放营销文案。
pub fn manifest() -> serde_json::Value {
    serde_json::json!({
        "channel": EDITION.channel(),
        "label": EDITION.label_zh(),
        "badge": EDITION.badge(),
        "buildId": BUILD_ID,
        "builtAt": BUILD_TIME,
        "gitSha": GIT_SHA,
        "runtimeSwitchable": false,
        "capabilities": {
            "licenseService": EDITION.requires_license_service(),
            "entitlements": EDITION.enforces_entitlements(),
            "tierLimits": EDITION.enforces_tier_limits(),
            "updateCheck": EDITION.allows_update_check(),
            "passiveTelemetry": EDITION.allows_passive_telemetry(),
            "watermark": EDITION.requires_watermark(),
        },
    })
}

/// 内测构建必须注入的进程级隐私默认值；正式版为空切片（编译期常量，无运行期分支）。
///
/// 侧车（pyengine）由 core 以子进程拉起，只 `env(..)` 追加、不 `env_clear`，
/// 因此这里写进本进程环境即被子进程继承——不需要改 core，也不需要用户手工设置。
pub const PRIVACY_ENV_DEFAULTS: &[(&str, &str)] = if EDITION.is_internal() {
    &[("OPENSQUILLA_PRIVACY_DISABLE_NETWORK_OBSERVABILITY", "1")]
} else {
    &[]
};

/// 内测版对「更新类命令」的统一回复。
///
/// 形状与正式版一致（`available:false`），前端不需要为新通道写分支；
/// `disabled:"internal"` 让日志一眼能认出这是构建期决定，不是网络故障。
pub fn update_disabled() -> serde_json::Value {
    serde_json::json!({
        "available": false,
        "ok": false,
        "disabled": "internal",
        "reason": "内测版不检查更新",
    })
}

// ───────────────────────── 反破解静态扫描 ─────────────────────────
//
// 为什么用「扫描源码」而不是「加个函数检查配置」：运行期检查只能挡住运行期，
// 挡不住有人在别处 加一个解析/开关；把禁写的**写法**本身列成可测数据，才能让
// 一次「顺手加的便利开关」在本 crate 的单测里先红。
//
// 所有针（needle）都用 `concat!` 拼开：否则本文件自己就会命中自己。

/// 违规类别 1：运行期读进程环境变量。
pub const RULE_RUNTIME_ENV: &str = "runtime-env-read";
/// 违规类别 2：读注册表 / 配置文件等外部状态来决定发行版。
pub const RULE_EXTERNAL_STATE: &str = "external-state-read";
/// 违规类别 3：任何「用户可切换」的入口（setter / 开关 / 覆盖）。
pub const RULE_USER_SWITCH: &str = "user-switchable-entry";

const NEEDLES_RUNTIME_ENV: &[&str] = &[
    concat!("env::", "var"),
    concat!("env::", "var_", "os"),
    concat!("std::", "env"),
];

const NEEDLES_EXTERNAL_STATE: &[&str] = &[
    concat!("win", "reg"),
    concat!("\"reg\" ", "query"),
    concat!("edition", "_override"),
    concat!("edition", "_config"),
    concat!("Config::", "load"),
];

const NEEDLES_USER_SWITCH: &[&str] = &[
    concat!("set_", "edition"),
    concat!("switch_", "edition"),
    concat!("edition", "_switch"),
    concat!("override_", "edition"),
    concat!("toggle_", "edition"),
];

/// 扫描一段源码，返回命中的违规类别（空 = 合规）。
///
/// 对 `edition.rs` 自身返回空是硬要求；对三条负控夹具返回对应类别，证明它会红。
pub fn scan(source: &str) -> Vec<&'static str> {
    let rules: [(&'static str, &[&str]); 3] = [
        (RULE_RUNTIME_ENV, NEEDLES_RUNTIME_ENV),
        (RULE_EXTERNAL_STATE, NEEDLES_EXTERNAL_STATE),
        (RULE_USER_SWITCH, NEEDLES_USER_SWITCH),
    ];
    let mut hits = Vec::new();
    for (rule, needles) in rules {
        if needles.iter().any(|needle| source.contains(needle)) {
            hits.push(rule);
        }
    }
    hits
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn channel_matches_cargo_features() {
        let expected = if cfg!(feature = "public") {
            "public"
        } else {
            "internal"
        };
        assert_eq!(EDITION.channel(), expected);
    }

    #[cfg(feature = "public")]
    #[test]
    fn public_build_keeps_commercial_gates() {
        assert!(!EDITION.is_internal());
        assert!(EDITION.requires_license_service());
        assert!(EDITION.enforces_entitlements());
        assert!(EDITION.enforces_tier_limits());
        assert!(EDITION.allows_update_check());
        assert!(EDITION.allows_passive_telemetry());
        assert!(EDITION.requires_watermark());
        assert!(EDITION.is_restricted());
    }

    #[cfg(not(feature = "public"))]
    #[test]
    fn internal_build_is_offline_and_unrestricted() {
        assert!(EDITION.is_internal());
        assert!(!EDITION.requires_license_service());
        assert!(!EDITION.enforces_entitlements());
        assert!(!EDITION.enforces_tier_limits());
        assert!(!EDITION.allows_update_check());
        assert!(!EDITION.allows_passive_telemetry());
        assert!(!EDITION.requires_watermark());
        assert!(!EDITION.is_restricted());
        assert_eq!(EDITION.label_zh(), "内测版");
    }

    /// 正式版：不注入任何隐私默认值（切片在编译期就是空的，不存在「运行时被置位」的可能）。
    #[cfg(feature = "public")]
    #[test]
    fn public_build_injects_no_privacy_defaults() {
        assert!(PRIVACY_ENV_DEFAULTS.is_empty());
    }

    /// 内测版：隐私默认值是**编译期常量**，不来自配置、环境或命令行。
    #[cfg(not(feature = "public"))]
    #[test]
    fn internal_build_injects_privacy_defaults_at_compile_time() {
        assert_eq!(
            PRIVACY_ENV_DEFAULTS,
            &[("OPENSQUILLA_PRIVACY_DISABLE_NETWORK_OBSERVABILITY", "1")]
        );
    }

    #[test]
    fn manifest_reports_build_facts_without_runtime_switch() {
        assert!(!BUILD_ID.is_empty());
        assert!(!BUILD_TIME.is_empty());
        assert!(!GIT_SHA.is_empty());
        let value = manifest();
        assert_eq!(value["channel"], EDITION.channel());
        assert_eq!(value["buildId"], BUILD_ID);
        assert_eq!(value["runtimeSwitchable"], false);
        assert_eq!(
            value["capabilities"]["licenseService"],
            !EDITION.is_internal()
        );
    }

    /// 正控：本文件的写法合规。
    #[test]
    fn edition_source_has_no_bypass() {
        let hits = scan(include_str!("edition.rs"));
        assert!(
            hits.is_empty(),
            "edition.rs 出现了运行期切换/读取入口：{hits:?}；通道只能在构建期决定"
        );
    }

    /// 负控 1：插入「运行期读环境变量」必须被识别。
    #[test]
    fn runtime_env_read_is_detected() {
        let bad = format!(
            "fn probe() -> Option<String> {{ {} }}",
            concat!("std::", "env", "::", "var(\"MARGUERITE_CHANNEL\").ok()")
        );
        assert_eq!(scan(&bad), vec![RULE_RUNTIME_ENV]);
    }

    /// 负控 2：读注册表 / 配置文件决定发行版必须被识别。
    #[test]
    fn external_state_read_is_detected() {
        let registry = concat!("win", "reg", "::RegKey::predef(HKEY_CURRENT_USER)");
        assert_eq!(scan(registry), vec![RULE_EXTERNAL_STATE]);

        let config = concat!("let e = edition", "_config(&path);");
        assert_eq!(scan(config), vec![RULE_EXTERNAL_STATE]);
    }

    /// 负控 3：任何用户可切换入口必须被识别。
    #[test]
    fn user_switch_entry_is_detected() {
        for fixture in [
            concat!("pub fn set_", "edition(e: Edition) {}"),
            concat!("fn switch_", "edition() {}"),
            concat!("const edition", "_switch: bool = true;"),
            concat!("fn toggle_", "edition() {}"),
        ] {
            assert_eq!(scan(fixture), vec![RULE_USER_SWITCH], "未被识别：{fixture}");
        }
    }

    /// 负控必须真能变红：把违规代码拼进真实源码，正控所用的同一条断言必须失败。
    ///
    /// 这一条与上面三条的区别：上面证明「检测器认得出」，这里证明「一旦真有人
    /// 把违规代码写进本文件，`edition_source_has_no_bypass` 会立刻失败」。
    #[test]
    fn injected_violation_turns_the_real_source_red() {
        let injected = format!(
            "{}\nfn _leak() {{ let _ = {}; }}\n",
            include_str!("edition.rs"),
            concat!("std::", "env", "::", "var(\"X\")")
        );
        let hits = scan(&injected);
        assert!(
            hits.contains(&RULE_RUNTIME_ENV),
            "注入运行期读取后，扫描器没有变红：{hits:?}"
        );
        assert!(
            !hits.is_empty(),
            "注入违规代码后扫描结果仍为空，说明门禁是死的"
        );
    }
}
