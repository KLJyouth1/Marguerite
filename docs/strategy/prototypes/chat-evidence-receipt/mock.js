(function () {
  "use strict";

  const DB = {
    challenge: {
      id: "csv-weekly-report@1",
      title: "CSV 生成 Excel 周报",
      engine: "0.2.20",
      fixtureSha256: "c41f82ad09b6753ec41f82ad09b6753ec41f82ad09b6753ec41f82ad09b6753e",
      rubric: [
        "工作表结构完整",
        "汇总公式可重算",
        "四项数据检查一致",
        "产物可重新打开"
      ]
    },
    run: {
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
    evidence: {
      jobId: "job_csv_weekly_report",
      acceptedRecipeId: "recipe_csv_weekly_report@1",
      runId: "run_demo_7F3A",
      alternateRunId: "run_demo_91C8",
      inputDigest: "a94f17c2e6083b45a94f17c2e6083b45a94f17c2e6083b45a94f17c2e6083b45",
      alternateInputDigest: "b05e28d3f7194c56b05e28d3f7194c56b05e28d3f7194c56b05e28d3f7194c56",
      verifierId: "verifier_demo_replica_02",
      artifactName: "weekly-report.xlsx",
      artifactSha256: "7f3a9c1e5b208d64f7a93c1e5b208d64f7a93c1e5b208d64f7a93c1e5b208d64",
      alternateArtifactSha256: "6e2b8d0f4a197c536e2b8d0f4a197c536e2b8d0f4a197c536e2b8d0f4a197c53",
      tamperedArtifactSha256: "8f3a9c1e5b208d64f7a93c1e5b208d64f7a93c1e5b208d64f7a93c1e5b208d65",
      command: "marguerite challenge verify csv-weekly-report@1 --bundle ./evidence.zip",
      exitCode: 0,
      tamperedExitCode: 1,
      status: "self-tested",
      verifier: "本机自测 · workspace/demo",
      environment: "Marguerite 0.2.20 · Windows / demo sandbox",
      durationMs: 1842,
      artifactSize: "18.4 KB",
      bundleName: "evidence.zip",
      reproduction: {
        actor: "受信验证者 · reviewer-02（实际复跑演示）",
        environment: "隔离演示容器 · clean-room/02",
        durationMs: 2310,
        note: "由受信验证者实际复跑并核对，退出码、产物哈希与登记值一致；环境差异本身不构成独立身份。"
      }
    },
    shell: {
      title: "CSV 周报 · 证据会话",
      subtitle: "助手产物 / 交付回执 / 可复跑证据",
      composerPlaceholder: "静态原型不发送消息",
      sessions: [
        { title: "CSV 周报 · 证据会话", meta: "刚刚 · 1 个产物", active: true },
        { title: "核对季度数据口径", meta: "昨天 · 4 项检查", active: false },
        { title: "修复表格导出格式", meta: "周一 · 2 个文件", active: false },
        { title: "本地模型离线试做", meta: "10 月 30 日", active: false }
      ]
    },
    conversation: {
      user: {
        time: "14:32",
        text: "请把这份 CSV 生成 Excel 周报，并给出可复跑的验证证据。",
        attachment: "sales-week-44.csv · 24.8 KB"
      },
      assistant: {
        time: "14:33",
        text: "周报已生成。我按 4 项检查核对了工作表结构、公式、汇总与文件可读性；命令、退出码和产物哈希已收进下方交付回执。",
        checks: [
          "周报包含概览、渠道与明细三张工作表",
          "汇总公式与源数据一致，4/4 项检查通过"
        ]
      }
    },
    share: {
      title: "Marguerite 证据分享卡",
      disclaimer: "自测 ≠ 独立验证：独立复现必须由维护者或受信验证者实际复跑并核对一致；仅换容器或第二账号不自动升级。",
      emptyError: "请至少勾选一个分享字段",
      defaultSelected: ["runId", "artifactName", "artifactSha256", "verification"],
      fields: [
        { key: "runId", label: "运行 ID" },
        { key: "challenge", label: "挑战与引擎" },
        { key: "command", label: "复跑命令" },
        { key: "artifactName", label: "产物名称" },
        { key: "artifactSha256", label: "产物 SHA256" },
        { key: "exitCode", label: "退出码" },
        { key: "verification", label: "验证结论" },
        { key: "reproduction", label: "独立复现环境" }
      ]
    },
    pet: {
      name: "苔芽",
      species: "工种作品桌宠",
      lockedText: "维护者或受信验证者实际复跑并核对一致后，可解锁本工种作品；delivery 的 growthKey 只由 eventType + jobId + verifierId 生成。",
      unlockedText: "本工种作品已收录。重复领取或更换 runId、inputDigest、artifactHash，都不会再次解锁。"
    }
  };

  window.MargueriteMock = DB;
})();
