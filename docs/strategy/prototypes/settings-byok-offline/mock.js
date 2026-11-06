(function attachMockData(global) {
  'use strict';

  const namespace = global.MargueriteDemo = global.MargueriteDemo || {};

  const DB = {
    banner: {
      label: '静态原型 · 演示数据 · 不发起模型请求或扣费',
    },
    navigation: [
      {
        id: 'gateway',
        label: '网关',
        items: [
          { id: 'connection', label: '连接', icon: 'home' },
          { id: 'runtime', label: '运行时', icon: 'monitor' },
          { id: 'doctor', label: '医生', icon: 'gauge' },
        ],
      },
      {
        id: 'ai',
        label: 'AI 配置',
        items: [
          { id: 'provider', label: '模型提供方', icon: 'model' },
          { id: 'modelStrategy', label: '模型路由', icon: 'route' },
        ],
      },
      {
        id: 'capabilities',
        label: '能力',
        items: [{ id: 'capabilities', label: '能力', icon: 'sparkles' }],
      },
      {
        id: 'preferences',
        label: '偏好设置',
        items: [
          { id: 'behavior', label: '行为', icon: 'sparkles' },
          { id: 'assistant', label: '助理', icon: 'agents' },
          { id: 'privacy', label: '隐私', icon: 'shield' },
          { id: 'sandbox', label: '沙箱', icon: 'shield' },
          { id: 'memory', label: '记忆与画像', icon: 'user' },
          { id: 'appearance', label: '外观', icon: 'monitor' },
          { id: 'keyboard', label: '键盘', icon: 'keyboard' },
          { id: 'advanced', label: '高级', icon: 'gauge' },
        ],
      },
      {
        id: 'extensions',
        label: '扩展',
        items: [
          { id: 'plugins', label: '插件', icon: 'plugin' },
          { id: 'agentPresets', label: 'Agent 预设', icon: 'agents' },
          { id: 'pluginMarket', label: '插件市场', icon: 'plugin' },
          { id: 'webUiPlugins', label: 'Web UI 插件', icon: 'monitor' },
          { id: 'skinCenter', label: '皮肤中心', icon: 'sun' },
          { id: 'pet', label: '宠物', icon: 'pet' },
          { id: 'communityPlugins', label: '社区插件', icon: 'boxes' },
          { id: 'graph', label: '关系图谱', icon: 'git' },
          { id: 'collabSsh', label: '企业协同与 SSH', icon: 'terminal' },
        ],
      },
      {
        id: 'destinations',
        label: '去处',
        items: [
          { id: 'workspace', label: '工作区与工具', icon: 'boxes' },
          { id: 'insights', label: '运行观测', icon: 'gauge' },
          { id: 'library', label: '资源库', icon: 'folder' },
        ],
      },
    ],
    byok: {
      currentModel: '—',
      currentKey: '尚未配置 API Key',
      credentialState: 'none',
    },
    challenge: {
      id: 'csv-weekly-report@1',
      title: 'CSV 生成 Excel 周报',
      engine: '0.2.20',
      fixtureSha256: '0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef',
      fixture: {
        name: 'sales-week-42.csv',
        rows: 128,
        columns: ['date', 'channel', 'amount', 'note'],
        note: '内置脱敏夹具，不读取或上传你的文件；自有 CSV 须先映射 date/channel/amount，并通过 UTF-8、5 MB、10,000 行与逐行类型校验',
      },
      rubric: [
        { id: 'structure', label: '工作表结构完整' },
        { id: 'totals', label: '周汇总数值一致' },
        { id: 'exceptions', label: '异常行标记准确' },
        { id: 'format', label: 'Excel 格式与可打开性' },
      ],
    },
    offlineRun: {
      id: 'run_demo_7F3A',
      challengeId: 'csv-weekly-report@1',
      mode: 'offline',
      source: 'deterministic-local',
      providerTokens: 0,
      model: null,
      qualityNote: '仅验证固定转换流程，不代表模型质量',
    },
    evidence: {
      runId: 'run_demo_7F3A',
      artifactName: 'weekly-report.xlsx',
      artifactSha256: 'abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789',
      artifactSize: '18.4 KB',
      artifactSheets: ['周报摘要', '部门明细', '异常清单'],
      command: 'marguerite challenge verify csv-weekly-report@1 --bundle ./evidence.zip',
      status: 'self-tested',
      statusLabel: 'self-tested · 本地规则自测',
      receiptNote: '演示回执仅呈现真实产物形态，未在磁盘生成 Excel 或 evidence.zip。',
    },
    branches: [
      {
        id: 'byok',
        icon: 'cloud',
        title: 'BYOK · 自带云端 Key',
        summary: '连接你选择的服务商，使用自己的密钥与模型额度。',
        facts: [
          'Key 仅保存在本机配置，请求直连服务商',
          'provider token 与费用以服务商回传为准',
          '真实运行前需显式授权，可能产生服务商费用',
        ],
        footer: '适合已有云端模型账号，需要完整模型智能的任务',
      },
      {
        id: 'local',
        icon: 'hard-drive',
        title: '本地模型 · 自己的端点',
        summary: '连接本机已运行的模型或 OpenAI 兼容端点，无需云端 Key。',
        facts: [
          '本地模型与 deterministic-local 是两种不同运行方式',
          '不自动下载或启动模型，需先自行安装并确认资源',
          '本地端点可回传 token；云端费用为 0，不等于本地算力无成本',
        ],
        footer: '适合重视数据边界，且已具备本地模型运行条件的任务',
      },
    ],
    modeLabels: {
      recipe: '配方',
      direct: '直问',
    },
    runs: {
      recipe: {
        id: 'run_demo_7F3A',
        challengeId: 'csv-weekly-report@1',
        mode: 'recipe',
        model: 'demo-provider/same-model',
        inputTokens: 4320,
        outputTokens: 2100,
        checksPassed: 4,
        checksTotal: 4,
        priceInputPerM: 0.10,
        priceOutputPerM: 0.20,
        priceNote: '演示单价非真实报价',
        approach: '固定步骤调用工具，模型只处理必要语义环节',
      },
      direct: {
        id: 'run_demo_direct_91C8',
        challengeId: 'csv-weekly-report@1',
        mode: 'direct',
        model: 'demo-provider/same-model',
        inputTokens: 8960,
        outputTokens: 2900,
        checksPassed: 4,
        checksTotal: 4,
        priceInputPerM: 0.10,
        priceOutputPerM: 0.20,
        priceNote: '演示单价非真实报价',
        approach: '把同一任务直接交给模型，由模型自行规划完整过程',
      },
    },
    billingScenarios: [
      {
        id: 'comparable',
        label: '质量同过 4/4',
        directChecksPassed: 4,
        description: '两种路径均通过全部质量检查，可以展示同任务差额。',
      },
      {
        id: 'quality-gap',
        label: '不可比：直问 3/4',
        directChecksPassed: 3,
        description: '直问产物未通过 Excel 格式检查；质量不同，不展示 token 或成本差额。',
      },
    ],
  };

  namespace.DB = DB;
})(window);
