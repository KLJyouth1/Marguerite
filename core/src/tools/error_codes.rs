//! 工具错误码的唯一常量表。
//!
//! 工具层此前把 `"INVALID_PARAMS"`、`"NOT_FOUND"` 等字符串散落在各实现里；同一类
//! 失败在不同工具上可能拼成不同大小写，调用方（模型/前端/CLI）无法稳定分流。
//! 这里不改变既有 wire 值，只把**注册表预校验与工具循环**这一层用到的码收敛到
//! 一处；各工具自己的领域码（如 `EDIT_INVALID_PARAMS`）仍由所属模块定义。
//!
//! 约定：
//! - `INVALID_PARAMS`：参数缺失/类型不符/枚举越界/JSON 文本无法解析，**未进入工具主体**；
//! - `TOOL_ARGUMENTS_INVALID`：原始参数不是合法 JSON 对象，在解析层就被拒绝；
//! - `TOOL_NOT_FOUND`：注册表里没有该工具（拼写错误或装配缺失）；
//! - `TOOL_SCHEMA_NOT_LOADED`：工具存在但本轮未披露 schema，调用被门禁拒绝；
//! - `INTERNAL`：工具主体返回的未分类失败。
//!
//! 新增错误码必须先在这里登记，再在实现里引用；禁止在注册表/工具循环里写裸字符串。

/// 参数契约不成立（缺失、类型、枚举、JSON 文本）。
pub const INVALID_PARAMS: &str = "INVALID_PARAMS";
/// 工具参数不是合法 JSON 对象（解析层拒绝，未进入注册表）。
pub const TOOL_ARGUMENTS_INVALID: &str = "TOOL_ARGUMENTS_INVALID";
/// 工具不存在。
pub const TOOL_NOT_FOUND: &str = "TOOL_NOT_FOUND";
/// 工具 schema 未在本轮披露，调用被拒绝。
pub const TOOL_SCHEMA_NOT_LOADED: &str = "TOOL_SCHEMA_NOT_LOADED";
/// 未分类的内部失败。
pub const INTERNAL: &str = "INTERNAL";

#[cfg(test)]
mod tests {
    use super::*;

    /// 错误码是 wire 契约：大小写与拼写一旦改动，前端/CLI 的分流会静默失效。
    #[test]
    fn wire_values_are_stable_and_unique() {
        let codes = [
            INVALID_PARAMS,
            TOOL_ARGUMENTS_INVALID,
            TOOL_NOT_FOUND,
            TOOL_SCHEMA_NOT_LOADED,
            INTERNAL,
        ];
        for code in codes {
            assert_eq!(code, code.to_ascii_uppercase(), "错误码必须全大写: {code}");
            assert!(!code.is_empty());
        }
        let mut sorted = codes;
        sorted.sort_unstable();
        for pair in sorted.windows(2) {
            assert_ne!(pair[0], pair[1], "错误码不得重复: {pair:?}");
        }
    }
}
