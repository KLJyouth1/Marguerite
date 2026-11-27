/**
 * cordis 的最小夹具。
 *
 * 只保留宿主真正用到的那一件东西：`Context`。真实 cordis 的 Context 承担
 * 服务注册与生命周期，夹具刻意不实现它们 —— 被测的是「宿主能否按服务型插件
 * 的构造签名 `new Plugin(ctx, config)` 把包加载起来」，不是 cordis 本身。
 */
export class Context {
  constructor() {
    this.services = new Map();
    this.injects = [];
  }

  inject(names, callback) {
    this.injects.push({ names, callback });
  }

  on() {
    return () => {};
  }
}

export default { Context };
