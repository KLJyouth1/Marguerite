# 控制台设计系统落地说明（2026-12-07）

> 范围：官网个人中心（`server/app/account_static/`）与官网运营总控台（`server/app/admin_static/`）。
> 本轮只做视觉层重构：**不改数据结构、不改接口、不改 id、不改 account.js / admin.js 的渲染逻辑**。

## 1. 三个文件

| 文件 | 大小 | 作用 |
|---|---|---|
| `server/app/admin_static/ds.css` | 24.3 KB | 设计系统本体：令牌层 + 组件层 + 动效层。两个控制台共用。 |
| `server/app/account_static/account-ds.css` | 12.2 KB | 个人中心接入层：把现有类名映射到设计系统。 |
| `server/app/admin_static/admin-ds.css` | 6.1 KB | 运营总控台接入层：把现有类名映射到设计系统。 |

载入顺序（都是「设计系统 → 原有样式 → 接入层」，接入层最后覆盖）：

```
<!-- 个人中心 -->
<link rel="stylesheet" href="/admin/ds.css">
<link rel="stylesheet" href="./account.css">
<link rel="stylesheet" href="/admin/console-nav.css">
<link rel="stylesheet" href="/admin/console-atlas.css">
<link rel="stylesheet" href="./account-ds.css">

<!-- 运营总控台 -->
<link rel="stylesheet" href="/admin/ds.css">
<link rel="stylesheet" href="/admin/shared-ui.css">
<link rel="stylesheet" href="./admin.css">
<link rel="stylesheet" href="/admin/console-nav.css">
<link rel="stylesheet" href="/admin/console-atlas.css">
<link rel="stylesheet" href="./admin-ds.css">
```

## 2. 设计系统内容

**令牌层**：墨底 + 花瓣蓝 + 橙 strike，深浅双主题（`html[data-theme]` 切换）。
间距 4px 栅格、圆角 5 档、字号 7 级、动效时长 6 档、阴影 3 档。

**组件层**：左侧分组导航、卡片、面板、指标砖、徽标 / 标签、分段控件、按钮、表单输入、开关、进度条、额度环、数据表格、列表行、空态、骨架屏、底部标签栏。

**动效层**：入场错峰上浮、按钮悬停高光带、卡片悬停抬升、环与进度条生长、状态脉冲。
全部动效时长 ≤ 400ms，`prefers-reduced-motion: reduce` 下降到 0。

## 3. 个人中心接入点

- 左侧导航：激活态加强调色左指示条与底色；分组标签改等宽字 + 字距。
- 卡片：圆角 20px、描边、悬停抬升 2px。
- 指标砖：等宽数字（tabular-nums），悬停微抬。
- 表格：粘性表头、行悬停底色、数字等宽。
- 移动端：新增底部标签栏（概览 / 用量 / 订单 / 我的），与现有侧栏共用 `data-account-nav`，
  因此滚动监听的激活态逻辑自动同步，无需改 account.js。
- 登录 / 注册：账户类型两张卡片化，选中加强调边与勾选标记；新增两条**差异说明**，
  随个人 / 组织切换自动显隐（纯 CSS `:has()`，不依赖 JS）。

## 4. 运营总控台接入点

- 卡片 / 面板：统一圆角、描边、悬停抬升。
- 指标块、徽标、标签、分段控件、状态行、待办项：统一到设计系统形态。
- 表格：粘性表头 + 行悬停。
- 按钮：主按钮加悬停高光带与按压反馈。
- 左侧 rail、顶栏：顶栏改 sticky + 毛玻璃，图标按钮与搜索框统一形态。
- 视图内容：入场错峰动效。

## 5. 本轮实测（浏览器真机目检）

**个人中心**（1280 与 390 两个断点）：

- 1280：侧栏 264px、主区 1001px、四列指标砖各 219px，横向溢出 0。
- 390：顶栏 + 横向可滑导航 + 全宽按钮 + 堆叠卡片 + 底部标签栏（概览高亮）正常。
- 接入后核对：卡片圆角 20px、导航激活条 `rgb(96,165,250)`、标签字体为等宽、
  入场动效 `ds-rise`、标签栏桌面隐藏 / 移动端 flex。
- 账户类型切换实测：个人态显示个人说明、组织名称字段隐藏；组织态显示组织说明、
  组织名称字段出现。

**运营总控台**（1280）：侧栏 226px、顶栏 sticky、6 个导航分组 / 30 个入口、
概览视图 4 张卡片、卡片圆角 20px、入场动效 `ds-rise`、分段控件与徽标生效。

**清理脚手架后回归**：两个生产入口的样式表加载顺序与设计令牌均正确。

## 6. 本轮跑过的检查

| 检查 | 结果 |
|---|---|
| `scripts/check-doc-links.py` | EXIT=0（1796 条相对链接全通） |
| `scripts/check-universal-claims.py` | EXIT=0（874 文件，无新增全称断言） |
| `scripts/check-gate-facts.py` | EXIT=0（64 项调度对账一致） |
| `scripts/check-skill-manifest.py` | EXIT=0（10 个技能） |
| `scripts/check-readme-claims.py` | EXIT=0 |
| `scripts/check-website-authority.py` | EXIT=0（hits=0，官网外观无回归） |
| `scripts/check-website-prices.py` | EXIT=0（28 文件 0 处硬编码价格） |
| `scripts/check-website-links.py` | EXIT=0（666 条站内链接 0 断链） |
| `node --check` on account.js / admin.js | EXIT=0 |

**未跑**：`verify.sh --clean --all`（编译、测试、Python 侧车、workbench、server 全栈均未执行），
因此本文**不构成任何「已通过 / 已构建 / 已完成」声明**。

## 7. 已知边界与后续

- `ds.css` 放在 `admin_static/` 但被两个控制台共用（`/admin/ds.css` 与 `/admin/ds.css` 同源挂载）。
  个人中心通过 `/admin/ds.css` 引用；若将来 `/admin` 挂载路径变更，需同步改这一处引用。
- `server/app/admin_static/brand/` 是从 `account_static/brand/` 复制的品牌资产副本（运营台自用），
  5 个文件，均未被 gitignore 命中，可随仓库发布。
- 本层目前**没有机械门禁覆盖**（官网与设计权威门禁只扫 `website/` 与 `webui/`）。
  若要长期防回归，建议新增一条检查「两个控制台的 HTML 必须引入 ds.css 且 body 带 ds 类」。
- 未覆盖的目标：APP（`mobile/`）与桌面端（`webui/` + Tauri）尚未接入本设计系统。
