(function () {
  "use strict";

  const fixtureSha256 = "7d3af19c84b062e5f47a0c69de81b24f99c07ab6a23f51c8904d672e15b98a30";
  const artifactSha256 = "b91e04a7c635f289d4701eab99623f45a780c6de15f24930cb8a61d25e9047f3";

  window.ProofChallengeMock = {
    banner: "静态原型 · 演示数据 · 不发起模型请求或扣费",
    challenge: {
      id: "csv-weekly-report@1",
      title: "CSV 生成 Excel 周报",
      summary: "使用同一份确定性夹具，在本机复现工作簿结构、汇总口径与异常行报告。页面只登记你粘贴的校验结果，不替你宣称独立复现。",
      engine: "0.2.20",
      fixtureSha256,
      fixture: {
        name: "weekly-sales-demo.csv",
        rows: 128,
        columns: 12,
        size: "18.4 KB",
        encoding: "UTF-8 / LF",
        sha256: fixtureSha256
      },
      command: "marguerite challenge verify csv-weekly-report@1 --bundle ./evidence.zip",
      rubric: [
        {
          id: "workbook",
          title: "工作簿可打开",
          requirement: "weekly-report.xlsx 无修复提示，包含 Summary、Regional、Exceptions 三个工作表。",
          weight: 25
        },
        {
          id: "totals",
          title: "汇总值一致",
          requirement: "净额、订单数与区域小计和夹具基准完全一致；空值不按零重复累计。",
          weight: 25
        },
        {
          id: "exceptions",
          title: "异常行可追踪",
          requirement: "7 条异常记录保留原始行号、字段名与可读原因，不静默丢弃。",
          weight: 25
        },
        {
          id: "evidence",
          title: "证据包可核对",
          requirement: "evidence.zip 内含 run.json、环境快照与产物 SHA256，runId 全链路一致。",
          weight: 25
        }
      ],
      environment: [
        { label: "引擎", value: "Marguerite 0.2.20" },
        { label: "系统", value: "Windows 11 x64" },
        { label: "运行时", value: "Python 3.12 · 本地侧车" },
        { label: "网络", value: "夹具就绪后断网执行" }
      ],
      samples: {
        pass: {
          challengeId: "csv-weekly-report@1",
          runId: "run_demo_7F3A",
          mode: "recipe",
          fixtureSha256,
          artifactName: "weekly-report.xlsx",
          artifactSha256,
          checksPassed: 4,
          checksTotal: 4,
          status: "PASS"
        },
        fail: {
          challengeId: "csv-weekly-report@1",
          runId: "run_demo_7F3A",
          mode: "recipe",
          fixtureSha256,
          artifactName: "weekly-report.xlsx",
          artifactSha256,
          checksPassed: 2,
          checksTotal: 4,
          status: "FAIL"
        },
        malformed: "{\"challengeId\":\"csv-weekly-report@1\",\"runId\":"
      }
    },
    runs: {
      recipe: {
        id: "run_demo_7F3A",
        mode: "recipe",
        model: "demo-provider/same-model",
        inputTokens: 4320,
        outputTokens: 2100,
        checksPassed: 4,
        checksTotal: 4,
        priceInputPerM: 0.10,
        priceOutputPerM: 0.20,
        priceNote: "演示单价非真实报价"
      },
      direct: {
        id: "run_demo_direct_7F3A",
        mode: "direct",
        model: "demo-provider/same-model",
        inputTokens: 8960,
        outputTokens: 2900,
        checksPassed: 4,
        checksTotal: 4,
        priceInputPerM: 0.10,
        priceOutputPerM: 0.20,
        priceNote: "演示单价非真实报价"
      },
      offline: {
        id: "run_demo_offline_7F3A",
        mode: "recipe",
        providerTokens: 0,
        source: "deterministic-local",
        checksPassed: 4,
        checksTotal: 4
      }
    },
    evidence: {
      runId: "run_demo_7F3A",
      artifactName: "weekly-report.xlsx",
      artifactSha256,
      command: "marguerite challenge verify csv-weekly-report@1 --bundle ./evidence.zip",
      status: "self-tested"
    },
    falsifications: [
      {
        id: "FALSIFY-021",
        claim: "任意 CSV 都能在 10 秒内生成周报。",
        status: "falsified",
        statusLabel: "已证伪",
        recordedAt: "2026-10-28",
        currentStatus: "已撤下无条件耗时承诺；宽表分块修复仍待独立复验。",
        summary: "128 列、20 万行夹具在同一演示环境下耗时 18.6 秒，反例稳定复现。",
        command: "marguerite challenge verify csv-weekly-report@1 --fixture ./fixtures/wide-128.csv",
        signer: "林岚 · 受信验证者实际复跑",
        history: [
          { at: "2026-10-27", label: "宣称但未验证", note: "记录原始官网宣称，未给出数据规模与计时口径。" },
          { at: "2026-10-28", label: "已证伪", note: "追加上述反例；原宣称与复现命令继续公开保留。" }
        ]
      },
      {
        id: "FALSIFY-022",
        claim: "同一配方在 macOS 与 Linux 均已独立复现。",
        status: "unverified",
        statusLabel: "宣称但未验证",
        recordedAt: "2026-11-01",
        currentStatus: "只有 Windows 自测记录；跨平台结论冻结，不进入已验证清单。",
        summary: "当前证据包缺少另外两类系统的环境快照与独立署名，不能从自测推定跨平台一致。",
        command: "marguerite challenge verify csv-weekly-report@1 --bundle ./evidence.zip --json",
        signer: "周衡 · 证据审阅",
        history: [
          { at: "2026-11-01", label: "宣称但未验证", note: "审阅时未发现 macOS / Linux 独立复现记录，标记证据缺口。" }
        ]
      },
      {
        id: "FALSIFY-019",
        claim: "异常行会被静默忽略，因此不影响周报。",
        status: "falsified",
        statusLabel: "已证伪",
        recordedAt: "2026-10-24",
        currentStatus: "该宣称与评分标准冲突，已作废；异常行必须进入 Exceptions 并保留原始行号。",
        summary: "夹具第 42、87 行的非法日期会改变净额口径；忽略后汇总与基准不一致。",
        command: "marguerite challenge verify csv-weekly-report@1 --case exceptions",
        signer: "许舟 · 社区打假 / 维护者复核",
        history: [
          { at: "2026-10-23", label: "宣称但未验证", note: "宣称来自一次口头演示，未附异常行清单。" },
          { at: "2026-10-24", label: "已证伪", note: "补充异常行反例与复现命令，保留原记录供审计。" }
        ]
      }
    ],
    contribution: {
      licenseText: "我确认有权贡献此配方；代码按 Apache-2.0、说明与公开评测材料按 CC BY 4.0 分项授权，且不含私有数据。",
      gates: [
        { id: "license", label: "许可确认", description: "必须明确授权，未勾选不会进入后续评审。" },
        { id: "secrets", label: "密钥扫描", description: "扫描清单、命令与复现记录；命中内容不会回显。" },
        { id: "sandbox", label: "沙箱约束", description: "只接受本地配方校验命令，拒绝联网、安装、提权与删除。" },
        { id: "reproduction", label: "受信复现与实质审核", description: "要求受信验证者实际执行、同引擎与同产物哈希，并经维护者确认实质价值；仅署名不同不够。" }
      ],
      flawed: {
        name: "CSV 周报 · 宽表修正版",
        recipeId: "csv-weekly-wide@1",
        command: "marguerite recipe verify ./recipes/csv-weekly-wide.yaml --bundle ./evidence.zip",
        manifest: [
          "name: csv-weekly-wide",
          "version: 1",
          "api_key: \"demo-inline-secret\"",
          "entry: python scripts/build_report.py",
          "fixture: ../../fixtures/weekly-sales-demo.csv"
        ].join("\n"),
        reproduction: {
          challengeId: "csv-weekly-report@1",
          runId: "run_demo_9B2C",
          engine: "0.2.20",
          contributor: "contributor_demo",
          signer: "contributor_demo",
          independentlyReproduced: false,
          status: "self-tested",
          artifactSha256
        },
        licenseAccepted: false
      },
      fixed: {
        name: "CSV 周报 · 宽表修正版",
        recipeId: "csv-weekly-wide@1",
        command: "marguerite recipe verify ./recipes/csv-weekly-wide.yaml --bundle ./evidence.zip",
        manifest: [
          "name: csv-weekly-wide",
          "version: 1",
          "api_key: ${CSV_REPORT_API_KEY}",
          "entry: python scripts/build_report.py",
          "fixture: ../../fixtures/weekly-sales-demo.csv"
        ].join("\n"),
        reproduction: {
          challengeId: "csv-weekly-report@1",
          runId: "run_demo_9B2C",
          engine: "0.2.20",
          contributor: "contributor_demo",
          signer: "reviewer_lin",
          verifierRole: "trusted-reviewer",
          actualRun: true,
          substantiveReview: "approved",
          independentlyReproduced: true,
          status: "independently-reproduced",
          artifactSha256
        },
        licenseAccepted: true
      },
      acceptedReward: {
        title: "私有源只读协作邀请（演示）",
        code: "SOURCE-REVIEW-7F3A",
        description: "四道门禁均为 accepted 后显示的协作回报。原型不会发送真实邀请，也不会开放任何仓库。",
        terms: ["不承诺公开源码日期", "不赠送模型额度", "不代表配方已合并或发布"]
      }
    },
    proofs: [
      {
        claim: "挑战夹具可核对",
        value: "SHA256 · 64 位",
        command: "marguerite challenge fixture inspect csv-weekly-report@1",
        source: "mock.js · 确定性演示夹具"
      },
      {
        claim: "提交只经过本地 stub",
        value: "0 次上传",
        command: "ProofChallengeAPI.submitChallengeResult(raw)",
        source: "api.js · 无 fetch、XHR 或模型调用"
      },
      {
        claim: "贡献须过全部门禁",
        value: "4 道",
        command: "ProofChallengeAPI.validateRecipeContribution(payload)",
        source: "api.js · 许可 / 密钥 / 沙箱 / 独立复现"
      }
    ]
  };
})();
