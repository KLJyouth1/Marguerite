| 阶段 | 检查项 | 状态 | 读数 |
| --- | --- | --- | --- |
| 阶段A：来源可信与调度完整性 | `提交一致性审计 (check-commit-consistency.py)` | 通过 | 17s |
| 阶段A：来源可信与调度完整性 | `许可通道指纹与反例 (check-license-channel.py)` | 通过 | 0s |
| 阶段A：来源可信与调度完整性 | `门禁覆盖审计 (check-gate-coverage.py)` | 通过 | 0s |
| 阶段B：独立静态检查（失败继续取证） | `质量守恒静态守卫 (check_quality_gate.py)` | 通过 | 1s |
| 阶段B：独立静态检查（失败继续取证） | `接线声明对账 (check_wiring_claims.py)` | 通过 | 1s |
| 阶段B：独立静态检查（失败继续取证） | `标定协议判据自检 (calibrate_quality_gate.py --selftest)` | 通过 | 0s |
| 阶段B：独立静态检查（失败继续取证） | `多租户 DDL 可执行验收 (verify_multitenant_ddl.py)` | 通过 | 0s |
| 阶段B：独立静态检查（失败继续取证） | `E 盘构建盘弃用 (check-drive-policy.py)` | 通过 | 1s |
| 阶段B：独立静态检查（失败继续取证） | `硬编码门禁自检 (check-hardcoded-values.py --self-test)` | 通过 | 0s |
| 阶段B：独立静态检查（失败继续取证） | `硬编码门禁 (check-hardcoded-values.py)` | 通过 | 59s |
| 阶段B：独立静态检查（失败继续取证） | `墙钟断言自检 (check-wallclock-assertions.py --self-test)` | 通过 | 0s |
| 阶段B：独立静态检查（失败继续取证） | `墙钟断言门禁 (check-wallclock-assertions.py)` | 通过 | 6s |
| 阶段B：独立静态检查（失败继续取证） | `全称断言自检 (check-universal-claims.py --self-test)` | 通过 | 1s |
| 阶段B：独立静态检查（失败继续取证） | `全称断言门禁 (check-universal-claims.py)` | 通过 | 1s |
| 阶段B：独立静态检查（失败继续取证） | `MCP 就绪声明自检 (check-mcp-honesty.py --self-test)` | 通过 | 1s |
| 阶段B：独立静态检查（失败继续取证） | `MCP 就绪声明门禁 (check-mcp-honesty.py)` | 通过 | 0s |
| 阶段B：独立静态检查（失败继续取证） | `LFS 模型清单 (check-lfs-models.py)` | 通过 | 0s |
| 阶段B：独立静态检查（失败继续取证） | `文档质量判据自检 (check-doc-quality.py --selftest)` | 通过 | 1s |
| 阶段B：独立静态检查（失败继续取证） | `文档/代码 CLI 漂移 (check-doc-cli-drift.py)` | 通过 | 0s |
| 阶段B：独立静态检查（失败继续取证） | `RPC/事件契约对账 (audit_rpc_surface2.py)` | 通过 | 9s |
| 阶段B：独立静态检查（失败继续取证） | `接线审计 (audit-wiring.py)` | 通过 | 31s |
| 阶段B：独立静态检查（失败继续取证） | `四端版本号一致 (check-version-sync.py)` | 通过 | 0s |
| 阶段B：独立静态检查（失败继续取证） | `仓库密钥扫描 (check-secrets.py)` | 通过 | 81s |
| 阶段B：独立静态检查（失败继续取证） | `文档相对链接 (check-doc-links.py)` | 通过 | 1s |
| 阶段B：独立静态检查（失败继续取证） | `能力声明·机制宣称·台账对账 (check-capability-claims.py)` | 通过 | 4s |
| 阶段B：独立静态检查（失败继续取证） | `功能回归守卫 (check-feature-regression.py)` | 通过 | 0s |
| 阶段B：独立静态检查（失败继续取证） | `设置页开关读取点 (check-setting-readpoints.py)` | 通过 | 46s |
| 阶段B：独立静态检查（失败继续取证） | `文档硬宣称可执行合同 (check-doc-claim-contracts.py)` | 通过 | 0s |
| 阶段B：独立静态检查（失败继续取证） | `门禁强度自审 (audit-gate-strength.py)` | 通过 | 0s |
| 阶段B：独立静态检查（失败继续取证） | `设计权威棘轮 (check-design-authority.py)` | 通过 | 9s |
| 阶段B：独立静态检查（失败继续取证） | `文档规模与路径污染 (check-doc-size.py)` | 通过 | 1s |
| 阶段B：独立静态检查（失败继续取证） | `技能清单自检 (check-skill-manifest.py)` | 通过 | 0s |
| 阶段B：独立静态检查（失败继续取证） | `README 事实与实测记录 (check-readme-claims.py)` | 通过 | 1s |
| 阶段B：独立静态检查（失败继续取证） | `闸门调度项数台账 (check-gate-facts.py)` | 通过 | 0s |
| 阶段B：独立静态检查（失败继续取证） | `动作类 RPC 证据 (check-action-evidence.py)` | 通过 | 9s |
| 阶段B：独立静态检查（失败继续取证） | `批处理解析健康度 (check-batch-parse.py, 6 个脚本)` | 通过 | 1s |
| 阶段B：独立静态检查（失败继续取证） | `断言强度守卫 (check-assertion-strength.mjs)` | 通过 | 11s |
| 阶段B：独立静态检查（失败继续取证） | `掩码残留 (check-masked-artifacts.py)` | 通过 | 44s |
| 阶段B：独立静态检查（失败继续取证） | `页面/路由预算守卫 (check-page-budget.py)` | 通过 | 0s |
| 阶段B：独立静态检查（失败继续取证） | `假数据守卫 (check-placeholder-data.py)` | 通过 | 5s |
| 阶段B：独立静态检查（失败继续取证） | `许可证门禁 (check-license-headers.py)` | 通过 | 1s |
| 阶段B：独立静态检查（失败继续取证） | `设计令牌端点同步 (design/tokens.json)` | 通过 | 0s |
| 阶段B：独立静态检查（失败继续取证） | `webui lockfile 自洽 (npm ci --dry-run)` | 通过 | 1s |
| 阶段B：独立静态检查（失败继续取证） | `webui 依赖审计 (npm audit --audit-level=moderate)` | 通过 | 2s |
| 阶段B：独立静态检查（失败继续取证） | `gui 无前端源码守卫 (verify:no-frontend)` | 通过 | 1s |
| 阶段B：独立静态检查（失败继续取证） | `gui 壳架构不变量 (tauri.conf.json)` | 通过 | 0s |
| 阶段B：独立静态检查（失败继续取证） | `gui lockfile 自洽 (npm ci --dry-run)` | 通过 | 1s |
| 阶段B：独立静态检查（失败继续取证） | `workbench 版本一致 (VERSION ↔ backend/frontend)` | 通过 | 0s |
| 阶段B：独立静态检查（失败继续取证） | `专家定义自洽 (check-expert-parity.py)` | 通过 | 1s |
| 阶段B：独立静态检查（失败继续取证） | `改动归属标记 (check-change-ownership.py)` | 通过 | 0s |
| 阶段C：构建与测试（仅阶段A可阻断） | `core 单元测试 (cargo test -p marguerite-core --lib)` | 通过 | 606s |
| 阶段C：构建与测试（仅阶段A可阻断） | `core 集成测试 (e2e,plugin_manifest_gate,plugin_patch_gate,tui_model_panel,main_agent_capability_upgrade,third_party_integration)` | 通过 | 189s |
| 阶段C：构建与测试（仅阶段A可阻断） | `core CLI 构建 (cargo build -p marguerite-core --bin marguerite-core)` | 通过 | 173s |
| 阶段C：构建与测试（仅阶段A可阻断） | `clippy L3 零警告 (--workspace --all-targets)` | 通过 | 144s |
| 阶段C：构建与测试（仅阶段A可阻断） | `pyengine 单测 (tests/unit，无网络/无 LLM)` | 通过 | 23s |
| 阶段C：构建与测试（仅阶段A可阻断） | `pyengine 网关契约 (tests/test_gateway，无网络/无 LLM)` | 通过 | 174s |
| 阶段C：构建与测试（仅阶段A可阻断） | `pyengine 契约族 (test_ci/test_migrations/test_sandbox/test_onboarding/test_tools/test_recovery)` | 通过 | 290s |
| 阶段C：构建与测试（仅阶段A可阻断） | `workbench 单测 (离线，无 key)` | 通过 | 4s |
| 阶段C：构建与测试（仅阶段A可阻断） | `server 单测 (授权 + 多租户，离线)` | 通过 | 213s |
| 阶段C：构建与测试（仅阶段A可阻断） | `webui 类型+架构+静默失败门禁 (typecheck + silent-failures)` | 通过 | 43s |
| 阶段C：构建与测试（仅阶段A可阻断） | `webui 单测 (npm run test:unit)` | 通过 | 67s |
| 阶段C：构建与测试（仅阶段A可阻断） | `测试基线与文档对账 (check-test-baselines.py, core+webui 轴)` | 通过 | E2E_SUMMARY status=GREEN pass=111 failed=0 unverified=0 skipped=2 min_pass=111 max_skip=2 playwright_rc=0 exit=0 detail=PASS=111 ≥ baseline 111, FAILED=0, UNVERIFIED=0, SKIPPED=2 ≤ 2；17 个 spec 文件仍在待修复清单 |
| 阶段C：构建与测试（仅阶段A可阻断） | `gui 壳编译 (cargo check -p marguerite-gui)` | 通过 | 78s |
| 阶段C：构建与测试（仅阶段A可阻断） | `全量构建门禁 (cargo build --workspace)` | 通过 | 226s |
| 阶段C：构建与测试（仅阶段A可阻断） | `安装包资源卫生 (构建前 staged 树)` | 通过 | 6s |
| 阶段C：构建与测试（仅阶段A可阻断） | `发布构建 (cargo tauri build)` | 通过 | 1270s |
| 阶段C：构建与测试（仅阶段A可阻断） | `构建渠道标记 (check-build-edition.py)` | 通过 | 0s |
| 阶段C：构建与测试（仅阶段A可阻断） | `安装包资源卫生 (构建后真实树)` | 通过 | 10s |
| 阶段C：构建与测试（仅阶段A可阻断） | `安装包侧车启动冒烟 (check-sidecar-boot.py)` | 通过 | 8s |
