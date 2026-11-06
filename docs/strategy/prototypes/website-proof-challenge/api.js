(function () {
  "use strict";

  const mock = window.ProofChallengeMock;
  const CHALLENGE_DELAY = 720;
  const RECIPE_DELAY = 860;

  function later(factory, delay) {
    return new Promise(function (resolve) {
      window.setTimeout(function () {
        resolve(factory());
      }, delay);
    });
  }

  function failure(code, title, message) {
    return { ok: false, code, title, message };
  }

  function parseObject(raw) {
    const parsed = JSON.parse(raw);
    if (!parsed || Array.isArray(parsed) || typeof parsed !== "object") {
      throw new Error("JSON 顶层必须是对象");
    }
    return parsed;
  }

  function submitChallengeResult(raw) {
    return later(function () {
      if (!raw || !raw.trim()) {
        return failure("EMPTY_RESULT", "没有可校验的内容", "请先粘贴本地 verify 命令输出的 JSON，再重新提交。");
      }

      let result;
      try {
        result = parseObject(raw);
      } catch (error) {
        return failure("INVALID_JSON", "结果格式无法解析", "JSON 存在截断或语法错误。请复制完整输出，包括开头的 { 与结尾的 }。 ");
      }

      if (result.challengeId !== mock.challenge.id) {
        return failure("CHALLENGE_MISMATCH", "挑战 ID 不一致", "这份结果不属于 " + mock.challenge.id + "，请回到对应挑战重新执行命令。");
      }
      if (result.fixtureSha256 !== mock.challenge.fixtureSha256) {
        return failure("FIXTURE_MISMATCH", "夹具哈希不一致", "结果所用夹具与当前挑战不同。请核对 fixtureSha256，避免把其他数据集的成绩混入本挑战。");
      }
      if (typeof result.runId !== "string" || !/^run_[A-Za-z0-9_]+$/.test(result.runId)) {
        return failure("RUN_ID_INVALID", "runId 缺失或格式不正确", "请保留命令输出中的原始 runId，例如 run_demo_7F3A。");
      }
      if (result.artifactSha256 !== mock.evidence.artifactSha256) {
        return failure("ARTIFACT_MISMATCH", "产物哈希不一致", "weekly-report.xlsx 的 SHA256 与演示基准不符，请重新生成证据包后再提交。");
      }
      if (result.status !== "PASS" || result.checksPassed !== 4 || result.checksTotal !== 4) {
        const passed = Number.isFinite(result.checksPassed) ? result.checksPassed : 0;
        const total = Number.isFinite(result.checksTotal) ? result.checksTotal : 4;
        return failure("CHECKS_FAILED", "本地校验未通过", "当前为 " + passed + "/" + total + " 项通过。请根据本地命令输出修正失败项；这次结果不会被标成 self-tested 通过。 ");
      }

      return {
        ok: true,
        title: "本地结果已登记（演示）",
        message: "4/4 项检查通过，仅标记为 self-tested。这里没有其他复现者的独立证据，因此不会升级为 independently-reproduced。",
        runId: result.runId,
        status: "self-tested"
      };
    }, CHALLENGE_DELAY);
  }

  function scanSecrets(payload) {
    const text = [payload.command, payload.manifest, payload.reproduction].join("\n");
    const patterns = [
      /-----BEGIN (?:RSA |EC |OPENSSH )?PRIVATE KEY-----/i,
      /\b(?:api[_-]?key|secret|token|password)\s*[:=]\s*["']?(?!\$\{|env:|secrets:)[a-z0-9][a-z0-9._-]{5,}/i,
      /\bbearer\s+[a-z0-9._-]{12,}/i,
      /\bsk-[a-z0-9_-]{8,}\b/i
    ];
    return patterns.some(function (pattern) { return pattern.test(text); });
  }

  function sandboxProblem(payload) {
    if (!payload.name || !payload.recipeId) {
      return "配方名称与配方 ID 不能为空；请补齐后重验。";
    }
    if (!/^[a-z0-9][a-z0-9-]*@\d+$/.test(payload.recipeId)) {
      return "配方 ID 应使用 name@版本号 形式，例如 csv-weekly-wide@1。";
    }
    if (!/^marguerite recipe verify\s+\S/.test(payload.command)) {
      return "沙箱只接受 marguerite recipe verify <配方> 形式的本地校验命令。";
    }
    const unsafe = /(?:\bcurl\b|\bwget\b|\bInvoke-WebRequest\b|\biwr\b|\birm\b|\bsudo\b|\brm\s+-[a-z]*r|\bRemove-Item\b|\bdel\s+\/|\bformat\b|\bpip\s+install\b|\bnpm\s+install\b|[;&|`><])/i;
    if (unsafe.test(payload.command) || unsafe.test(payload.manifest)) {
      return "检测到联网、安装、提权、删除或 shell 拼接内容。请移除这些步骤，只保留本地配方校验。";
    }
    return "";
  }

  function reproductionProblem(raw) {
    let record;
    try {
      record = parseObject(raw);
    } catch (error) {
      return "复现记录不是有效 JSON 对象；请修正语法后重验。";
    }
    if (record.challengeId !== mock.challenge.id) {
      return "复现记录的 challengeId 与当前挑战不一致。";
    }
    if (record.engine !== mock.challenge.engine) {
      return "复现引擎必须为 " + mock.challenge.engine + "，不能用其他版本的成绩替代。";
    }
    if (record.artifactSha256 !== mock.evidence.artifactSha256) {
      return "复现产物 SHA256 与挑战基准不一致。";
    }
    if (!record.independentlyReproduced || record.status !== "independently-reproduced") {
      return "当前只有 self-tested 或未完成记录；需要 independently-reproduced 的独立复现证据。";
    }
    if (!record.signer || !record.contributor || record.signer === record.contributor) {
      return "复现者 signer 必须存在且不同于贡献者 contributor，不能自我复现冒充独立复现。";
    }
    if (record.verifierRole !== "trusted-reviewer" || record.actualRun !== true) {
      return "第二账号或第二安装 ID 不够；需要 trusted-reviewer 的受信验证者实际执行记录。";
    }
    if (record.substantiveReview !== "approved") {
      return "私有源资格还需要维护者确认贡献的实质价值，不能仅凭两个署名自动接受。";
    }
    return "";
  }

  function validateRecipeContribution(payload) {
    return later(function () {
      const secretFound = scanSecrets(payload);
      const sandboxFailure = sandboxProblem(payload);
      const reproductionFailure = reproductionProblem(payload.reproduction);
      const gates = [
        {
          id: "license",
          status: payload.licenseAccepted ? "pass" : "fail",
          reason: payload.licenseAccepted ? "已确认代码 Apache-2.0、说明与评测 CC BY 4.0 的分项授权与私有数据边界。" : "尚未勾选许可确认；请确认有权贡献并同意代码 Apache-2.0、说明与评测 CC BY 4.0 的分项许可。"
        },
        {
          id: "secrets",
          status: secretFound ? "fail" : "pass",
          reason: secretFound ? "检测到疑似内联凭据，匹配内容已隐藏。请改为 ${ENV_NAME} 引用后重验。" : "未发现内联密钥、令牌或私钥；这是演示文本扫描，不替代真实安全扫描。"
        },
        {
          id: "sandbox",
          status: sandboxFailure ? "fail" : "pass",
          reason: sandboxFailure || "命令形态符合本地沙箱约束；原型未执行该命令。"
        },
        {
          id: "reproduction",
          status: reproductionFailure ? "fail" : "pass",
          reason: reproductionFailure || "受信验证者实际执行、引擎版本与产物哈希一致，且维护者已确认实质价值（演示记录）。"
        }
      ];
      const failedCount = gates.filter(function (gate) { return gate.status === "fail"; }).length;

      if (failedCount > 0) {
        return {
          ok: false,
          status: "rejected",
          gates,
          failedCount,
          title: "rejected · " + failedCount + " 道门禁未通过",
          message: "逐条查看右侧失败原因，修正表单后可重新运行；没有门禁被跳过或静默计为通过。"
        };
      }

      return {
        ok: true,
        status: "accepted",
        gates,
        failedCount: 0,
        title: "accepted · 配方通过演示门禁",
        message: "受信复现与实质审核均已通过，已解锁私有源协作回报。accepted 不等于合并、发布或真实源码授权。"
      };
    }, RECIPE_DELAY);
  }

  async function copyText(text) {
    if (navigator.clipboard && window.isSecureContext) {
      try {
        await navigator.clipboard.writeText(text);
        return { ok: true };
      } catch (error) {
        // file:// 或权限受限时继续使用本地回退，不发起网络请求。
      }
    }

    const textarea = document.createElement("textarea");
    textarea.value = text;
    textarea.setAttribute("readonly", "");
    textarea.style.position = "fixed";
    textarea.style.opacity = "0";
    textarea.style.pointerEvents = "none";
    document.body.appendChild(textarea);
    textarea.select();
    let copied = false;
    try {
      copied = document.execCommand("copy");
    } finally {
      textarea.remove();
    }
    if (!copied) {
      throw new Error("COPY_UNAVAILABLE");
    }
    return { ok: true };
  }

  window.ProofChallengeAPI = {
    submitChallengeResult,
    validateRecipeContribution,
    copyText
  };
})();
