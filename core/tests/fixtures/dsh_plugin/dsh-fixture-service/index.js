/**
 * 服务型 dsh 插件夹具：与 `@deepseek-ai/dsh-token-meter` 同形（default export 是
 * `class`，构造签名 `(ctx, config)`）。
 *
 * 三条方法分别覆盖宿主必须区分的三种结局：正常返回、抛错、卡死。
 *
 * 刻意不 `import "@deepseek-ai/cordis"`：夹具目录不在 `node_modules` 下，
 * Node 的裸模块解析会从本文件所在目录向上找，必然失败；而「插件自己 import
 * 了什么」不是被测对象 —— 被测的是宿主能否按服务型签名构造并调用。
 */
export default class FixtureService {
  constructor(ctx, config = {}) {
    this.ctx = ctx;
    this.config = config;
    this.marker = "fixture-service";
  }

  echo(value) {
    return { echo: value ?? null, marker: this.marker, config: this.config };
  }

  boom() {
    throw new Error("fixture boom: 方法抛错必须原样上报");
  }

  async slow() {
    await new Promise((resolve) => setTimeout(resolve, 30_000));
    return "never";
  }
}
