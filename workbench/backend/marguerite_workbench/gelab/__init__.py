"""GELab-Zero App 集成骨架（Workbench 后端服务化形态）。

形态说明（已核实事实，不许改口径）：
- GELab-Zero 的推理与 Agent 运行时在电脑上（Python 3.12+、Ollama 或
  vLLM），手机只是被操作对象（开发者模式 + USB 调试 + ADB）。
- 仓库无任何 Android 客户端 / APK、无端侧推理；Noah 的想法“内置到
  App 内，让 App 在脱离桌面端的情况下也能正常运行”按仓库现状做不到
  字面意义上的内置；唯一可行的形态是后端服务化——电脑跑推理 + ADB
  控手机，App 前端只发任务、看轨迹。
- 本包是骨架：只做配置、状态探测、任务提交占位、MCP 客户端配置；
  不发真实推理、不执行真实 ADB 操作、不下载模型权重、不存任何密钥。

模块：
- config.py —— 模型配置（provider / endpoint / 模型名 / 设备选择）。
- service.py —— 状态探测（三档诚实状态）。
- tasks.py —— 任务提交骨架（未配置返回 not_connected，绝不假装已执行）。
- mcp.py —— GUI-MCP 客户端配置骨架（高隐私模式）。
- router.py —— FastAPI 路由（/api/gelab/*），供 api.py 一行挂载。
- selfcheck.py —— 纯标准库自检（不依赖 FastAPI，可在无后端环境跑）。
"""
