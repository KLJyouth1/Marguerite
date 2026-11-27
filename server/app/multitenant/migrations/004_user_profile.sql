-- 004_user_profile：用户公开资料字段。
--
-- 设计边界：
-- * display_name 是展示名，不是登录标识；邮箱仍是唯一登录名。
-- * avatar 只保存外链或 data:image 的短值，不在这里落文件；空串表示未设置。
-- * 老库回填：用邮箱 @ 前缀作为默认展示名，避免官网顶栏出现空名字；
--   运营之后可在管理台覆盖，不会被迁移再次冲掉（迁移只跑一次）。

ALTER TABLE mt_users ADD COLUMN display_name TEXT NOT NULL DEFAULT '';
ALTER TABLE mt_users ADD COLUMN avatar TEXT NOT NULL DEFAULT '';

UPDATE mt_users
SET display_name = CASE
    WHEN instr(email, '@') > 1 THEN substr(email, 1, instr(email, '@') - 1)
    ELSE email
END
WHERE display_name = '';
