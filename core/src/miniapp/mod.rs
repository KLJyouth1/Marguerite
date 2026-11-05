//! 小程序工程生成器（线 B · `miniapp.scaffold` / `miniapp.diagnose` / `miniapp.fix`）
//!
//! # 一句话需求 → 可运行工程，靠**模板**而不是模型
//!
//! 三平台（wechat / douyin / alipay）模板在**编译期**经 [`include_str!`] 内嵌进
//! 二进制（见 [`scaffold::template_files`]），运行期只做落盘。为什么不用模型生成：
//! 生成的工程要过 `node --check`、要在 IDE 里能打开，模板是唯一能保证
//! 「同一句话 → 同一批字节」的来源；brief 只决定两件事 —— 目录 slug 与目录落点。
//!
//! # 重跑同 root 永不覆盖
//!
//! [`scaffold::scaffold`] 对已存在的文件一律跳过（`overwritten` 恒为空数组、
//! 已存在的进 `skipped_existing`）。用户的一句话在目录里留下的任何手工修改
//! 都不可能被第二次生成抹掉 —— 这是契约 §2 的硬验收，有单测钉死。
//!
//! # diagnose / fix 是**确定性规则**，fix 之后必须严格减 issue
//!
//! [`diagnose`] 只跑五类纯文本规则（app.json pages / appid 占位 / 页面 js 空 /
//! API 前缀与平台不符 / js 语法错误），与线 A 同一条哲学：能机械改写的才修，
//! 修不了的留在 `remaining` 里并给 reason，绝不静默吞。
//! [`diagnose::fix`] 的实现是「修完**重新诊断**」：`fixed = 修前 - 修后`，
//! 所以「fix 之后 issues 严格减少」不是口号而是算法定义（有单测钉死）。
//!
//! # node --check：有就真查，没有就如实说
//!
//! [`scaffold::node_available`] 探测 PATH 上的 node；有则对生成工程递归跑
//! `node --check` 并把逐文件结果放回出参，没有则 `checked:false` ——
//! 不谎报「检查通过」，那是把用户的发布风险伪装成绿灯。

pub mod diagnose;
pub mod scaffold;
