(function () {
  "use strict";

  const mock = window.ProofChallengeMock;
  const api = window.ProofChallengeAPI;
  const state = {
    activeTab: "challenge",
    filter: "all",
    challengeBusy: false,
    recipeBusy: false,
    recipeResult: null
  };

  const icons = {
    copy: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="9" y="9" width="11" height="11" rx="2"/><path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1"/></svg>',
    chevron: '<svg class="record__chevron" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m6 9 6 6 6-6"/></svg>',
    loading: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M21 12a9 9 0 1 1-6.2-8.6"/></svg>',
    success: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="9"/><path d="m8 12 2.5 2.5L16 9"/></svg>',
    error: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="9"/><path d="M12 7v6M12 17h.01"/></svg>'
  };

  function byId(id) {
    return document.getElementById(id);
  }

  function escapeHtml(value) {
    return String(value).replace(/[&<>"']/g, function (character) {
      return { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#039;" }[character];
    });
  }

  function asFormattedJson(value) {
    return typeof value === "string" ? value : JSON.stringify(value, null, 2);
  }

  function setButtonBusy(button, busy, label) {
    if (!button._idleContent) {
      button._idleContent = button.innerHTML;
    }
    button.disabled = busy;
    button.classList.toggle("is-loading", busy);
    button.setAttribute("aria-busy", String(busy));
    button.innerHTML = busy ? icons.loading + "<span>" + escapeHtml(label) + "</span>" : button._idleContent;
  }

  function renderFeedback(element, type, title, message, meta) {
    element.hidden = false;
    element.className = "feedback feedback--" + type;
    const details = (meta || []).map(function (item) {
      return "<code>" + escapeHtml(item) + "</code>";
    }).join("");
    element.innerHTML = '<div class="feedback__title">' + icons[type] + "<span>" + escapeHtml(title) + "</span></div>" +
      "<p>" + escapeHtml(message) + "</p>" +
      (details ? '<div class="feedback__meta">' + details + "</div>" : "");
  }

  function clearFeedback(element) {
    element.hidden = true;
    element.innerHTML = "";
    element.className = "feedback";
  }

  function renderChallenge() {
    const challenge = mock.challenge;
    const fixture = challenge.fixture;
    byId("demoBanner").textContent = mock.banner;
    byId("challengeId").textContent = challenge.id + " · engine " + challenge.engine;
    byId("challengeTitle").textContent = challenge.title;
    byId("challengeSummary").textContent = challenge.summary;
    byId("fixtureHash").textContent = fixture.sha256;
    byId("verifyCommand").textContent = challenge.command;
    byId("fixtureMeta").innerHTML = [
      ["文件", fixture.name],
      ["规模", fixture.rows + " 行 × " + fixture.columns + " 列"],
      ["体积", fixture.size],
      ["编码", fixture.encoding]
    ].map(function (row) {
      return "<div><dt>" + escapeHtml(row[0]) + "</dt><dd>" + escapeHtml(row[1]) + "</dd></div>";
    }).join("");
    byId("rubricList").innerHTML = challenge.rubric.map(function (item, index) {
      return "<li><span class=\"rubric-list__index\">" + String(index + 1).padStart(2, "0") + "</span>" +
        "<div><b>" + escapeHtml(item.title) + "</b><p>" + escapeHtml(item.requirement) + "</p></div>" +
        "<span class=\"rubric-list__weight\">" + item.weight + " 分</span></li>";
    }).join("");
    byId("environmentList").innerHTML = challenge.environment.map(function (item) {
      return "<div><dt>" + escapeHtml(item.label) + "</dt><dd>" + escapeHtml(item.value) + "</dd></div>";
    }).join("");
    byId("challengeResult").value = asFormattedJson(challenge.samples.pass);
  }

  function activateTab(name, moveFocus) {
    state.activeTab = name;
    document.querySelectorAll("[data-tab]").forEach(function (tab) {
      const active = tab.dataset.tab === name;
      tab.classList.toggle("is-active", active);
      tab.setAttribute("aria-selected", String(active));
      tab.tabIndex = active ? 0 : -1;
      if (active && moveFocus) {
        tab.focus();
      }
    });
    document.querySelectorAll("[data-panel]").forEach(function (panel) {
      const active = panel.dataset.panel === name;
      panel.hidden = !active;
      panel.classList.toggle("is-active", active);
    });
  }

  function setupTabs() {
    const tabs = Array.from(document.querySelectorAll("[data-tab]"));
    tabs.forEach(function (tab, index) {
      tab.addEventListener("click", function () { activateTab(tab.dataset.tab, false); });
      tab.addEventListener("keydown", function (event) {
        let nextIndex = null;
        if (event.key === "ArrowRight") nextIndex = (index + 1) % tabs.length;
        if (event.key === "ArrowLeft") nextIndex = (index - 1 + tabs.length) % tabs.length;
        if (event.key === "Home") nextIndex = 0;
        if (event.key === "End") nextIndex = tabs.length - 1;
        if (nextIndex !== null) {
          event.preventDefault();
          activateTab(tabs[nextIndex].dataset.tab, true);
        }
      });
    });
  }

  async function handleCopy(button, text) {
    if (button.disabled) return;
    const label = button.querySelector("span");
    const idleLabel = label ? label.textContent : "";
    const idleAria = button.getAttribute("aria-label");
    button.disabled = true;
    try {
      await api.copyText(text);
      button.classList.add("is-success");
      if (label) label.textContent = "已复制";
      button.setAttribute("aria-label", "已复制");
    } catch (error) {
      button.classList.add("is-error");
      if (label) label.textContent = "复制失败";
      button.setAttribute("aria-label", "复制失败，请手动选择文本");
    }
    window.setTimeout(function () {
      button.disabled = false;
      button.classList.remove("is-success", "is-error");
      if (label) label.textContent = idleLabel;
      if (idleAria) button.setAttribute("aria-label", idleAria);
    }, 1600);
  }

  function setupChallenge() {
    const form = byId("challengeForm");
    const input = byId("challengeResult");
    const submit = byId("challengeSubmit");
    const feedback = byId("challengeFeedback");

    document.querySelectorAll("[data-sample]").forEach(function (button) {
      button.addEventListener("click", function () {
        input.value = asFormattedJson(mock.challenge.samples[button.dataset.sample]);
        clearFeedback(feedback);
        input.focus();
      });
    });

    input.addEventListener("input", function () {
      if (!state.challengeBusy) clearFeedback(feedback);
    });

    form.addEventListener("submit", async function (event) {
      event.preventDefault();
      if (state.challengeBusy) return;
      state.challengeBusy = true;
      setButtonBusy(submit, true, "正在校验本地结果");
      renderFeedback(feedback, "loading", "校验中", "正在通过 api.js 的本地 stub 核对挑战 ID、夹具、产物与四项评分；没有上传或真实命令执行。", ["demo", "0 uploads"]);
      try {
        const result = await api.submitChallengeResult(input.value);
        if (result.ok) {
          renderFeedback(feedback, "success", result.title, result.message, [result.runId, "4/4 checks", result.status]);
        } else {
          renderFeedback(feedback, "error", result.title, result.message, [result.code, "修正后可重验"]);
        }
      } catch (error) {
        renderFeedback(feedback, "error", "本地 stub 异常", "演示校验未能完成；请保留当前文本并重新提交。没有内容被发送。", ["STUB_ERROR"]);
      } finally {
        state.challengeBusy = false;
        setButtonBusy(submit, false);
      }
    });
  }

  function recordMarkup(record) {
    const history = record.history.map(function (item) {
      return "<li><time>" + escapeHtml(item.at) + "</time><b>" + escapeHtml(item.label) + "</b><span>" + escapeHtml(item.note) + "</span></li>";
    }).join("");
    return '<details class="record record--' + escapeHtml(record.status) + '">' +
      "<summary><span class=\"record__id\">" + escapeHtml(record.id) + "</span>" +
      '<span class="record__claim"><b>' + escapeHtml(record.claim) + "</b><small>" + escapeHtml(record.currentStatus) + "</small></span>" +
      '<span class="tag tag--' + escapeHtml(record.status) + '">' + escapeHtml(record.statusLabel) + "</span>" + icons.chevron + "</summary>" +
      '<div class="record__body"><p class="record__explanation">' + escapeHtml(record.summary) + "</p>" +
      '<div class="record-command"><span class="record-command__label">REPRO COMMAND</span><div class="code-shell"><pre><code>' + escapeHtml(record.command) + '</code></pre><button class="btn btn--small btn--ghost" type="button" data-copy-record="' + escapeHtml(record.id) + '">' + icons.copy + "<span>复制命令</span></button></div></div>" +
      '<dl class="record-meta"><div><dt>当前状态</dt><dd>' + escapeHtml(record.currentStatus) + "</dd></div><div><dt>打假署名 · 登记于 " + escapeHtml(record.recordedAt) + "</dt><dd>" + escapeHtml(record.signer) + "</dd></div></dl>" +
      '<div class="history"><h4>历史记录 · 只追加，不删除</h4><ol>' + history + "</ol></div></div></details>";
  }

  function renderRecords() {
    const records = mock.falsifications.filter(function (record) {
      return state.filter === "all" || record.status === state.filter;
    });
    byId("recordCount").textContent = records.length + " / " + mock.falsifications.length + " 条公开记录";
    byId("falsificationList").innerHTML = records.length ? records.map(recordMarkup).join("") : '<p class="empty-record">这个筛选下没有演示记录；请切换筛选，历史记录不会被删除。</p>';
  }

  function setupRecords() {
    document.querySelectorAll("[data-filter]").forEach(function (button) {
      button.addEventListener("click", function () {
        state.filter = button.dataset.filter;
        document.querySelectorAll("[data-filter]").forEach(function (candidate) {
          const active = candidate === button;
          candidate.classList.toggle("is-active", active);
          candidate.setAttribute("aria-pressed", String(active));
        });
        renderRecords();
      });
    });
    byId("falsificationList").addEventListener("click", function (event) {
      const button = event.target.closest("[data-copy-record]");
      if (!button) return;
      const record = mock.falsifications.find(function (item) { return item.id === button.dataset.copyRecord; });
      if (record) handleCopy(button, record.command);
    });
    renderRecords();
  }

  function loadRecipeExample(name) {
    const example = mock.contribution[name];
    byId("recipeName").value = example.name;
    byId("recipeId").value = example.recipeId;
    byId("recipeCommand").value = example.command;
    byId("recipeManifest").value = example.manifest;
    byId("reproductionRecord").value = asFormattedJson(example.reproduction);
    byId("licenseAccepted").checked = example.licenseAccepted;
    resetRecipeReview();
  }

  function resetRecipeReview() {
    state.recipeResult = null;
    byId("acceptedReward").hidden = true;
    clearFeedback(byId("contributionFeedback"));
    renderGates();
  }

  function renderGates(resultGates) {
    const results = resultGates || [];
    byId("contributionGates").innerHTML = mock.contribution.gates.map(function (gate) {
      const result = results.find(function (item) { return item.id === gate.id; });
      const status = result ? result.status : (resultGates ? "loading" : "idle");
      const label = status === "pass" ? "通过" : status === "fail" ? "未通过" : status === "loading" ? "校验中" : "待验证";
      const tagClass = status === "pass" ? "independently-reproduced" : status === "fail" ? "falsified" : status === "loading" ? "demo" : "neutral";
      const reason = result ? result.reason : status === "loading" ? "正在运行本地文本规则 stub，不执行真实命令。" : gate.description;
      return '<li class="gate-item gate-item--' + status + '"><div class="gate-item__top"><b>' + escapeHtml(gate.label) + '</b><span class="tag tag--' + tagClass + '">' + label + '</span></div><p>' + escapeHtml(reason) + "</p></li>";
    }).join("");
  }

  function renderReward() {
    const reward = mock.contribution.acceptedReward;
    byId("rewardTitle").textContent = reward.title;
    byId("rewardDescription").textContent = reward.description;
    byId("rewardCode").textContent = reward.code;
    byId("rewardTerms").innerHTML = reward.terms.map(function (term) {
      return "<li>" + escapeHtml(term) + "</li>";
    }).join("");
    byId("acceptedReward").hidden = false;
  }

  function setupRecipe() {
    const form = byId("recipeForm");
    const submit = byId("recipeSubmit");
    const feedback = byId("contributionFeedback");
    byId("licenseText").textContent = mock.contribution.licenseText;
    loadRecipeExample("flawed");

    byId("loadFlawed").addEventListener("click", function () { loadRecipeExample("flawed"); });
    byId("loadFixed").addEventListener("click", function () { loadRecipeExample("fixed"); });
    form.addEventListener("input", function () {
      if (state.recipeResult && !state.recipeBusy) resetRecipeReview();
    });

    form.addEventListener("submit", async function (event) {
      event.preventDefault();
      if (state.recipeBusy) return;
      state.recipeBusy = true;
      state.recipeResult = null;
      byId("acceptedReward").hidden = true;
      setButtonBusy(submit, true, "门禁校验中");
      renderGates([]);
      renderFeedback(feedback, "loading", "正在运行四道门禁", "许可、密钥、沙箱、受信复现与实质审核都在浏览器内校验；没有上传或命令执行。", ["4 gates", "demo"]);
      const payload = {
        name: byId("recipeName").value.trim(),
        recipeId: byId("recipeId").value.trim(),
        command: byId("recipeCommand").value.trim(),
        manifest: byId("recipeManifest").value,
        reproduction: byId("reproductionRecord").value,
        licenseAccepted: byId("licenseAccepted").checked
      };
      try {
        const result = await api.validateRecipeContribution(payload);
        state.recipeResult = result;
        renderGates(result.gates);
        if (result.ok) {
          renderFeedback(feedback, "success", result.title, result.message, ["accepted", "4/4 gates"]);
          renderReward();
        } else {
          byId("acceptedReward").hidden = true;
          renderFeedback(feedback, "error", result.title, result.message, ["rejected", result.failedCount + " 项待修正"]);
        }
      } catch (error) {
        state.recipeResult = null;
        renderGates();
        byId("acceptedReward").hidden = true;
        renderFeedback(feedback, "error", "本地门禁 stub 异常", "演示校验未能完成；请保留修改并重新运行。没有内容被发送。", ["STUB_ERROR"]);
      } finally {
        state.recipeBusy = false;
        setButtonBusy(submit, false);
      }
    });
  }

  function setupProofMode() {
    const dialog = byId("proofPanel");
    const toggle = byId("proofToggle");
    const bar = document.querySelector("[data-proof-bar]");
    const proofItems = mock.proofs.map(function (proof) {
      return '<div class="proof__row"><p class="proof__rt">' + escapeHtml(proof.claim) + '</p><p class="proof__rv">' + escapeHtml(proof.value) + '</p><code class="proof__rc">' + escapeHtml(proof.command) + '</code><p class="proof__rs">' + escapeHtml(proof.source) + "</p></div>";
    }).join("");
    document.querySelector("[data-proof-list]").innerHTML = proofItems;
    document.querySelector("[data-proof-count]").textContent = String(document.querySelectorAll("[data-proof]").length);

    function openDialog() {
      if (typeof dialog.showModal === "function") {
        if (!dialog.open) dialog.showModal();
      } else {
        dialog.setAttribute("open", "");
      }
    }
    function closeDialog() {
      if (typeof dialog.close === "function") dialog.close();
      else dialog.removeAttribute("open");
    }
    function setProofMode(enabled, showPanel) {
      document.body.classList.toggle("proof-on", enabled);
      toggle.setAttribute("aria-pressed", String(enabled));
      bar.hidden = !enabled;
      if (showPanel) openDialog();
    }

    toggle.addEventListener("click", function () {
      const enabled = !document.body.classList.contains("proof-on");
      setProofMode(enabled, enabled);
    });
    document.querySelector("[data-proof-open]").addEventListener("click", openDialog);
    document.querySelector("[data-proof-close]").addEventListener("click", closeDialog);
    dialog.addEventListener("click", function (event) {
      if (event.target === dialog) closeDialog();
    });
  }

  function setupCopyButtons() {
    document.querySelectorAll("[data-copy-target]").forEach(function (button) {
      button.addEventListener("click", function () {
        const target = byId(button.dataset.copyTarget);
        if (target) handleCopy(button, target.textContent);
      });
    });
  }

  renderChallenge();
  setupTabs();
  setupChallenge();
  setupRecords();
  setupRecipe();
  setupProofMode();
  setupCopyButtons();
})();
