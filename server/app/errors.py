class ApiError(Exception):
    def __init__(self, status_code: int, code: str, message: str, extra: dict | None = None):
        super().__init__(message)
        self.status_code = status_code
        self.code = code
        self.message = message
        # 结构化附加字段（如 429 的 mode/last_delivery_result/retry_after_seconds）。
        # main.py 的通用处理器目前只渲染 ok/code/error，需要的路由自行取 extra 拼响应。
        self.extra = dict(extra) if extra else None
