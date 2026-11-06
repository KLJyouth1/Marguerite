(function () {
  "use strict";

  const DB = window.MargueriteMock;
  const unlockedGrowthKeys = new Set();

  function makeGrowthKey({ eventType, jobId, acceptedRecipeId, verifierId }) {
    const identity = eventType === "delivery" ? jobId : acceptedRecipeId;
    return [eventType, identity, verifierId].join(":");
  }

  function delay(ms) {
    return new Promise(resolve => window.setTimeout(resolve, ms));
  }

  function fallbackCopy(text) {
    const textarea = document.createElement("textarea");
    textarea.value = text;
    textarea.setAttribute("readonly", "");
    textarea.style.position = "fixed";
    textarea.style.opacity = "0";
    document.body.appendChild(textarea);
    textarea.select();
    const copied = document.execCommand("copy");
    textarea.remove();
    return copied;
  }

  // Stub: 本地剪贴板适配；不发起网络请求，离线 file:// 下回退到选区复制。
  async function copyText(text) {
    await delay(120);
    try {
      if (navigator.clipboard && window.isSecureContext) {
        await navigator.clipboard.writeText(text);
        return true;
      }
      return fallbackCopy(text);
    } catch (_) {
      try {
        return fallbackCopy(text);
      } catch (_) {
        return false;
      }
    }
  }

  // Stub: POST /api/evidence/rerun；未来接入真实复跑，当前只返回确定性演示结果。
  async function rerunEvidence({ tampered, alternateEvidence = false }) {
    await delay(1100);
    const auditRunId = alternateEvidence ? DB.evidence.alternateRunId : DB.evidence.runId;
    const inputDigest = alternateEvidence ? DB.evidence.alternateInputDigest : DB.evidence.inputDigest;
    const registeredArtifactHash = alternateEvidence ? DB.evidence.alternateArtifactSha256 : DB.evidence.artifactSha256;
    if (tampered) {
      return {
        status: "unverified",
        reason: "invalid_hash",
        auditRunId,
        inputDigest,
        registeredArtifactHash,
        exitCode: DB.evidence.tamperedExitCode,
        artifactHash: DB.evidence.tamperedArtifactSha256,
        reproduction: null
      };
    }
    return {
      status: "independently-reproduced",
      reason: null,
      auditRunId,
      inputDigest,
      registeredArtifactHash,
      exitCode: DB.evidence.exitCode,
      artifactHash: registeredArtifactHash,
      reproduction: { ...DB.evidence.reproduction }
    };
  }

  function verificationLabel(status, reason) {
    if (status === "independently-reproduced") return "independently-reproduced · 独立复现一致";
    if (status === "unverified" && reason === "invalid_hash") {
      return "unverified · invalid_hash · 产物哈希不一致，证据未验证";
    }
    if (status === "unverified") return "unverified · 证据未验证";
    return "self-tested · 仅本机自测通过";
  }

  function shareValue(key, context) {
    const { status, reason, reproduction, runId, artifactHash, registeredArtifactHash } = context;
    const invalidHash = status === "unverified" && reason === "invalid_hash";
    switch (key) {
      case "runId":
        return runId;
      case "challenge":
        return `${DB.challenge.id} · engine ${DB.challenge.engine}`;
      case "command":
        return DB.evidence.command;
      case "artifactName":
        return DB.evidence.artifactName;
      case "artifactSha256":
        return invalidHash
          ? `unverified / invalid_hash · 观测 ${artifactHash} · 登记 ${registeredArtifactHash}`
          : artifactHash;
      case "exitCode":
        return String(invalidHash ? DB.evidence.tamperedExitCode : DB.evidence.exitCode);
      case "verification":
        return verificationLabel(status, reason);
      case "reproduction":
        return status === "independently-reproduced" && reproduction
          ? `${reproduction.actor} · ${reproduction.environment}`
          : "尚无独立复现记录；自测不等于独立验证";
      default:
        return "";
    }
  }

  // Stub: POST /api/share-cards；只序列化用户勾选字段，并固定附带验证边界说明。
  async function createShareCard({ selectedFields, status, reason, reproduction, runId, artifactHash, registeredArtifactHash }) {
    await delay(420);
    const selected = DB.share.fields.filter(field => selectedFields.includes(field.key));
    if (!selected.length) throw new Error(DB.share.emptyError);

    const context = { status, reason, reproduction, runId, artifactHash, registeredArtifactHash };
    const rows = selected.map(field => ({
      key: field.key,
      label: field.label,
      value: shareValue(field.key, context)
    }));
    const text = [
      DB.share.title,
      ...rows.map(row => `${row.label}: ${row.value}`),
      "",
      DB.share.disclaimer
    ].join("\n");

    return { title: DB.share.title, rows, disclaimer: DB.share.disclaimer, text };
  }

  // Stub: POST /api/pet/unlocks；审计字段只留痕，growthKey 决定工种或配方图鉴是否解锁。
  async function unlockPet({ eventType, jobId, acceptedRecipeId, verifierId, auditRunId, inputDigest, artifactHash, eligible }) {
    await delay(520);
    const growthKey = makeGrowthKey({ eventType, jobId, acceptedRecipeId, verifierId });
    const audit = { auditRunId, inputDigest, artifactHash };
    if (!eligible) {
      return { ok: false, growthKey, ...audit, unlockCount: unlockedGrowthKeys.size };
    }
    if (unlockedGrowthKeys.has(growthKey)) {
      return {
        ok: true,
        alreadyUnlocked: true,
        unlocked: true,
        growthKey,
        ...audit,
        unlockCount: unlockedGrowthKeys.size
      };
    }

    unlockedGrowthKeys.add(growthKey);
    return {
      ok: true,
      alreadyUnlocked: false,
      unlocked: true,
      growthKey,
      ...audit,
      unlockCount: unlockedGrowthKeys.size
    };
  }

  window.EvidenceApi = {
    copyText,
    makeGrowthKey,
    rerunEvidence,
    createShareCard,
    unlockPet
  };
})();
