// 审计：扩展做的每一件事（查看、批准、触发、起草修复、kill-switch）都要留痕。
// 顺序：先写服务端审计接口（失败也不阻塞本地记录），再写本地只读记录。
// detail 中禁止出现 token、密钥、密码、验证码等敏感值——调用方负责只传业务描述。

import { api } from './api';
import { appendLocalAudit, getDeviceId } from './store';

export async function recordAudit(action: string, target: string, detail?: string): Promise<void> {
  const deviceId = await getDeviceId();
  let synced = false;
  try {
    const res = await api.audit({ action, target, deviceId, detail });
    synced = res.ok;
  } catch {
    synced = false;
  }
  await appendLocalAudit({ at: new Date().toISOString(), actor: 'extension', deviceId, action, target, detail, synced });
}
