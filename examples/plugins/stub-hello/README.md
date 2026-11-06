# stub-hello（仅示例）

这是 `marguerite.harness/v1` 的最小离线工具示例：一份 manifest、一个 `stub.echo` 工具和本说明。它只返回输入文本，不读写文件、不联网、不执行外部命令、不调用模型，也不需要第三方 Python 包。

## 校验与独立运行

在仓库根目录执行：

```bash
python scripts/validate_plugin_manifest.py examples/plugins/stub-hello/plugin.json
python scripts/validate_plugin_manifest.py --self-test
python examples/plugins/stub-hello/echo.py --call "hello"
```

`--call` 仅用于离线演示。entry 同时读取单行 JSON-RPC 2.0 请求：

```json
{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"stub.echo","arguments":{"text":"hello"}}}
```

## 加载状态

**当前 Marguerite 内核不会加载这个 stub。** 本目录只证明 manifest 可被静态检查、entry 可独立执行；`marguerite.harness/v1` 的生产解析器、entry supervisor、安装与生命周期 RPC、授权 broker 均未接线。不要把它复制到旧 `plugins/manifests/` 目录后当成已安装插件。
