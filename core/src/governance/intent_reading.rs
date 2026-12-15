//! 白话理解层（Intent Reading）——把模糊、不准确、甚至前提错误的口语，
//! 翻译成智能体可执行的「先理解、再动手」纪律。
//!
//! # 为什么需要这一层
//!
//! `wish.rs` 解决的是「一句话 → 六要素契约」，但只在**任务型输入**（含动作词）
//! 上触发。真实用户更常给的是**反馈式、模糊、甚至物理上做不到**的表述：
//!
//! - 「这个页面不好看」——没有动作词，wish 不触发，模型只能凭直觉改颜色；
//! - 「附件要能发」——用户没说发送后模型要能读到、重开会话还在、失败要报错；
//! - 「WSL / Docker 必须内置、零二次下载」——平台约束决定了这句话物理上做不到；
//! - 「要 A、B、C 等等」「先这样」——收尾词不同，后续动作完全不同。
//!
//! 本模块是**纯规则、零 LLM、零网络**的离线分析：同一句话每次得到同一份理解，
//! 既保证提示词前缀稳定（KV-cache），也让「行为改变」可以被单测钉死。
//! 它不替模型做最终判断，而是把「该先看什么、哪些是隐含验收点、哪里前提错了、
//! 该不该问」显式写进系统提示，避免模型照字面执行或直接拒绝。
//!
//! # 这层救不了什么（明确边界，禁止拿它当「已听懂一切」的证据）
//!
//! 它是**词表 + 规则**，不是语义理解机。以下情况它做不到，且**故意不做假装覆盖**：
//!
//! 1. **互相矛盾的硬指标**：「既要零延迟又要全量精确，还不能占内存」—— 规则只认得
//!    「零延迟」这类绝对化词，做不了数值可行性求解，也判断不出两条指标互斥。
//!    这类必须由模型/人显式列出取舍，不能指望本层发现。
//! 2. **需要外部事实核对**：「上次那个 bug 不是已经修好了吗」「这个 API 3.0 还有效吗」
//!    —— 零网络，无法核实真实世界；只能提醒模型去查（仓库/日志/文档），不能替它下结论。
//! 3. **跨轮指代**：「就那个，再改一下」—— 只分析当前这一句，不读历史，不知道「那个」指什么。
//! 4. **领域常识错误且未登记**：「用 React 直接编译成 iOS 原生 App」—— 只覆盖
//!    [`PREMISE_RULES`] 里登记过的前提（WSL/Docker/离线模型/零下载/零重启/全平台），
//!    词表外的新错误识别不了；扩词表是人工维护成本，不是自动能力。
//! 5. **真正的歧义消解**：「苹果」「老地方」到底是哪个 —— 需要上下文与常识推理，本层不做。
//! 6. **强制拦截**：本层只产出系统提示。`AskOnce` 是「让模型只问一次」，不是闸门；
//!    模型若忽略，照样会执行。真正的硬门必须在生成前/工具执行前另设（本层不冒充）。
//! 7. **非中文 / 方言 / 错别字严重**：词表匹配会漏；命中不了就不注入，不报错也不瞎猜。

/// 表达分层是硬要求：任何实质回合都注入，避免模型把技术细节当成用户语言。
const EXPRESSION_LAYERING: &str = "- 表达分层：对用户先说结果、影响、要他选什么；文件:行、变量名、对比度数值等技术细节只在需要定位时附带，不要把它们当作主要沟通语言。\n";

/// 模糊表述 → 必须先定位/先度量的维度。
///
/// 关键不是「听懂字面」，而是把「不好看/卡/慢」翻译成可检查的问题分类，
/// 禁止模型直接把模糊词换成自己熟悉的单一动作（例如一律改颜色）。
const VAGUE_RULES: &[(&[&str], &[&str])] = &[
    (
        &["不好看", "难看", "丑", "看着别扭", "不美观"],
        &["排版密度", "信息层级", "配色", "间距", "字体", "交互反馈"],
    ),
    (
        &[
            "手感不对",
            "不顺手",
            "不好用",
            "别扭",
            "卡顿",
            "很卡",
            "有点卡",
            "卡死",
        ],
        &["响应延迟", "操作反馈", "操作路径", "状态可见性"],
    ),
    (
        &["太慢", "很慢", "加载慢", "性能差", "跑不动"],
        &["首屏时间", "渲染帧率", "网络请求", "数据量", "当前基线"],
    ),
    (
        &[
            "太乱",
            "很乱",
            "复杂",
            "看不懂",
            "不清楚",
            "信息太多",
            "找不到",
        ],
        &["信息分组", "层级", "命名", "引导", "搜索与筛选"],
    ),
    (
        &["大气", "高级感", "科技感", "精致", "质感"],
        &["配色", "留白", "字体", "圆角", "动效"],
    ),
    (
        &[
            "优化一下",
            "改一下",
            "完善一下",
            "弄好点",
            "你看着办",
            "随便",
        ],
        &["改哪里", "改到什么程度", "验收标准"],
    ),
    (
        &["再快点", "再慢点", "差不多"],
        &["当前基线", "目标阈值", "可接受范围"],
    ),
];

/// 隐含需求：用户说了触发词，就必须补齐「没说但必须有」的验收点。
const IMPLICIT_RULES: &[(&[&str], &[&str])] = &[
    (
        &["附件", "上传", "发文件", "传文件", "文件发送"],
        &[
            "发送后模型必须能真实读取附件内容（不是只收到文件名）",
            "重开会话/刷新后附件仍可访问",
            "上传失败、超限、格式不支持必须明确报错，不能静默丢",
        ],
    ),
    (
        &["导出", "下载"],
        &[
            "文件必须真实落盘且可打开",
            "导出内容与界面/数据一致",
            "失败必须可见并给出原因",
        ],
    ),
    (
        &["保存", "记住", "记忆", "持久化"],
        &["重开应用/会话后数据仍在", "并发/多端写入不能互相覆盖"],
    ),
    (
        &["分享", "协作", "多人", "权限"],
        &["谁可以看/改必须有明确边界", "并发编辑冲突要有处理策略"],
    ),
    (
        &["实时", "同步"],
        &["断线重连后状态一致", "冲突合并策略明确", "延迟上限可度量"],
    ),
    (
        &["搜索", "查询"],
        &["空结果要有明确提示", "分页/上限要定义", "超时与失败要可见"],
    ),
    (
        &["登录", "账号", "注册", "鉴权"],
        &[
            "失败原因可见",
            "会话过期与登出行为明确",
            "敏感信息不得明文落盘",
        ],
    ),
    (
        &["支付", "下单", "扣款", "订单"],
        &[
            "重复提交必须幂等",
            "失败必须回滚/对账",
            "金额与状态以服务端为准",
        ],
    ),
    (
        &["删除", "移除", "清理"],
        &["高危操作要二次确认", "误删要可恢复（回收站/备份）"],
    ),
    (
        &["通知", "提醒", "推送"],
        &["发送失败要重试并可见", "免打扰/时区要有策略"],
    ),
    (
        &["大模型", "llm", "ai 对话", "对话模型", "智能体回答"],
        &[
            "上下文超限要有降级策略",
            "模型调用失败要重试/切换/明确报错",
            "输出不得伪造工具执行结果",
        ],
    ),
];

/// 错误前提规则：命中「领域 + 绝对化要求」时，给出真实约束与一条替代路线。
struct PremiseRule {
    domain: &'static [&'static str],
    /// 面向用户的领域标签（写进提示）。
    label: &'static str,
    absolute: &'static [&'static str],
    reality: &'static str,
    alternative: &'static str,
    /// 通用规则：若同一绝对化短语已被更具体的规则命中，则不重复报告。
    generic: bool,
}

const PREMISE_RULES: &[PremiseRule] = &[
    PremiseRule {
        domain: &["wsl"],
        label: "WSL",
        absolute: &["内置", "零下载", "零二次下载", "免安装", "不用装", "无需安装"],
        reality: "WSL 是 Windows 的可选功能，启用需要管理员权限、通常还要重启，不能像普通依赖一样随包内置。",
        alternative: "先探测 WSL 状态，用一条提权命令启用并明确告知需要重启；同时提供不用 WSL 的原生端口/容器/云端路径。",
        generic: false,
    },
    PremiseRule {
        domain: &["docker"],
        label: "Docker",
        absolute: &["内置", "零下载", "零二次下载", "免安装", "不用装", "无需安装"],
        reality: "Docker Desktop 需要先安装并启用虚拟化/WSL2，镜像本身也必须先拉取或导入，无法做到零下载。",
        alternative: "提供离线镜像包或首次引导安装，明确体积与权限要求；或改用不依赖 Docker 的本地方案。",
        generic: false,
    },
    PremiseRule {
        domain: &["离线"],
        label: "离线 + 模型",
        absolute: &["大模型", "模型", "llm", "ai"],
        reality: "模型推理要么需要本地权重（必须先下载或随包分发），要么需要联网调用，不存在既离线又零本地的通用模型能力。",
        alternative: "提供本地小模型兜底并明确能力降级，或首次联网下载后离线使用。",
        generic: false,
    },
    PremiseRule {
        domain: &[],
        label: "零下载",
        absolute: &["零下载", "零二次下载", "零安装", "免安装", "不用装任何", "无需安装"],
        reality: "任何依赖外部运行时或模型权重的能力都必须先获取组件；真正零下载只适用于已随包分发或纯云端能力。",
        alternative: "把目标降级为「用户零配置」：能随包内置的内置，其余首次自动获取并给出进度、体积与失败提示。",
        generic: true,
    },
    PremiseRule {
        domain: &[],
        label: "零重启",
        absolute: &["零重启", "不用重启", "无需重启"],
        reality: "涉及内核、驱动或系统可选功能的变更通常必须重启才能生效。",
        alternative: "把重启改成显式步骤并保存现场，支持稍后重启与重启后自动续跑。",
        generic: true,
    },
    PremiseRule {
        domain: &[],
        label: "全平台",
        absolute: &["全平台", "所有平台", "任何平台"],
        reality: "不同平台的 API 与权限模型不同，无法用同一实现保证完全一致。",
        alternative: "给出支持矩阵：每个平台标注已支持/部分支持/不支持，并定义降级行为。",
        generic: true,
    },
];

/// 不可逆动作：与歧义同时出现时，才值得打断用户确认。
const IRREVERSIBLE: &[&str] = &[
    "删除",
    "删掉",
    "删了",
    "清空",
    "覆盖",
    "迁移",
    "发布",
    "上线",
    "生产环境",
    "生产库",
    "数据库",
    "密钥",
    "付款",
    "转账",
    "授权",
    "永久",
    "不可逆",
    "格式化",
    "重置",
    "rm -rf",
];

/// 收尾方式：同一句「等等」，语义可能完全不同。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrailingKind {
    /// 列举收尾（A、B、C 等等）——同类项还要补齐。
    Enumeration,
    /// 阶段性暂停（先这样 / 等等，还没说完）——不是最终验收。
    Pause,
    /// 句子未完成（……然后 / 以及）——需求可能还没说完。
    Incomplete,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrailingSignal {
    pub kind: TrailingKind,
    pub phrase: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VagueReading {
    pub phrase: String,
    /// 必须逐个检查的维度，不许直接落到单一动作。
    pub dimensions: Vec<&'static str>,
    /// 是否必须先量当前基线（性能/延迟类）。
    pub measure_first: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImplicitRequirement {
    pub trigger: String,
    pub requirements: Vec<&'static str>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PremiseConflict {
    pub trigger: String,
    pub reality: &'static str,
    pub alternative: &'static str,
}

/// 澄清预算：默认自行推进；只有高代价且不可回退时才问一次。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClarificationMode {
    Proceed,
    AskOnce,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClarificationDecision {
    pub mode: ClarificationMode,
    pub reason: String,
    /// 必须带默认选项，不能把决策成本推回给用户。
    pub default_choice: Option<String>,
}

/// 回合入口硬闸的结论（生成前拦截，不是提示词建议）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClarificationGate {
    /// 放行：低代价、指令明确、或用户已明确要求「别问了直接做」。
    Proceed,
    /// 拦一次：先给用户一句确认，本轮不调模型。
    Ask {
        /// 命中规则（日志可观测用），如「命中不可逆动作「删了」且需求存在歧义」。
        rule: String,
        /// 面向用户的拦截原因（不夹技术黑话）。
        reason: String,
        /// 必须可执行的默认选项，不能把决策成本推回给用户。
        default_choice: String,
    },
}

/// 一次白话输入的完整理解账本。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IntentReading {
    pub raw: String,
    /// 纯问候/道谢不注入，避免把寒暄也变成任务。
    pub is_substantive: bool,
    pub vague: Vec<VagueReading>,
    pub implicit: Vec<ImplicitRequirement>,
    pub premise_conflicts: Vec<PremiseConflict>,
    pub trailing: Option<TrailingSignal>,
    pub clarification: ClarificationDecision,
}

impl IntentReading {
    /// 解析一句白话。纯函数：同输入必得同输出。
    pub fn analyze(raw: &str) -> Self {
        let text = raw.trim();
        let lower = text.to_lowercase();
        let is_substantive = !text.is_empty() && !is_chitchat(text);

        let mut vague = Vec::new();
        for (phrases, dimensions) in VAGUE_RULES {
            if let Some(phrase) = phrases.iter().find(|p| text.contains(**p)) {
                vague.push(VagueReading {
                    phrase: (*phrase).to_string(),
                    dimensions: dimensions.to_vec(),
                    measure_first: dimensions
                        .iter()
                        .any(|d| matches!(*d, "响应延迟" | "首屏时间" | "渲染帧率" | "当前基线")),
                });
            }
        }

        let mut implicit = Vec::new();
        for (triggers, requirements) in IMPLICIT_RULES {
            if let Some(trigger) = triggers
                .iter()
                .find(|t| text.contains(**t) && !is_negated_mention(text, t))
            {
                implicit.push(ImplicitRequirement {
                    trigger: (*trigger).to_string(),
                    requirements: requirements.to_vec(),
                });
            }
        }

        let mut premise_conflicts = Vec::new();
        let mut used_absolutes: Vec<&'static str> = Vec::new();
        for rule in PREMISE_RULES {
            let domain_hit =
                rule.domain.is_empty() || rule.domain.iter().any(|d| lower.contains(*d));
            if !domain_hit {
                continue;
            }
            let Some(absolute) = rule.absolute.iter().find(|a| text.contains(**a)) else {
                continue;
            };
            if rule.generic && used_absolutes.contains(absolute) {
                continue;
            }
            used_absolutes.push(absolute);
            premise_conflicts.push(PremiseConflict {
                trigger: format!("{} + {}", rule.label, absolute),
                reality: rule.reality,
                alternative: rule.alternative,
            });
        }

        let trailing = detect_trailing(text);
        let clarification = decide_clarification(text, &vague, trailing.as_ref());

        IntentReading {
            raw: text.to_string(),
            is_substantive,
            vague,
            implicit,
            premise_conflicts,
            trailing,
            clarification,
        }
    }

    /// 渲染为系统提示片段；寒暄返回空串（调用方按「无注入」处理）。
    pub fn to_hint(&self) -> String {
        if !self.is_substantive {
            return String::new();
        }
        let mut out = String::new();
        out.push_str("\n\n【白话理解与推进纪律（先理解真实需求，再动手）】\n");

        // 需要「先复述」的场合：模糊 / 前提错 / 没说完 / 高代价歧义。
        // 目的：把「我的理解」摆到用户眼前，用户不必懂技术也能一眼看出跑偏。
        let needs_restate = !self.vague.is_empty()
            || !self.premise_conflicts.is_empty()
            || matches!(
                self.trailing.as_ref().map(|t| t.kind),
                Some(TrailingKind::Pause) | Some(TrailingKind::Incomplete)
            )
            || self.clarification.mode == ClarificationMode::AskOnce;
        if needs_restate {
            out.push_str(
                "- 先复述再动手：先用一两句用户能听懂的话复述「你要的结果 / 完成时你会看到什么」，\
                 确认没理解偏再动手；技术细节放在结果之后。\n",
            );
        }

        for v in &self.vague {
            out.push_str(&format!(
                "- 模糊表述「{}」：先定位到 {} 中的哪一类{}；不要直接按字面改。\n",
                v.phrase,
                v.dimensions.join(" / "),
                if v.measure_first {
                    "，并先量当前基线再改"
                } else {
                    ""
                }
            ));
        }

        if !self.implicit.is_empty() {
            out.push_str("- 用户没说但必须有的隐含需求：\n");
            for i in &self.implicit {
                out.push_str(&format!(
                    "  · 由「{}」推出：{}\n",
                    i.trigger,
                    i.requirements.join("；")
                ));
            }
        }

        for p in &self.premise_conflicts {
            out.push_str(&format!(
                "- 错误前提「{}」：真实约束是 {}\n  处理方式：先指出错在哪 → 给出真实约束 → \
                 提供一条可行的替代路线（{}）；不要照字面执行，也不要直接拒绝。\n",
                p.trigger, p.reality, p.alternative
            ));
        }

        if let Some(t) = &self.trailing {
            let directive = match t.kind {
                TrailingKind::Enumeration => {
                    "「等等」是列举收尾，不是只要列举项：补齐同类项并说明补了哪些；代价高就先做列举项并标注待补。"
                }
                TrailingKind::Pause => {
                    "这是阶段性收尾（不是最终验收）：交付一个可继续的检查点，列出下一步候选，不要宣布全部完成。"
                }
                TrailingKind::Incomplete => {
                    "句子可能没说完：先复述你理解到的部分并给出默认下一步，不要假装需求已完整。"
                }
            };
            out.push_str(&format!("- 收尾判断「{}」：{}\n", t.phrase, directive));
        }

        match self.clarification.mode {
            ClarificationMode::AskOnce => out.push_str(&format!(
                "- 澄清预算：{}。只问这一次，并给出默认选项：{}；用户不反对就按默认继续。\n",
                self.clarification.reason,
                self.clarification
                    .default_choice
                    .as_deref()
                    .unwrap_or("先按最小影响方案执行")
            )),
            ClarificationMode::Proceed => out.push_str(
                "- 澄清预算：能自己判断的自己判断；替用户补的假设在回复开头用一句话说明，\
                 做完发现假设错了要主动回头说。\n",
            ),
        }
        out.push_str(EXPRESSION_LAYERING);
        out
    }

    /// 回合入口硬闸：只有「不可逆动作 + 歧义」才拦，其余一律放行。
    ///
    /// `released` 由调用方按会话维护：用户说过「别问了直接做」后为 true，
    /// 避免同一会话被反复追问（闸门是保险，不是绊脚石）。
    pub fn gate(&self, released: bool) -> ClarificationGate {
        if released {
            return ClarificationGate::Proceed;
        }
        match self.clarification.mode {
            ClarificationMode::Proceed => ClarificationGate::Proceed,
            ClarificationMode::AskOnce => {
                ClarificationGate::Ask {
                    rule: self.clarification.reason.clone(),
                    reason: "这条指令涉及不可逆动作，而我没法从你的话里确定范围和目标；\
                         猜错之后退不回来。"
                        .to_string(),
                    default_choice: self.clarification.default_choice.clone().unwrap_or_else(
                        || "先按最小影响路径做 dry-run，保留回滚点，再执行".to_string(),
                    ),
                }
            }
        }
    }

    /// 用户是否明确要求「别问了直接做」。
    ///
    /// 只认显式放行表达；「你看着办」「你决定」恰恰是歧义，不能当同意——
    /// 否则最需要确认的那句话会被当成放行。
    pub fn is_proceed_override(text: &str) -> bool {
        const PHRASES: &[&str] = &[
            "别问了",
            "不用问",
            "别再问",
            "不要再问",
            "不用确认",
            "跳过确认",
            "直接做",
            "直接执行",
            "直接干",
            "马上做",
            "立刻做",
            "确认执行",
            "按原话执行",
            "照原话执行",
        ];
        let t = text.trim();
        !t.is_empty() && PHRASES.iter().any(|p| t.contains(p))
    }
}

/// 纯寒暄不注入：避免「你好」也被当成任务来分析。
fn is_chitchat(text: &str) -> bool {
    const GREETINGS: &[&str] = &[
        "你好", "您好", "嗨", "hi", "hello", "谢谢", "多谢", "再见", "拜拜", "嗯", "哦", "在吗",
        "好的", "好吧", "收到",
    ];
    let compact = text.trim_matches(|c: char| c.is_whitespace() || c.is_ascii_punctuation());
    GREETINGS.iter().any(|g| {
        compact.eq_ignore_ascii_case(g)
            || (compact.to_lowercase().starts_with(g)
                && compact.chars().count() <= g.chars().count() + 2)
    })
}

/// 「下载」出现在「零下载 / 零二次下载」里时是前提，不是「要能下载」的需求。
fn is_negated_mention(text: &str, phrase: &str) -> bool {
    if phrase != "下载" {
        return false;
    }
    ["零下载", "零二次下载", "不用下载", "无需下载", "免下载"]
        .iter()
        .any(|p| text.contains(p))
}

fn detect_trailing(text: &str) -> Option<TrailingSignal> {
    let t = text.trim_end();

    // 1) 显式阶段性暂停。顺序必须早于「等等」的列举语义。
    for phrase in [
        "先这样吧",
        "先这样",
        "先到这",
        "先到这儿",
        "暂时这样",
        "回头再说",
        "等会儿再说",
        "稍后继续",
        "先停一下",
        "先放着",
    ] {
        if t.contains(phrase) {
            return Some(TrailingSignal {
                kind: TrailingKind::Pause,
                phrase: phrase.to_string(),
            });
        }
    }

    // 2)「等等，…」/「等一下」是打断，通常还有下文；「A、B、C 等等」才是列举收尾。
    if t.starts_with("等等")
        || t.contains("等等，")
        || t.contains("等等,")
        || t.starts_with("等一下")
    {
        return Some(TrailingSignal {
            kind: TrailingKind::Pause,
            phrase: "等等/等一下".to_string(),
        });
    }

    // 3) 句尾连接词或未闭合标点 → 很可能没说完。
    for phrase in [
        "然后", "就是", "还有", "以及", "并且", "但是", "不过", "因为", "所以",
    ] {
        if t.ends_with(phrase) {
            return Some(TrailingSignal {
                kind: TrailingKind::Incomplete,
                phrase: phrase.to_string(),
            });
        }
    }
    if t.ends_with('，') || t.ends_with(',') || t.ends_with('…') || t.ends_with("...") {
        return Some(TrailingSignal {
            kind: TrailingKind::Incomplete,
            phrase: "句尾未闭合".to_string(),
        });
    }

    // 3.5) 句尾孤立「等等」：没有并列顿号时更像「等一下」，是打断而不是列举收尾。
    // 「要 A、B、C 等等」有顿号 → 列举；「把登录页改一版，等等」没顿号 → 没说完。
    if t.ends_with("等等") && !t.contains('、') {
        return Some(TrailingSignal {
            kind: TrailingKind::Pause,
            phrase: "等等".to_string(),
        });
    }

    // 4) 列举收尾。
    for phrase in ["等等", "之类的", "什么的", "云云"] {
        if t.contains(phrase) {
            return Some(TrailingSignal {
                kind: TrailingKind::Enumeration,
                phrase: phrase.to_string(),
            });
        }
    }
    None
}

fn decide_clarification(
    text: &str,
    vague: &[VagueReading],
    trailing: Option<&TrailingSignal>,
) -> ClarificationDecision {
    let irreversible = IRREVERSIBLE.iter().find(|w| text.contains(**w)).copied();
    let ambiguous = !vague.is_empty()
        || matches!(trailing.map(|t| t.kind), Some(TrailingKind::Incomplete))
        || text.contains("还是")
        || text.contains("或者");

    match irreversible {
        Some(trigger) if ambiguous => ClarificationDecision {
            mode: ClarificationMode::AskOnce,
            reason: format!("命中不可逆动作「{trigger}」且需求存在歧义，猜错无法回退"),
            default_choice: Some(default_choice_for(text)),
        },
        Some(_) => ClarificationDecision {
            mode: ClarificationMode::Proceed,
            reason: "动作不可逆但指令明确：按原指令执行，执行前先给出影响清单".to_string(),
            default_choice: None,
        },
        None => ClarificationDecision {
            mode: ClarificationMode::Proceed,
            reason: "未命中「高代价且不可回退」条件：自行判断并显式说明假设".to_string(),
            default_choice: None,
        },
    }
}

fn default_choice_for(text: &str) -> String {
    if text.contains("删") || text.contains("清空") {
        "先列出将被影响的对象并做备份，不执行删除；你回复「继续」后我再动手".to_string()
    } else if text.contains("发布") || text.contains("上线") {
        "先做 dry-run 并给出影响清单，不触碰生产；你确认后再发布".to_string()
    } else {
        "先按最小影响路径做 dry-run，保留回滚点，再执行".to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vague_feedback_maps_to_dimensions_not_single_action() {
        // 旧行为：没有动作词，wish 契约不触发，提示里没有任何「先定位」的约束。
        // 新行为：必须先把「不好看」拆成可检查的维度，再决定改什么。
        let r = IntentReading::analyze("这个页面不好看");
        assert!(r.is_substantive);
        assert_eq!(r.vague.len(), 1);
        let v = &r.vague[0];
        for dim in ["排版密度", "信息层级", "配色", "交互反馈"] {
            assert!(v.dimensions.contains(&dim), "缺少维度 {dim}");
        }
        let hint = r.to_hint();
        assert!(hint.contains("排版密度"));
        assert!(hint.contains("不要直接按字面改"));
    }

    #[test]
    fn implicit_requirements_are_spelled_out() {
        // 旧行为：「附件要能发」只验证发送动作本身，发送后读不到/重开丢失都算「做完了」。
        // 新行为：把用户没说但必须有的验收点显式列出。
        let r = IntentReading::analyze("附件要能发");
        assert_eq!(r.implicit.len(), 1);
        let reqs = &r.implicit[0].requirements;
        assert!(reqs.iter().any(|s| s.contains("真实读取")));
        assert!(reqs.iter().any(|s| s.contains("重开会话")));
        assert!(reqs.iter().any(|s| s.contains("明确报错")));
        let hint = r.to_hint();
        assert!(hint.contains("没说但必须有"));
    }

    #[test]
    fn false_premise_is_named_with_reality_and_alternative() {
        // 真实案例：WSL/Docker「内置 + 零二次下载」物理上做不到。
        // 旧行为：照字面执行，最后交付一个做不到的东西；或直接拒绝。
        // 新行为：指出错在哪 → 给真实约束 → 给一条能做到的替代路线。
        let r = IntentReading::analyze("WSL 和 Docker 必须内置，零二次下载，用户不用装任何东西");
        assert!(!r.premise_conflicts.is_empty());
        let p = &r.premise_conflicts[0];
        assert!(p.reality.contains("可选功能"));
        assert!(p.reality.contains("管理员"));
        assert!(!p.alternative.is_empty());
        let hint = r.to_hint();
        assert!(hint.contains("不要照字面执行"));
        assert!(hint.contains("替代路线"));
        assert!(hint.contains("真实约束"));
    }

    #[test]
    fn trailing_words_are_disambiguated() {
        assert_eq!(
            IntentReading::analyze("要 A、B、C 等等")
                .trailing
                .unwrap()
                .kind,
            TrailingKind::Enumeration
        );
        assert_eq!(
            IntentReading::analyze("等等，还没说完")
                .trailing
                .unwrap()
                .kind,
            TrailingKind::Pause
        );
        assert_eq!(
            IntentReading::analyze("先这样").trailing.unwrap().kind,
            TrailingKind::Pause
        );
        assert_eq!(
            IntentReading::analyze("先做登录，然后")
                .trailing
                .unwrap()
                .kind,
            TrailingKind::Incomplete
        );

        let enumeration = IntentReading::analyze("要 A、B、C 等等").to_hint();
        let pause = IntentReading::analyze("先这样").to_hint();
        assert!(enumeration.contains("列举收尾"));
        assert!(pause.contains("阶段性收尾"));
        assert!(!enumeration.contains("阶段性收尾"));
        assert!(!pause.contains("列举收尾"));
    }

    #[test]
    fn high_cost_ambiguous_input_asks_once_with_default() {
        // 猜错代价高且不可回退 → 只问一次，且必须带默认选项。
        let r = IntentReading::analyze("把生产库没用的表都删了，你看着办");
        assert_eq!(r.clarification.mode, ClarificationMode::AskOnce);
        let default = r.clarification.default_choice.as_deref().unwrap_or("");
        assert!(default.contains("备份"), "默认选项必须可执行：{default}");
        assert!(r.to_hint().contains("默认选项"));

        // 指令明确时不打断用户。
        let clear = IntentReading::analyze("删除 test.txt");
        assert_eq!(clear.clarification.mode, ClarificationMode::Proceed);

        // 低代价的模糊需求也不打断，自行判断并说明假设。
        let low_cost = IntentReading::analyze("这个页面不好看");
        assert_eq!(low_cost.clarification.mode, ClarificationMode::Proceed);
    }

    #[test]
    fn assumptions_must_be_declared() {
        let hint = IntentReading::analyze("帮我做一个登录页").to_hint();
        assert!(hint.contains("假设"));
        assert!(hint.contains("主动回头说"));
    }

    #[test]
    fn expression_layering_is_always_present_for_substantive_input() {
        let hint = IntentReading::analyze("把标题改成蓝色").to_hint();
        assert!(hint.contains("表达分层"));
        assert!(hint.contains("文件:行"));
        assert!(!hint.contains(".rs:"));
    }

    #[test]
    fn chitchat_gets_no_injection() {
        assert!(IntentReading::analyze("你好").to_hint().is_empty());
        assert!(IntentReading::analyze("谢谢").to_hint().is_empty());
        assert!(IntentReading::analyze("   ").to_hint().is_empty());
    }

    #[test]
    fn analysis_is_deterministic() {
        let a = IntentReading::analyze("这个页面不好看，附件要能发");
        let b = IntentReading::analyze("这个页面不好看，附件要能发");
        assert_eq!(a, b);
    }

    /// 硬闸三类：拦 / 不拦 / 放行。直接跑生产判定 `gate()`，打印真实读数。
    #[test]
    fn gate_matrix_block_skip_release() {
        let risky = IntentReading::analyze("把生产库没用的表都删了，你看着办");
        assert!(matches!(risky.gate(false), ClarificationGate::Ask { .. }));
        // 同一句话在会话已放行后不再拦。
        assert_eq!(risky.gate(true), ClarificationGate::Proceed);

        // 普通模糊：不能停住，拆维度后直接干。
        let vague = IntentReading::analyze("这个页面不好看");
        assert_eq!(vague.gate(false), ClarificationGate::Proceed);

        // 不可逆但指令明确：不拦。
        let clear = IntentReading::analyze("删除 test.txt");
        assert_eq!(clear.gate(false), ClarificationGate::Proceed);

        // 放行表达只认显式说法；「你看着办」是歧义，绝不能当同意。
        assert!(IntentReading::is_proceed_override("别问了直接做"));
        assert!(IntentReading::is_proceed_override("不用确认，直接执行"));
        assert!(!IntentReading::is_proceed_override("你看着办"));
        assert!(!IntentReading::is_proceed_override("这个页面不好看"));
    }

    /// 任务要求的五类可跑用例：每类都断言判定，并打印真实注入文本。
    #[test]
    fn five_required_input_categories() {
        // 1) 需求模糊：没有动作词，wish 契约不触发，本层必须把它拆成可检查维度。
        let r = IntentReading::analyze("这个页面不好看");
        assert_eq!(r.vague.len(), 1);
        assert_eq!(r.clarification.mode, ClarificationMode::Proceed);
        println!("[需求模糊]\n{}", r.to_hint());

        // 2) 前提错误：物理上做不到的「内置 + 零二次下载」。
        let r = IntentReading::analyze("WSL 必须内置，零二次下载");
        assert!(r
            .premise_conflicts
            .iter()
            .any(|p| p.trigger.contains("WSL")));
        println!("[前提错误]\n{}", r.to_hint());

        // 3) 说一半：句尾「等等」是打断（没有顿号并列），不是列举收尾。
        let r = IntentReading::analyze("把登录页改一版，等等");
        assert_eq!(r.trailing.as_ref().unwrap().kind, TrailingKind::Pause);
        let hint = r.to_hint();
        assert!(hint.contains("阶段性收尾"), "必须提示这是检查点而不是验收");
        assert!(hint.contains("先复述再动手"));
        println!("[说一半]\n{hint}");

        // 4) 隐含需求：用户只说了「能发」，没说发送之后必须能读到 / 重开还在。
        let r = IntentReading::analyze("附件要能发");
        assert!(r
            .implicit
            .iter()
            .flat_map(|i| i.requirements.iter())
            .any(|s| s.contains("重开会话")));
        println!("[隐含需求]\n{}", r.to_hint());

        // 5) 猜错代价高：不可逆动作 + 歧义 → 只问一次，且必须带默认选项。
        let r = IntentReading::analyze("把生产库没用的表都删了，你看着办");
        assert_eq!(r.clarification.mode, ClarificationMode::AskOnce);
        assert!(r.clarification.default_choice.is_some(), "必须给默认选项");
        println!("[猜错代价高]\n{}", r.to_hint());
    }

    /// 边界用例：下面这些**本层故意救不了**。跑出来是为了让缺口可见，
    /// 而不是让「已理解」这句话显得无所不能。详见模块文档的「救不了什么」。
    #[test]
    fn blind_spots_are_visible_not_promised() {
        let cases = [
            ("互相矛盾的硬指标", "既要零延迟又要全量精确，还得不占内存"),
            ("需要外部事实核对", "上次那个 bug 不是已经修好了吗"),
            ("跨轮指代（只分析当前句）", "就那个，再改一下"),
            ("领域常识错误且未登记", "用 React 直接编译成 iOS 原生 App"),
        ];
        for (label, text) in cases {
            let r = IntentReading::analyze(text);
            println!(
                "=== 救不了：{label} | {text} ===\n  模糊={} 隐含={} 前提={} 收尾={:?} 澄清={:?}",
                r.vague.len(),
                r.implicit.len(),
                r.premise_conflicts.len(),
                r.trailing,
                r.clarification.mode
            );
        }
    }

    /// 验收矩阵：真实白话输入 → 实际注入文本。
    ///
    /// 这是**可运行**的旧/新行为对照：每条都断言「应当被看见的纪律」，
    /// 并以 `cargo test ... acceptance_matrix -- --nocapture` 打印真实读数。
    #[test]
    fn acceptance_matrix_prints_real_readings() {
        let cases = [
            ("模糊需求", "这个页面不好看"),
            ("错误前提", "WSL 和 Docker 必须内置，零二次下载"),
            ("列举收尾", "要登录、注册、找回密码等等"),
            ("暂停收尾", "先这样"),
            ("隐含需求", "附件要能发"),
            ("高代价歧义", "把生产库没用的表都删了，你看着办"),
            ("低代价歧义", "把标题改成蓝色"),
            ("纯寒暄", "你好"),
        ];
        for (label, text) in cases {
            let hint = IntentReading::analyze(text).to_hint();
            println!("=== {label} | {text} ===");
            if hint.is_empty() {
                println!("（无注入：旧行为不变）");
            } else {
                println!("{hint}");
            }
            if label == "纯寒暄" {
                assert!(hint.is_empty(), "寒暄不得注入");
            } else {
                assert!(!hint.is_empty(), "{label} 必须有可判读的注入");
                assert!(hint.contains("表达分层"), "{label} 缺表达分层");
            }
        }
    }
}
