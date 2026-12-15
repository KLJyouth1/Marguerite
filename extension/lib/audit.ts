// 审计：扩展做的每一件事（拉取、kill-switch 开关、能力变更）都要留痕。
// 服务端未提供审计写入接口（POST /audit 在全仓无实现，见 docs/API-CONTRACT.md），
// 故这里只写本地只读记录，**不再承诺与服务端同步**；synced 恒为 false，UI 标注「本地记录」。
// detail 中禁止出现 token、密钥、密码、验证码等敏感值——调用方负责只传业务描述。

import { appendLocalAudit, getDeviceId } from './store';

export async function recordAudit(action: string, target: string, detail?: string): Promise<void> {
  const deviceId = await getDeviceId();
  await appendLocalAudit({
    at: new Date().toISOString(),
    actor: 'extension',
    deviceId,
    action,
    target,
    detail,
    synced: false,
  });
}
