"""抖音连接器骨架（设计稿 §9、落地稿阶段 3）。

三段式（大管家对抖音的合法形态只有三段）：
① 准备（本地生成标题 / 话题 / 封面 / 定时计划，不碰抖音）
② 递交（经官方分享 SDK / H5 递到抖音 App，由 Noah 在抖音内亲自点发布；
   或 Noah 在创作者中心网页人工上传）
③ 回收（经官方视频数据接口读自家账号数据，写复盘）

红线（本模块绝不实现）：
- video.create 调用（只对党政机关 / 事业单位开放，Marguerite 是普通公司，
  不符合主体条件，不应提交申请）；
- 任何模拟操作 / 自动化发布（脚本 / 浏览器自动化模拟人在创作者中心点上传、
  非官方接口 / 逆向接口、插件 / 外挂、把账号密码交给第三方自动化服务、
  批量注册 / 运营多个账号）；
- 数据回收接口只做占位（官方视频数据接口待授权后接），不读他人账号数据。

OAuth 状态机：授权 / 过期 / 撤权 / 提醒。
access_token 15 天、refresh_token 30 天、最多续期 5 次、到期前 3 天提醒。
发布状态机：草稿 → 待审核 → 已批准 → 已递交抖音 → 待人在抖音内确认 →
已发布 / 审核中 → 已回收数据 → 已复盘；“已递交”与“已发布”是两个状态。
发布前本地规格校验：视频 4GB / 15 分钟 / 格式 / 水印自查。
"""

from __future__ import annotations

from dataclasses import dataclass, field
from datetime import datetime, timedelta, timezone
from enum import Enum
from typing import Optional

# 官方口径（调研综合 §4）：视频不超过 4GB、时长 15 分钟以内；图片不超过 100M；
# 推荐 16:9、720p 及以上竖版视频；常用格式推荐 mp4、webm。
MAX_VIDEO_BYTES = 4 * 1024 * 1024 * 1024
MAX_VIDEO_SECONDS = 15 * 60
MAX_IMAGE_BYTES = 100 * 1024 * 1024
ALLOWED_VIDEO_FORMATS = ("mp4", "webm")
ALLOWED_IMAGE_FORMATS = ("jpg", "jpeg", "png", "webp")

ACCESS_TOKEN_DAYS = 15
REFRESH_TOKEN_DAYS = 30
MAX_REFRESH_COUNT = 5
RENEW_REMINDER_DAYS = 3  # 到期前 3 天提醒重新授权


class OAuthState(str, Enum):
    UNAUTHORIZED = "unauthorized"      # 未授权
    AUTHORIZED = "authorized"          # 已授权
    EXPIRING_SOON = "expiring_soon"    # 到期前 3 天内：提醒重新授权
    EXPIRED = "expired"                # access_token 过期
    REVOKED = "revoked"                # 用户在抖音侧撤权（调用突然 401）


class PublishState(str, Enum):
    DRAFT = "draft"                    # 草稿
    PENDING_REVIEW = "pending_review"  # 待审核（内部）
    APPROVED = "approved"              # 已批准
    HANDED_OFF = "handed_off"          # 已递交抖音
    AWAITING_USER_CONFIRM = "awaiting_user_confirm"  # 待人在抖音内确认
    PUBLISHED = "published"            # 已发布
    UNDER_REVIEW = "under_review"      # 审核中
    DATA_COLLECTED = "data_collected"  # 已回收数据
    REVIEWED = "reviewed"              # 已复盘
    REJECTED = "rejected"              # 审核未通过
    TAKEN_DOWN = "taken_down"          # 违规下架


# 合法流转表：每一步流转留痕；“已递交”与“已发布”是两个状态。
_PUBLISH_TRANSITIONS: dict[PublishState, tuple[PublishState, ...]] = {
    PublishState.DRAFT: (PublishState.PENDING_REVIEW,),
    PublishState.PENDING_REVIEW: (PublishState.APPROVED, PublishState.REJECTED),
    PublishState.APPROVED: (PublishState.HANDED_OFF,),
    PublishState.HANDED_OFF: (PublishState.AWAITING_USER_CONFIRM,),
    PublishState.AWAITING_USER_CONFIRM: (PublishState.PUBLISHED,
                                         PublishState.UNDER_REVIEW,
                                         PublishState.REJECTED),
    PublishState.UNDER_REVIEW: (PublishState.PUBLISHED, PublishState.REJECTED,
                                PublishState.TAKEN_DOWN),
    PublishState.PUBLISHED: (PublishState.DATA_COLLECTED, PublishState.TAKEN_DOWN),
    PublishState.DATA_COLLECTED: (PublishState.REVIEWED,),
    PublishState.REVIEWED: (),
    PublishState.REJECTED: (PublishState.DRAFT,),
    PublishState.TAKEN_DOWN: (),
}


@dataclass
class OAuthTokenRecord:
    """token 生命周期进状态机。token 明文绝不存进本记录、绝不写进日志；
    本骨架只记到期时间、续期次数与状态。"""

    state: OAuthState = OAuthState.UNAUTHORIZED
    access_token_expires_at: Optional[str] = None  # ISO 8601
    refresh_token_expires_at: Optional[str] = None
    refresh_count: int = 0
    scopes: tuple[str, ...] = ()  # 最小 scope 原则：只申请当前功能用得到的 scope

    def authorize(self, *, scopes: tuple[str, ...],
                  now: Optional[datetime] = None) -> None:
        """OAuth 授权码模式换 token 后登记（只记到期时间，不记 token 明文）。"""
        moment = now or datetime.now(timezone.utc)
        self.state = OAuthState.AUTHORIZED
        self.access_token_expires_at = (moment + timedelta(days=ACCESS_TOKEN_DAYS)).isoformat()
        self.refresh_token_expires_at = (moment + timedelta(days=REFRESH_TOKEN_DAYS)).isoformat()
        self.refresh_count = 0
        self.scopes = scopes

    def refresh(self, *, now: Optional[datetime] = None) -> bool:
        """续期：最多 5 次；5 次后需用户重新授权。返回是否成功续期。"""
        if self.refresh_count >= MAX_REFRESH_COUNT:
            self.state = OAuthState.EXPIRED
            return False
        moment = now or datetime.now(timezone.utc)
        self.refresh_count += 1
        self.access_token_expires_at = (moment + timedelta(days=ACCESS_TOKEN_DAYS)).isoformat()
        self.state = OAuthState.AUTHORIZED
        return True

    def revoke(self) -> None:
        """用户在抖音侧撤权：access_token 立即失效，提示重新授权，不反复重试。"""
        self.state = OAuthState.REVOKED

    def check_expiry(self, *, now: Optional[datetime] = None) -> OAuthState:
        """到期前 3 天提醒；过期则标过期。token 失效不等于账号异常，状态分开显示。"""
        if self.state in (OAuthState.UNAUTHORIZED, OAuthState.REVOKED):
            return self.state
        moment = now or datetime.now(timezone.utc)
        if not self.access_token_expires_at:
            return self.state
        expires = datetime.fromisoformat(self.access_token_expires_at)
        if moment >= expires:
            self.state = OAuthState.EXPIRED
        elif moment >= expires - timedelta(days=RENEW_REMINDER_DAYS):
            self.state = OAuthState.EXPIRING_SOON
        else:
            self.state = OAuthState.AUTHORIZED
        return self.state


class DouyinOAuthStateMachine:
    """OAuth 状态机包装：授权 / 过期 / 撤权 / 提醒。"""

    def __init__(self, record: Optional[OAuthTokenRecord] = None) -> None:
        self.record = record or OAuthTokenRecord()

    @property
    def state(self) -> OAuthState:
        return self.record.state

    def authorize(self, *, scopes: tuple[str, ...]) -> None:
        self.record.authorize(scopes=scopes)

    def refresh(self) -> bool:
        return self.record.refresh()

    def revoke(self) -> None:
        self.record.revoke()

    def check(self) -> OAuthState:
        return self.record.check_expiry()


@dataclass
class PublishItem:
    """一条待发作品的状态机记录。每一步流转留痕。"""

    id: str
    title: str
    state: PublishState = PublishState.DRAFT
    share_id: Optional[str] = None
    handed_off_at: Optional[str] = None
    history: list[str] = field(default_factory=list)

    def transition(self, target: PublishState, *, note: str = "") -> None:
        allowed = _PUBLISH_TRANSITIONS.get(self.state, ())
        if target not in allowed:
            raise ValueError(
                f"非法流转：{self.state.value} → {target.value}；"
                f"允许：{', '.join(s.value for s in allowed) or '无'}")
        self.history.append(
            f"{datetime.now(timezone.utc).isoformat()} {self.state.value}"
            f" → {target.value} {note}".strip())
        self.state = target


class DouyinPublishStateMachine:
    """发布状态机：草稿 → 待审核 → 已批准 → 已递交抖音 →
    待人在抖音内确认 → 已发布 / 审核中 → 已回收数据 → 已复盘。"""

    def __init__(self) -> None:
        self.items: dict[str, PublishItem] = {}

    def create(self, item: PublishItem) -> None:
        if item.id in self.items:
            raise ValueError(f"作品已存在: {item.id}")
        self.items[item.id] = item

    def transition(self, item_id: str, target: PublishState,
                   *, note: str = "") -> PublishItem:
        item = self.items.get(item_id)
        if item is None:
            raise ValueError(f"未知作品: {item_id}")
        item.transition(target, note=note)
        return item

    def hand_off(self, item_id: str, *, share_id: str) -> PublishItem:
        """递交段：经官方分享 SDK / H5 递到抖音 App。

        骨架：只记 share_id 与递交时间，不调任何真实接口；
        递交后状态停在“待人在抖音内确认”，直到 Webhooks 或数据接口
        确认已发布才变“已发布”。
        """
        item = self.items.get(item_id)
        if item is None:
            raise ValueError(f"未知作品: {item_id}")
        if item.state != PublishState.APPROVED:
            raise ValueError("只有“已批准”的作品才能递交（须 Noah 先点审批卡片）")
        item.share_id = share_id
        item.handed_off_at = datetime.now(timezone.utc).isoformat()
        item.transition(PublishState.HANDED_OFF, note=f"share_id={share_id}")
        item.transition(PublishState.AWAITING_USER_CONFIRM,
                        note="待 Noah 在抖音内亲自点发布")
        return item


# -- 发布前本地规格校验 ------------------------------------------------------

@dataclass
class SpecCheckResult:
    ok: bool
    problems: list[str]


def validate_publish_spec(*, media_type: str, size_bytes: int,
                          duration_s: Optional[float] = None,
                          fmt: str = "", has_brand_watermark: bool = False,
                          title: str = "") -> SpecCheckResult:
    """发布前本地规格校验（设计稿 §9.5）：不合规不提交。

    校验项：4GB / 15 分钟 / 格式 / 水印自查。带品牌 logo / 水印的视频
    会命中审核逻辑，有较大概率导致推荐降权 / 下架 / 账号封禁——
    本校验只做自查提醒，不替平台做审核判定。
    """
    problems: list[str] = []
    if media_type == "video":
        if size_bytes > MAX_VIDEO_BYTES:
            problems.append("视频超过 4GB")
        if duration_s is not None and duration_s > MAX_VIDEO_SECONDS:
            problems.append("视频时长超过 15 分钟")
        if fmt.lower() not in ALLOWED_VIDEO_FORMATS:
            problems.append(f"视频格式不受推荐：{fmt or '未知'}（推荐 mp4、webm）")
    elif media_type == "image":
        if size_bytes > MAX_IMAGE_BYTES:
            problems.append("图片超过 100M")
        if fmt.lower() not in ALLOWED_IMAGE_FORMATS:
            problems.append(f"图片格式不受推荐：{fmt or '未知'}")
    else:
        problems.append(f"未知媒体类型：{media_type}")
    if has_brand_watermark:
        problems.append("自查：含品牌 logo / 水印，可能被降权 / 下架 / 封号，请先处理")
    if not title.strip():
        problems.append("标题为空")
    return SpecCheckResult(ok=not problems, problems=problems)


# -- 数据回收（占位） ---------------------------------------------------------

def collect_video_data(*, item_id: str, share_id: Optional[str] = None) -> dict:
    """数据回收接口占位：官方视频数据接口待授权后接。

    不发真实请求、不返回假数据。返回的状态明确写“待授权/待接通”，
    调用方须据此在界面标“未接通”，不得编造播放 / 点赞 / 评论 / 分享数。
    回收范围只读自家账号，不碰他人账号数据；离线数据只返回 30 天内创建
    的视频的数据（官方口径）。
    """
    return {
        "item_id": item_id,
        "share_id": share_id,
        "status": "not_connected",
        "detail": "官方视频数据接口待授权后接：应用审核通过 + Noah 授权后方可回收",
        "metrics": None,  # 播放 / 点赞 / 评论 / 分享：未接通，不编数字
    }
