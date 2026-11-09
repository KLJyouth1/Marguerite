# 来源与授权记录：cli-anything-wps

- **上游**：<https://github.com/yb2460/cli-anything-wps>（原稿自述 MIT，已并入 harness-anything 仓库）
- **本仓快照的来源**：`%LOCALAPPDATA%\Doubao\User Data\Default\.doubao\agent_mode\workspace\.user_skills\cli-anything-wps\SKILL.md`
  （豆包用户技能目录的本地副本，2026-11-09 导入）
- **许可证判断依据**：原稿正文第 8 行写明「来源：yb2460/cli-anything-wps（MIT）」。
  源目录内**没有** LICENSE 文件，因此这里是**上游自述的 MIT**，不是我们核验过的许可证文本。
  若要对外正式分发，应向上游取回 LICENSE 原文并置于本目录。
- **改写内容**（相对原稿）：
  1. 删除「本环境已通过 pip 安装 / COM 连接已验证可对接本机 WPS 12.x」等环境断言，
     改为「使用前自检」四条可执行检查；
  2. 增加 frontmatter 字段（`version` / `author` / `homepage` / `license` / `allowed-tools`），
     对齐本仓 `skills/*/SKILL.md` 的解析字段（`core/src/skills/loader.rs`）；
  3. 明确「没有 WPS 时整体不可用、不得用 Office COM 冒充」，并保留上游的强杀进程禁令；
  4. 命令结构、工作流、预设名、质量自检维度原样保留。
- **运行依赖（本仓不提供）**：Windows + WPS Office + `pip install cli-anything-wps`。
  缺任一条件时技能会拒绝执行，而不是假装成功。
