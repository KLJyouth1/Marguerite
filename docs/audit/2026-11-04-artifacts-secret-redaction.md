# 2026-11-04 artifacts 密钥脱敏记录

## 结论

`artifacts/verify-all-2026-11-01.log` 第 21、29 行各含一枚真实形态 API key。该文件未被 Git 跟踪，HEAD 中不存在此文件；但 `.gitignore:295` 的 `!/artifacts/**/*.log` 使该日志进入 secrets 门禁的 shipping 集合，因此在提交 B7 前必须脱敏。

本次只替换这两行中的密钥串为 `sk-REDACTED-20261104`，没有删除日志、裁剪内容、重排字节或添加注释。完整密钥不写入本文。

## 门禁扫描范围依据

`scripts/check-secrets.py:10-12` 说明扫描集合等同 `git add -A`：tracked 文件加 untracked-but-not-ignored 文件。

实际枚举位于 `scripts/check-secrets.py:64-71`：

```python
["git", "ls-files", "-co", "--exclude-standard", "-z"]
```

逐行密钥匹配位于 `scripts/check-secrets.py:87-106`，结果输出位于 `:108-120`。

## 15 处命中与 shipping 分类

只有下列 2 处属于门禁 shipping 范围：

- `artifacts/verify-all-2026-11-01.log:21`
- `artifacts/verify-all-2026-11-01.log:29`

以下命中不在扫描范围内，本次未修改：

- `.env:3`
- `core/.env:6`
- `artifacts/RELEASE-READINESS-STATUS.md:842`
- `artifacts/session-export/verbatim/08_开展全面的竞品分析与优化研究工作_2026-10-28_22-30_20261028T1430Z/part-03.md:19514,19936`
- `artifacts/trae-export-2026-11-02/_prose_summary.json:59`
- `artifacts/trae-export-2026-11-02/prose/06.md:1385`
- `artifacts/trae-export-2026-11-02/prose/13.md:37967`
- `artifacts/trae-export-2026-11-02/user/06.md:1952`
- `artifacts/trae-export-2026-11-02/user/13.md:15178`
- `deliverables/gstack/item10_audit_canary_check.py:5,13`
- `deliverables/rsi-upgrade-2026-10-26/extracted-needs.md:3744`
- `deliverables/software-company/marguerite-product-decisions-2026-09-26.md:364`

`docs/执行稳定后任务222.md` 已无该密钥。

## `.env` 未修改且不会提交的证明

```text
.gitignore:2:.env  .env
.gitignore:2:.env  core/.env
```

即两个文件均被 `.gitignore` 第 2 行忽略，不在 `git ls-files -co --exclude-standard` 的 shipping 集合中。本次没有读取后改写、暂存或提交它们。

目标日志的忽略规则对照：

```text
.gitignore:295:!/artifacts/**/*.log  artifacts/verify-all-2026-11-01.log
```

## 原件与逐字节校验

原件备份：

```text
E:\agent-work\secret-redactions\artifacts\verify-all-2026-11-01.log.orig
```

复制前源文件与复制后备份 SHA256 完全一致：

```text
EFE294CEE55673FBC487BD6701EABF8C13453C32C8AF5C400C13B8A74C24C23D
```

脱敏前 SHA256：

```text
EFE294CEE55673FBC487BD6701EABF8C13453C32C8AF5C400C13B8A74C24C23D
```

脱敏后 SHA256：

```text
42B53F62241D64F308DFA3023E0CA16CF5684AC9C68C46248DB34E332874B0D5
```

变更范围与字节数：

- 行号：21、29；
- 每行替换 35 字节密钥串，合计替换 70 字节原密钥内容；
- 替换标记为 20 字节；
- 文件大小从 2363 字节变为 2333 字节，净变化 -30 字节。

二进制校验结果：

```text
BACKUP_MATCH=True
NON_TARGET_LINES_BYTE_IDENTICAL=True
TARGET_ROUNDTRIP_IDENTICAL=True
```

证明方式：除第 21、29 行外逐行字节完全一致；两个目标行把替换标记还原为原密钥后，也与原件逐字节一致。这证明没有改动其它内容。

## 脱敏后门禁

```text
B7_SECRETS_AFTER_REDACTION_EXIT=0
[PASS] no real-looking API key in 11131 shipping files (10200 text files scanned)
```

本次脱敏不涉及历史改写，不表示历史中的其它凭据已经轮换；真实凭据仍应由 owner 按凭据管理流程吊销/轮换。
