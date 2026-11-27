"""三套后台列表接口的统一分页与筛选契约。

适用范围：``/admin``、``/gateway``、``/market-admin`` 三套控制台背后的列表端点。

为什么只统一「参数 + 响应头」而不统一响应体：
三套控制台已上线的解析分别是 数组（/admin）、``{"data": [...]}``（/gateway）、
``{"items": [...]}``（/market-admin）。直接改体会破坏现有页面，而静态资源目录
不归本线维护。因此这里统一可机械校验的部分：

* 查询参数：``limit``（1..500，默认 100）/ ``offset``（≥0，默认 0）；
  ``page`` + ``page_size`` 作为别名，与 ``/api/market/catalog`` 口径一致。
  两种写法同时出现且冲突时显式 422，不做静默取舍。
* 非法分页参数统一返回 ``422 LIST_PAGINATION_INVALID``，不落到 500，也不静默截断。
* 状态过滤统一白名单，非法值统一 ``422 STATUS_INVALID``，不再静默返回空列表。
* 统一分页响应头：``X-Total-Count`` / ``X-Limit`` / ``X-Offset``，
  三套控制台可以读同一组头，而不依赖各自的 body 形状。

计数由调用方按自己的 FROM/WHERE 执行 ``COUNT(*)``；本模块不猜 SQL。
"""
from __future__ import annotations

from fastapi import Query, Response

from app.errors import ApiError

DEFAULT_LIMIT = 100
MAX_LIMIT = 500

ORDER_STATUSES = ("created", "pending", "paid", "failed", "refunded", "cancelled", "anomaly")
PRODUCT_STATUSES = ("draft", "pending_review", "approved", "rejected", "published", "delisted")
APPEAL_STATUSES = ("open", "accepted", "denied")


class Paging:
    """FastAPI 依赖：解析并校验统一的列表分页参数。"""

    def __init__(
        self,
        limit: int | None = Query(default=None, description="每页条数，1..500，默认 100"),
        offset: int | None = Query(default=None, description="跳过条数，>=0，默认 0"),
        page: int | None = Query(default=None, description="页码（从 1 开始），与 offset 二选一"),
        page_size: int | None = Query(default=None, description="每页条数别名，与 limit 同义"),
    ) -> None:
        if limit is not None and page_size is not None and limit != page_size:
            raise ApiError(422, "LIST_PAGINATION_INVALID", "limit 与 page_size 同时给出时必须一致")
        size = limit if limit is not None else page_size if page_size is not None else DEFAULT_LIMIT
        if size < 1 or size > MAX_LIMIT:
            raise ApiError(422, "LIST_PAGINATION_INVALID", f"limit/page_size 必须在 1..{MAX_LIMIT}")
        if page is not None:
            if page < 1:
                raise ApiError(422, "LIST_PAGINATION_INVALID", "page 必须 >= 1")
            if offset not in (None, 0):
                raise ApiError(422, "LIST_PAGINATION_INVALID", "page 与 offset 不能同时给出")
            start = (page - 1) * size
            self.page = page
        else:
            start = offset or 0
            if start < 0:
                raise ApiError(422, "LIST_PAGINATION_INVALID", "offset 必须 >= 0")
            self.page = start // size + 1
        self.limit = size
        self.offset = start
        self.page_size = size

    def window(self, total: int) -> tuple[int, int]:
        return self.limit, self.offset

    def headers(self, response: Response, total: int) -> None:
        response.headers["X-Total-Count"] = str(total)
        response.headers["X-Limit"] = str(self.limit)
        response.headers["X-Offset"] = str(self.offset)


def check_status(value: str | None, allowed: tuple[str, ...], *, field: str = "status") -> str:
    """状态过滤白名单：空值表示不过滤；非法值显式 422。"""
    if not value:
        return ""
    if value not in allowed:
        raise ApiError(422, "STATUS_INVALID", f"{field} 非法：{value}；可选 {', '.join(allowed)}")
    return value
