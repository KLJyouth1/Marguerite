(function () {
  "use strict";

  const DB = window.MargueriteMock;
  const api = window.EvidenceApi;

  const state = {
    receiptOpen: true,
    rerunning: false,
    tampered: false,
    status: DB.evidence.status,
    reason: null,
    reproduction: null,
    auditRunId: DB.evidence.runId,
    inputDigest: DB.evidence.inputDigest,
    artifactHash: DB.evidence.artifactSha256,
    registeredArtifactHash: DB.evidence.artifactSha256,
    commandCopy: "idle",
    shareFields: new Set(DB.share.defaultSelected),
    shareBusy: false,
    shareCard: null,
    shareError: "",
    shareCopy: "idle",
    petBusy: false,
    pet: {
      unlocked: false,
      unlockCount: 0,
      growthKey: api.makeGrowthKey({
        eventType: "delivery",
        jobId: DB.evidence.jobId,
        acceptedRecipeId: DB.evidence.acceptedRecipeId,
        verifierId: DB.evidence.verifierId
      })
    },
    petNotice: DB.pet.lockedText,
    toastTimer: null
  };

  const $ = selector => document.querySelector(selector);

  function icon(name, extraClass) {
    return `<svg class="icon${extraClass ? ` ${extraClass}` : ""}" aria-hidden="true"><use href="#i-${name}"></use></svg>`;
  }

  function escapeHtml(value) {
    return String(value)
      .replaceAll("&", "&amp;")
      .replaceAll("<", "&lt;")
      .replaceAll(">", "&gt;")
      .replaceAll('"', "&quot;")
      .replaceAll("'", "&#039;");
  }

  function announce(message) {
    $("#live-region").textContent = message;
  }

  function showToast(message, tone) {
    const toast = $("#toast");
    window.clearTimeout(state.toastTimer);
    toast.className = `toast is-visible${tone ? ` toast--${tone}` : ""}`;
    toast.innerHTML = `${icon(tone === "danger" ? "shield-alert" : tone === "success" ? "check" : "info")}<span>${escapeHtml(message)}</span>`;
    announce(message);
    state.toastTimer = window.setTimeout(() => {
      toast.className = "toast";
    }, 3200);
  }

  function renderShell() {
    $("#chat-title").textContent = DB.shell.title;
    $("#chat-subtitle").textContent = DB.shell.subtitle;
    $("#composer-input").placeholder = DB.shell.composerPlaceholder;
    $("#session-list").innerHTML = DB.shell.sessions.map(session => `
      <div class="session-item${session.active ? " is-active" : ""}"${session.active ? ' aria-current="page"' : ""}>
        <span class="session-item__indicator" aria-hidden="true"></span>
        <div>
          <p>${escapeHtml(session.title)}</p>
          <span>${escapeHtml(session.meta)}</span>
        </div>
      </div>
    `).join("");
  }

  function renderConversation() {
    $("#user-time").textContent = DB.conversation.user.time;
    $("#user-message").textContent = DB.conversation.user.text;
    $("#user-attachment").innerHTML = `${icon("file")}<span>${escapeHtml(DB.conversation.user.attachment)}</span>`;
    $("#assistant-time").textContent = DB.conversation.assistant.time;
    $("#assistant-meta").textContent = `${DB.run.model} · ${DB.run.inputTokens + DB.run.outputTokens} tokens`;
    $("#assistant-message").textContent = DB.conversation.assistant.text;
    $("#assistant-checks").innerHTML = DB.conversation.assistant.checks.map(check => `
      <li>${icon("check")}<span>${escapeHtml(check)}</span></li>
    `).join("");
    $("#artifact-card").innerHTML = `
      <span class="artifact-card__icon">${icon("file", "icon--20")}</span>
      <div class="artifact-card__copy">
        <strong>${escapeHtml(DB.evidence.artifactName)}</strong>
        <span>Excel 工作簿 · ${escapeHtml(DB.evidence.artifactSize)} · 已登记到交付回执</span>
      </div>
      <span class="tag tag--neutral">1 个产物</span>
    `;
  }

  function currentStatus() {
    if (state.rerunning) {
      return {
        tone: "pending",
        code: "verifying",
        label: "校验中",
        title: "正在复跑证据",
        icon: "refresh"
      };
    }
    if (state.status === "unverified") {
      return {
        tone: "danger",
        code: "unverified",
        reason: state.reason,
        label: "未验证",
        title: "证据未验证",
        icon: "shield-alert"
      };
    }
    if (state.status === "independently-reproduced") {
      return {
        tone: "independent",
        code: "independently-reproduced",
        label: "独立复现",
        title: "可复跑证据",
        icon: "shield-check"
      };
    }
    return {
      tone: "self",
      code: "self-tested",
      label: "本机自测",
      title: "可复跑证据",
      icon: "shield-check"
    };
  }

  function renderEvidenceBadge() {
    const status = currentStatus();
    if (status.tone === "danger") {
      return `<span class="evidence-badge evidence-badge--danger">${icon(status.icon)}<strong>未验证</strong><span>unverified · ${escapeHtml(status.reason || "证据有效性不足")} · 不授予证据徽章</span></span>`;
    }
    if (status.tone === "pending") {
      return `<span class="evidence-badge evidence-badge--pending">${icon(status.icon, "is-spinning")}<strong>复跑校验中</strong><span>正在核对退出码与产物哈希</span></span>`;
    }
    return `<span class="evidence-badge evidence-badge--${status.tone}">${icon(status.icon)}<strong>${status.title}</strong><span>${status.code} · ${status.label}</span></span>`;
  }

  function renderVerificationSection() {
    const invalidHash = state.status === "unverified" && state.reason === "invalid_hash" && !state.rerunning;
    const reproduced = state.status === "independently-reproduced" && !state.rerunning;
    const exitCode = invalidHash ? DB.evidence.tamperedExitCode : DB.evidence.exitCode;
    const copyLabel = state.commandCopy === "copied" ? "已复制" : state.commandCopy === "error" ? "复制失败" : "复制命令";

    return `
      <section class="receipt-section evidence-section" aria-labelledby="evidence-title">
        <div class="section-heading">
          <div>
            <span class="section-kicker">REPRODUCIBLE EVIDENCE</span>
            <h4 id="evidence-title">验证证据</h4>
          </div>
          ${renderEvidenceBadge()}
        </div>

        ${invalidHash ? `
          <div class="invalid-hash-note" role="alert">
            ${icon("shield-alert")}
            <div><strong>unverified · invalid_hash</strong><p>登记哈希与观测哈希不一致，当前证据未验证；不能授予独立复现徽章或解锁工种图鉴。</p></div>
          </div>
        ` : ""}

        <div class="command-block">
          <div class="command-block__head">
            <span>${icon("terminal")}验证命令</span>
            <button class="button button--small button--ghost" type="button" data-action="copy-command">
              ${icon(state.commandCopy === "copied" ? "check" : "copy")}
              <span>${copyLabel}</span>
            </button>
          </div>
          <code>${escapeHtml(DB.evidence.command)}</code>
        </div>

        <dl class="evidence-ledger">
          <div class="ledger-row">
            <dt>退出码</dt>
            <dd><span class="exit-code ${invalidHash ? "exit-code--fail" : "exit-code--ok"}">${exitCode}</span><span>${invalidHash ? "哈希核对失败（演示）" : "命令执行完成（演示）"}</span></dd>
          </div>
          <div class="ledger-row">
            <dt>审计 runId</dt>
            <dd><code>${escapeHtml(state.auditRunId)}</code><span>仅审计与证据有效性，不参与图鉴去重</span></dd>
          </div>
          <div class="ledger-row ledger-row--hash">
            <dt>inputDigest</dt>
            <dd><code class="hash-value">${escapeHtml(state.inputDigest)}</code></dd>
          </div>
          <div class="ledger-row">
            <dt>jobId</dt>
            <dd><code>${escapeHtml(DB.evidence.jobId)}</code><span>delivery 图鉴身份</span></dd>
          </div>
          <div class="ledger-row">
            <dt>verifierId</dt>
            <dd><code>${escapeHtml(DB.evidence.verifierId)}</code></dd>
          </div>
          <div class="ledger-row">
            <dt>产物</dt>
            <dd><code>${escapeHtml(DB.evidence.artifactName)}</code><span>${escapeHtml(DB.evidence.artifactSize)}</span></dd>
          </div>
          <div class="ledger-row ledger-row--hash">
            <dt>${invalidHash ? "登记 SHA256" : "产物 SHA256"}</dt>
            <dd><code class="hash-value">${escapeHtml(state.registeredArtifactHash)}</code></dd>
          </div>
          ${invalidHash ? `
            <div class="ledger-row ledger-row--hash ledger-row--mismatch">
              <dt>观测 SHA256</dt>
              <dd><code class="hash-value">${escapeHtml(state.artifactHash)}</code></dd>
            </div>
          ` : ""}
          <div class="ledger-row">
            <dt>挑战 / 引擎</dt>
            <dd><code>${escapeHtml(DB.challenge.id)}</code><span>engine ${escapeHtml(DB.challenge.engine)}</span></dd>
          </div>
        </dl>

        <div class="verification-source ${invalidHash ? "verification-source--danger" : reproduced ? "verification-source--independent" : ""}">
          ${icon(invalidHash ? "shield-alert" : reproduced ? "shield-check" : "info")}
          <div>
            <strong>${invalidHash ? "未验证 · invalid_hash" : reproduced ? "独立复现一致" : "仅完成本机自测"}</strong>
            <p>${invalidHash
              ? "篡改演示已开启；请关闭后重新复跑，才能恢复独立验证流程。"
              : reproduced
                ? `${escapeHtml(state.reproduction.actor)} · ${escapeHtml(state.reproduction.environment)} · ${state.reproduction.durationMs} ms`
                : `${escapeHtml(DB.evidence.verifier)} · 自测不是独立验证；须由维护者或受信验证者实际复跑，第二账号不自动升级。`}</p>
          </div>
        </div>

        <div class="action-row">
          <button class="button button--primary" type="button" data-action="rerun" ${state.rerunning || state.shareBusy || state.petBusy ? "disabled" : ""}>
            ${icon("refresh", state.rerunning ? "is-spinning" : "")}
            <span>${state.rerunning ? "正在独立复跑…" : invalidHash ? "重新核对未验证记录" : "复跑并独立验证"}</span>
          </button>
          <span class="action-hint">本地 stub 延迟后返回确定性结果</span>
        </div>
      </section>
    `;
  }

  function renderDemoControls() {
    return `
      <section class="receipt-section demo-controls" aria-labelledby="demo-controls-title">
        <div>
          <h4 id="demo-controls-title">演示控制</h4>
          <p>注入产物哈希差异，检查 unverified / invalid_hash 与图鉴解锁拦截。</p>
        </div>
        <label class="switch-control">
          <input id="tamper-toggle" type="checkbox" ${state.tampered ? "checked" : ""} ${state.rerunning || state.shareBusy || state.petBusy ? "disabled" : ""}>
          <span class="switch-track" aria-hidden="true"><span></span></span>
          <span>篡改演示</span>
        </label>
      </section>
    `;
  }

  function renderShareSection() {
    const selected = Array.from(state.shareFields);
    return `
      <section class="receipt-section share-section" aria-labelledby="share-title">
        <div class="section-heading section-heading--compact">
          <div>
            <span class="section-kicker">SELECTIVE DISCLOSURE</span>
            <h4 id="share-title">分享证据卡</h4>
          </div>
          ${icon("share", "icon--20")}
        </div>
        <p class="section-description">只写入勾选字段；更改选择后需重新生成。</p>
        <fieldset class="share-fields" ${state.shareBusy ? "disabled" : ""}>
          <legend class="sr-only">选择分享字段</legend>
          ${DB.share.fields.map(field => `
            <label class="field-check">
              <input type="checkbox" value="${escapeHtml(field.key)}" data-share-field ${state.shareFields.has(field.key) ? "checked" : ""}>
              <span>${escapeHtml(field.label)}</span>
            </label>
          `).join("")}
        </fieldset>
        <div class="share-boundary">
          ${icon("info")}
          <p><strong>自测 ≠ 独立验证。</strong>独立复现必须由维护者或受信验证者实际复跑并核对一致；仅换容器或第二账号不自动升级，分享也不会升级证据等级。</p>
        </div>
        ${state.shareError ? `<p class="form-error" role="alert">${escapeHtml(state.shareError)}</p>` : ""}
        <div class="action-row">
          <button class="button button--secondary" type="button" data-action="generate-share" ${state.shareBusy || state.rerunning || state.petBusy ? "disabled" : ""}>
            ${icon(state.shareBusy ? "refresh" : "share", state.shareBusy ? "is-spinning" : "")}
            <span>${state.shareBusy ? "正在生成…" : "生成分享卡"}</span>
          </button>
          <span class="action-hint">已选 ${selected.length} / ${DB.share.fields.length} 项</span>
        </div>
        ${state.shareCard ? `
          <div class="share-preview" aria-label="分享卡预览">
            <div class="share-preview__head">
              <span class="share-preview__mark${state.status === "unverified" ? " is-danger" : ""}">${icon(state.status === "unverified" ? "shield-alert" : state.status === "independently-reproduced" ? "shield-check" : "info")}</span>
              <div><strong>${escapeHtml(state.shareCard.title)}</strong><span>仅含本次勾选字段</span></div>
              <span class="tag tag--demo">demo</span>
            </div>
            <dl class="share-preview__rows">
              ${state.shareCard.rows.map(row => `
                <div><dt>${escapeHtml(row.label)}</dt><dd>${escapeHtml(row.value)}</dd></div>
              `).join("")}
            </dl>
            <p class="share-preview__disclaimer">${escapeHtml(state.shareCard.disclaimer)}</p>
            <button class="button button--small button--ghost" type="button" data-action="copy-share">
              ${icon(state.shareCopy === "copied" ? "check" : "copy")}
              <span>${state.shareCopy === "copied" ? "分享文本已复制" : state.shareCopy === "error" ? "复制失败" : "复制分享文本"}</span>
            </button>
          </div>
        ` : ""}
      </section>
    `;
  }

  function renderPetSection() {
    const eligible = state.status === "independently-reproduced"
      && state.reason === null
      && !state.tampered
      && !state.rerunning
      && !state.shareBusy;
    const buttonLabel = state.petBusy
      ? "正在核对 growthKey…"
      : state.pet.unlocked
        ? "再次核对 · 验证去重"
        : "解锁工种作品图鉴";
    return `
      <section class="receipt-section pet-section${state.pet.unlocked ? " is-unlocked" : ""}" aria-labelledby="pet-title">
        <div class="pet-visual" aria-hidden="true">
          <span class="pet-visual__halo"></span>
          ${icon(state.pet.unlocked ? "paw" : "lock")}
        </div>
        <div class="pet-content">
          <div class="pet-heading">
            <div>
              <span class="section-kicker">JOB COLLECTION</span>
              <h4 id="pet-title">${escapeHtml(DB.pet.species)} · ${escapeHtml(DB.pet.name)}</h4>
            </div>
            <span class="tag ${state.pet.unlocked ? "tag--success" : "tag--neutral"}">${state.pet.unlocked ? "已解锁" : "未解锁"}</span>
          </div>
          <p class="section-description">${escapeHtml(state.petNotice)}</p>
          <div class="pet-evidence-identity">
            <span>工种作品：${escapeHtml(DB.challenge.title)} · ${state.pet.unlocked ? "已收录" : "未收录"}</span>
            <span>eventType = delivery · 每个工种仅解锁一次</span>
            <span>growthKey = eventType + jobId + verifierId</span>
            <code>${escapeHtml(state.pet.growthKey)}</code>
            <span>唯一证据记录按 growthKey 去重；runId、inputDigest、artifactHash 只用于审计与证据有效性。</span>
            <span>当前审计 runId：<code>${escapeHtml(state.auditRunId)}</code></span>
          </div>
          <div class="action-row">
            <button class="button button--secondary" type="button" data-action="unlock-pet" ${!eligible || state.petBusy ? "disabled" : ""}>
              ${icon(state.petBusy ? "refresh" : state.pet.unlocked ? "unlock" : "lock", state.petBusy ? "is-spinning" : "")}
              <span>${buttonLabel}</span>
            </button>
            <span class="action-hint">${eligible ? "同一工种只保留一条唯一证据记录" : "需要有效的独立复现状态"}</span>
          </div>
          <div class="pet-alternate-evidence">
            <button class="button button--small button--ghost" type="button" data-action="alternate-evidence-rerun" ${!state.pet.unlocked || !eligible || state.petBusy ? "disabled" : ""}>
              ${icon("refresh", state.petBusy ? "is-spinning" : "")}
              <span>${state.petBusy ? "正在更换三项审计值复跑…" : "换 runId + inputDigest + artifactHash 验证防刷"}</span>
            </button>
            <p>同工种一次更换三项审计值；growthKey 不变，unlockCount 不增，图鉴不重复解锁。</p>
          </div>
        </div>
      </section>
    `;
  }

  function renderReceipt() {
    const status = currentStatus();
    const mount = $("#receipt-mount");
    mount.innerHTML = `
      <section class="receipt receipt--${status.tone}" aria-label="交付回执">
        <button class="receipt__head" type="button" data-action="toggle-receipt" aria-expanded="${state.receiptOpen}" aria-controls="receipt-body">
          ${icon("list-checks")}
          <span class="receipt__title">交付回执</span>
          <span class="receipt__verdict">${status.code}${status.reason ? ` · ${status.reason}` : ""} · ${status.label}</span>
          <span class="receipt__summary">1 个产物 · ${DB.run.checksPassed}/${DB.run.checksTotal} 检查</span>
          <span class="receipt__spacer"></span>
          ${icon(state.receiptOpen ? "chevron-down" : "chevron-right")}
        </button>
        ${state.receiptOpen ? `
          <div id="receipt-body" class="receipt__body">
            <div class="receipt-audit-strip">
              <span>${icon("clock")}${DB.evidence.durationMs} ms</span>
              <span>${escapeHtml(DB.evidence.environment)}</span>
              <span class="tag tag--demo">演示台账</span>
            </div>
            ${renderVerificationSection()}
            ${renderDemoControls()}
            ${renderShareSection()}
            ${renderPetSection()}
          </div>
        ` : ""}
      </section>
    `;
  }

  async function copyCommand() {
    if (state.commandCopy === "copying") return;
    state.commandCopy = "copying";
    renderReceipt();
    const copied = await api.copyText(DB.evidence.command);
    state.commandCopy = copied ? "copied" : "error";
    renderReceipt();
    showToast(copied ? "验证命令已复制" : "复制失败，请手动选择命令", copied ? "success" : "danger");
    window.setTimeout(() => {
      state.commandCopy = "idle";
      renderReceipt();
    }, 1800);
  }

  async function rerun() {
    if (state.rerunning || state.shareBusy || state.petBusy) return;
    state.rerunning = true;
    state.shareCard = null;
    state.shareError = "";
    state.petNotice = "正在核对证据，工种图鉴操作暂时锁定。";
    renderReceipt();
    announce("正在复跑并核对证据");
    const result = await api.rerunEvidence({ tampered: state.tampered });
    state.rerunning = false;
    state.status = result.status;
    state.reason = result.reason;
    state.reproduction = result.reproduction;
    state.auditRunId = result.auditRunId;
    state.inputDigest = result.inputDigest;
    state.artifactHash = result.artifactHash;
    state.registeredArtifactHash = result.registeredArtifactHash;
    state.petNotice = result.status === "independently-reproduced"
      ? state.pet.unlocked ? DB.pet.unlockedText : "独立复现已确认，可按 delivery growthKey 解锁本工种作品一次。"
      : "unverified · invalid_hash：产物哈希不一致，不能解锁工种图鉴。";
    renderReceipt();
    showToast(
      result.status === "independently-reproduced" ? "独立复现一致：退出码与产物哈希相符" : "unverified · invalid_hash：产物哈希不一致，未授予证据徽章",
      result.status === "independently-reproduced" ? "success" : "danger"
    );
  }

  async function generateShare() {
    if (state.shareBusy || state.rerunning || state.petBusy) return;
    if (!state.shareFields.size) {
      state.shareError = DB.share.emptyError;
      state.shareCard = null;
      renderReceipt();
      showToast(DB.share.emptyError, "danger");
      return;
    }
    state.shareBusy = true;
    state.shareError = "";
    state.shareCard = null;
    renderReceipt();
    try {
      state.shareCard = await api.createShareCard({
        selectedFields: Array.from(state.shareFields),
        status: state.status,
        reason: state.reason,
        reproduction: state.reproduction,
        runId: state.auditRunId,
        artifactHash: state.artifactHash,
        registeredArtifactHash: state.registeredArtifactHash
      });
      showToast("分享卡已按勾选字段生成", "success");
    } catch (error) {
      state.shareError = error instanceof Error ? error.message : String(error);
      showToast(state.shareError, "danger");
    } finally {
      state.shareBusy = false;
      state.shareCopy = "idle";
      renderReceipt();
    }
  }

  async function copyShare() {
    if (!state.shareCard) return;
    const copied = await api.copyText(state.shareCard.text);
    state.shareCopy = copied ? "copied" : "error";
    renderReceipt();
    showToast(copied ? "分享文本已复制，验证边界说明一并保留" : "复制失败，请手动选择分享文本", copied ? "success" : "danger");
  }

  function unlockIdentity(auditRunId) {
    return {
      eventType: "delivery",
      jobId: DB.evidence.jobId,
      acceptedRecipeId: DB.evidence.acceptedRecipeId,
      verifierId: DB.evidence.verifierId,
      auditRunId,
      inputDigest: state.inputDigest,
      artifactHash: state.artifactHash
    };
  }

  function applyPetResult(result) {
    state.pet.unlocked = result.unlocked;
    state.pet.unlockCount = result.unlockCount;
    state.pet.growthKey = result.growthKey;
    state.auditRunId = result.auditRunId;
    state.inputDigest = result.inputDigest;
    state.artifactHash = result.artifactHash;
  }

  async function unlockPet() {
    if (state.petBusy || state.shareBusy || state.rerunning) return;
    const eligible = state.status === "independently-reproduced" && state.reason === null && !state.tampered;
    if (!eligible) {
      showToast("当前证据未验证，不可解锁工种图鉴", "danger");
      return;
    }
    state.petBusy = true;
    renderReceipt();
    const result = await api.unlockPet({ ...unlockIdentity(state.auditRunId), eligible });
    state.petBusy = false;
    if (result.ok) {
      applyPetResult(result);
      state.petNotice = result.alreadyUnlocked
        ? `重复解锁已拦截：growthKey 已存在，unlockCount 保持 ${result.unlockCount}，唯一证据记录不变。`
        : "delivery growthKey 已登记：本工种作品已解锁，唯一证据记录已保留。";
      showToast(result.alreadyUnlocked ? "重复 growthKey 已去重，本工种未再次解锁" : "工种作品图鉴已解锁", result.alreadyUnlocked ? "" : "success");
    } else {
      state.petNotice = "证据状态无效，工种图鉴未解锁。";
      showToast("证据状态无效，工种图鉴未解锁", "danger");
    }
    renderReceipt();
  }

  async function rerunWithAlternateEvidence() {
    if (state.petBusy || state.shareBusy || state.rerunning || !state.pet.unlocked) return;
    state.petBusy = true;
    state.petNotice = "正在同时更换 runId、inputDigest、artifactHash 复跑同一工种，并再次核对 growthKey…";
    renderReceipt();

    const rerunResult = await api.rerunEvidence({ tampered: false, alternateEvidence: true });
    state.status = rerunResult.status;
    state.reason = rerunResult.reason;
    state.reproduction = rerunResult.reproduction;
    state.auditRunId = rerunResult.auditRunId;
    state.inputDigest = rerunResult.inputDigest;
    state.artifactHash = rerunResult.artifactHash;
    state.registeredArtifactHash = rerunResult.registeredArtifactHash;
    const result = await api.unlockPet({ ...unlockIdentity(state.auditRunId), eligible: true });
    state.petBusy = false;
    applyPetResult(result);
    state.shareCard = null;
    state.shareError = "";
    state.petNotice = result.alreadyUnlocked
      ? `runId、inputDigest、artifactHash 均已更换并写入审计；growthKey 未变，unlockCount 保持 ${result.unlockCount}，本工种未再次解锁。`
      : "异常：更换三项审计值后触发了重复解锁，请检查 growthKey 组成。";
    renderReceipt();
    showToast(
      result.alreadyUnlocked ? "三项审计值已更换；growthKey 相同，unlockCount 未增加" : "检测到图鉴去重异常",
      result.alreadyUnlocked ? "success" : "danger"
    );
  }

  function bindEvents() {
    $("#receipt-mount").addEventListener("click", event => {
      const button = event.target.closest("[data-action]");
      if (!button) return;
      const action = button.dataset.action;
      if (action === "toggle-receipt") {
        state.receiptOpen = !state.receiptOpen;
        renderReceipt();
        announce(state.receiptOpen ? "交付回执已展开" : "交付回执已折叠");
      } else if (action === "copy-command") {
        void copyCommand();
      } else if (action === "rerun") {
        void rerun();
      } else if (action === "generate-share") {
        void generateShare();
      } else if (action === "copy-share") {
        void copyShare();
      } else if (action === "unlock-pet") {
        void unlockPet();
      } else if (action === "alternate-evidence-rerun") {
        void rerunWithAlternateEvidence();
      }
    });

    $("#receipt-mount").addEventListener("change", event => {
      const target = event.target;
      if (target.id === "tamper-toggle") {
        state.tampered = target.checked;
        state.status = state.tampered ? "unverified" : "self-tested";
        state.reason = state.tampered ? "invalid_hash" : null;
        state.artifactHash = state.tampered ? DB.evidence.tamperedArtifactSha256 : state.registeredArtifactHash;
        state.reproduction = null;
        state.shareCard = null;
        state.shareError = "";
        state.petNotice = state.tampered
          ? "unverified · invalid_hash：当前证据未验证，不可解锁工种图鉴。"
          : state.pet.unlocked ? DB.pet.unlockedText : DB.pet.lockedText;
        renderReceipt();
        showToast(
          state.tampered ? "已注入哈希差异：unverified · invalid_hash，图鉴解锁通道关闭" : "已移除篡改：恢复为本机自测，请重新独立复跑",
          state.tampered ? "danger" : ""
        );
        return;
      }
      if (target.matches("[data-share-field]")) {
        if (target.checked) state.shareFields.add(target.value);
        else state.shareFields.delete(target.value);
        state.shareCard = null;
        state.shareError = "";
        state.shareCopy = "idle";
        renderReceipt();
        announce(`分享字段已更新，当前选择 ${state.shareFields.size} 项`);
      }
    });
  }

  renderShell();
  renderConversation();
  renderReceipt();
  bindEvents();
})();
