-- 017_device_grant_revoke：通用设备码流程的「兑换会话」与「撤销」凭据。
--
-- 设备码兑换成功后，mt_device_grants 只有 status='consumed' 与 consumed_at_ms，
-- 既不知道换出了哪一个 mt_sessions 行，也没有用户侧撤销入口（#9 缺口）。
-- 本迁移只加两个可空列，对历史行无破坏：
--   session_id    兑换出的会话 id；撤销授权时据此同步吊销该会话（UPDATE mt_sessions）。
--   revoked_at_ms 用户主动撤销的时间；与 denied（拒绝）/ 过期区分开。
ALTER TABLE mt_device_grants ADD COLUMN session_id VARCHAR(191);
ALTER TABLE mt_device_grants ADD COLUMN revoked_at_ms BIGINT;
