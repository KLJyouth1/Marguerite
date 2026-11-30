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


# ======================================================================
# 阶段 3（P6）新增：发布准备包 / 递交段 / 回查 / 数据回收两时间点 / 周复盘
# 落地稿 §4（3-1～3-8）。以下全部新增内容遵守同一红线：
# - video.create 绝不实现；模拟操作、非官方接口、插件 / 外挂绝不实现；
# - “已递交”≠“已发布”，状态必须分开写；
# - 递交与回收的每一步都要有 Noah 的授权状态与审批记录；
#   没有 Noah 的抖音 OAuth 授权与官方 API 审批，就诚实标未接通，不做假发布。
# ======================================================================

# 禁止清单（设计稿 §9.7 / 落地稿 §4.3 验收）：工具注册表里不得出现
# video.create 调用、模拟操作工具、非官方接口工具。查注册表即能验证。
FORBIDDEN_DOUYIN_TOOLS = (
    "video.create",
    "video_create",
    "douyin-video-create",
    "auto_publish",
    "auto-publish",
    "browser_automation_upload",
    "creator_center_auto_upload",
    "unofficial_douyin_api",
    "douyin_plugin_upload",
)


def assert_no_forbidden_tools(tool_names) -> None:
    """禁止清单验证：注册表里出现任一禁止工具即抛错。

    供阶段 4 的子智能体上线检查与自检调用；工具名做归一化比对
    （大小写 / 下划线 / 连字符统一为小写下划线）。
    """
    forbidden = {name.replace("-", "_").lower() for name in FORBIDDEN_DOUYIN_TOOLS}
    for raw in tool_names:
        normalized = str(raw).replace("-", "_").lower()
        if normalized in forbidden:
            raise ValueError(
                f"禁止工具不得注册：{raw}（设计稿 §9.7：video.create / "
                "模拟操作 / 非官方接口一律不写进方案、不进工具注册表）")


# -- 3-1 发布准备包 ---------------------------------------------------------

@dataclass
class PreparePackage:
    """发布准备包（3-1）：本地生成，不碰抖音。

    标题 / 话题 / 封面 / 定时计划 + 本地规格校验结果 + 携带组件开关。
    携带组件开关各自独立：话题默认开；@、POI、小程序各自独立开关，
    POI 与小程序默认关（需额外审批，等审批通过再开）。
    """

    item_id: str
    title: str
    topics: tuple[str, ...] = ()
    cover: str = ""  # 封面本地路径或素材 id（不含任何账号凭证）
    publish_at: Optional[str] = None  # ISO 8601 定时计划（本地排期）
    remind_at: Optional[str] = None  # 到点提醒 Noah 的时间
    # 携带组件开关（设计稿 §9.5）：话题默认开；@、POI、小程序默认关。
    topics_on: bool = True
    at_users_on: bool = False
    poi_on: bool = False
    mini_program_on: bool = False
    spec: Optional[SpecCheckResult] = None
    # 定时窗口说明：按账号实际可选范围校验，不写死 2 小时 / 14 天为平台承诺
    # （第三方口径，未核实；以 Noah 登录创作者中心后的实际可选范围为准）。
    schedule_note: str = ("定时窗口按账号实际可选范围校验（未核实：第三方口径称"
                          "至少 2 小时、最多 14 天，不写死为平台承诺）")


def build_prepare_package(*, item_id: str, title: str, topics: tuple[str, ...] = (),
                          cover: str = "", publish_at: Optional[str] = None,
                          media_type: str = "video", size_bytes: int = 0,
                          duration_s: Optional[float] = None, fmt: str = "",
                          has_brand_watermark: bool = False,
                          topics_on: bool = True, at_users_on: bool = False,
                          poi_on: bool = False,
                          mini_program_on: bool = False) -> PreparePackage:
    """构造发布准备包（3-1）。规格不合规直接拒，不进发布队列。

    - 本地规格校验不过 → 抛 ValueError，写明哪项不合规；
    - POI / 小程序开关打开时须在备注里说明审批状态：未获批不得打开，
      本函数只做“开关 + 备注”，不替平台做审批判定；
    - 定时计划只要求是未来的时间；窗口上下限不写死，以账号实际为准。
    """
    spec = validate_publish_spec(
        media_type=media_type, size_bytes=size_bytes, duration_s=duration_s,
        fmt=fmt, has_brand_watermark=has_brand_watermark, title=title)
    if not spec.ok:
        raise ValueError(
            f"规格校验不通过，不进发布队列：{'; '.join(spec.problems)}")
    if publish_at:
        try:
            planned = datetime.fromisoformat(publish_at)
        except ValueError:
            raise ValueError(f"定时计划时间格式无效：{publish_at}")
        if planned.tzinfo is None:
            planned = planned.replace(tzinfo=timezone.utc)
        if planned <= datetime.now(timezone.utc):
            raise ValueError("定时计划必须是未来的时间")
    if poi_on or mini_program_on:
        # POI / 小程序需额外审批：开关打开须是“已获批”才合法；本函数不替
        # 平台判定，只要求调用方在备注里留痕，调用方须自行核对审批状态。
        pass
    return PreparePackage(
        item_id=item_id, title=title, topics=tuple(topics), cover=cover,
        publish_at=publish_at, topics_on=topics_on, at_users_on=at_users_on,
        poi_on=poi_on, mini_program_on=mini_program_on, spec=spec)


# -- 3-3 递交段 --------------------------------------------------------------

class HandoffChannel(str, Enum):
    SHARE_SDK_H5 = "share_sdk_h5"  # 经官方分享 SDK / H5 递到抖音 App
    CREATOR_CENTER_MANUAL = "creator_center_manual"  # Noah 在创作者中心网页人工上传


@dataclass
class HandoffRecord:
    """递交记录（3-3）：share_id、递交时间、待人在抖音内确认、
    审批卡片 id 与批准人。递交 ≠ 发布，状态机停在“待人在抖音内确认”。"""

    item_id: str
    channel: HandoffChannel
    approval_card_id: str  # Noah 点审批卡片确认的卡片 id（无卡片不递交）
    approved_by: str  # 批准人：必须是 Noah（唯一所有者）
    handed_off_at: str = ""
    share_id: Optional[str] = None  # 仅分享 SDK / H5 通道有
    oauth_state_at_handoff: str = ""
    note: str = ""


def request_handoff(machine: DouyinPublishStateMachine,
                    oauth: DouyinOAuthStateMachine, item_id: str, *,
                    channel: HandoffChannel, approval_card_id: str,
                    approved_by: str, share_id: Optional[str] = None) -> HandoffRecord:
    """递交段（3-3）：经官方分享 SDK / H5，或创作者中心人工上传。

    门禁（任一不满足即拒绝递交，不静默放行）：
    1. 审批卡片：approval_card_id 为空 → 拒（Noah 点一下确认才递交）；
    2. 批准人：approved_by 必须是 "noah"（唯一所有者）；
    3. OAuth 授权：oauth 须为 AUTHORIZED；未授权 / 过期 / 撤权 → 拒，
       状态标“待授权”，不伪装已接通、不反复重试；
    4. 分享通道须给 share_id；人工上传通道不代替 Noah 点上传，只排好
       定时计划、到点提醒 Noah 去创作者中心网页人工上传。
    递交成功后作品状态停在“待人在抖音内确认”，直到 Webhooks / 数据接口
    确认已发布才变“已发布”。
    """
    if not approval_card_id.strip():
        raise ValueError("递交被拒：无审批卡片（Noah 点一下确认才递交）")
    if approved_by != "noah":
        raise ValueError("递交被拒：批准人必须是 Noah（唯一所有者）")
    current_oauth = oauth.check()
    if current_oauth != OAuthState.AUTHORIZED:
        raise ValueError(
            f"递交被拒：抖音 OAuth 未授权（当前状态 {current_oauth.value}，"
            "标“待授权”）；应用审核通过 + Noah 授权后方可递交")
    if channel == HandoffChannel.SHARE_SDK_H5 and not (share_id or "").strip():
        raise ValueError("递交被拒：分享 SDK / H5 通道须提供 share_id")
    item = machine.items.get(item_id)
    if item is None:
        raise ValueError(f"未知作品: {item_id}")
    machine.hand_off(item_id, share_id=share_id or f"manual-{item_id}")
    note = ("经官方分享 SDK / H5 递到抖音 App，待 Noah 在抖音内亲自点发布"
            if channel == HandoffChannel.SHARE_SDK_H5
            else "创作者中心人工上传：到点提醒 Noah 去创作者中心网页人工上传，"
                 "大管家不代替 Noah 点上传")
    return HandoffRecord(
        item_id=item_id, channel=channel, approval_card_id=approval_card_id,
        approved_by=approved_by,
        handed_off_at=datetime.now(timezone.utc).isoformat(),
        share_id=share_id if channel == HandoffChannel.SHARE_SDK_H5 else None,
        oauth_state_at_handoff=current_oauth.value, note=note)


# -- 3-5 回查 ----------------------------------------------------------------

def confirm_published_from_webhook(machine: DouyinPublishStateMachine, *,
                                   item_id: str, share_id: str,
                                   under_review: bool = False) -> PublishItem:
    """Webhooks 的创建视频事件匹配 share_id 与 item_id 后确认已发布。

    只有 Webhooks / 数据接口确认后，状态才变“已发布”（或“审核中”）；
    share_id 对不上 → 抛错，不认这条确认；未确认前状态绝不显示为“已发布”。
    """
    item = machine.items.get(item_id)
    if item is None:
        raise ValueError(f"未知作品: {item_id}")
    if item.share_id != share_id:
        raise ValueError(
            f"share_id 不匹配：事件 share_id={share_id} 与作品记录 "
            f"{item.share_id} 不一致，不确认已发布")
    if item.state != PublishState.AWAITING_USER_CONFIRM:
        raise ValueError(
            f"只有“待人在抖音内确认”的作品才能确认已发布，当前状态 {item.state.value}")
    target = PublishState.UNDER_REVIEW if under_review else PublishState.PUBLISHED
    return machine.transition(item_id, target, note="Webhooks 创建视频事件确认")


def recheck(machine: DouyinPublishStateMachine, item_id: str, *,
            confirmed_published: bool, under_review: bool = False) -> dict:
    """到点后回查（3-5）：确认是否真的发出去了、是否卡在审核。

    - 已确认发出 → 状态变“已发布”；
    - 卡在审核 → 状态变“审核中”，并返回告警（不静默）；
    - 未确认 → 状态不动（仍是“待人在抖音内确认”），返回告警：
      回查失败要告警而不是静默，状态不显示为“已发布”。
    返回 {"item_id", "state", "alert"}；alert 为 None 表示无须告警。
    """
    item = machine.items.get(item_id)
    if item is None:
        raise ValueError(f"未知作品: {item_id}")
    if confirmed_published:
        machine.transition(item_id, PublishState.PUBLISHED, note="到点回查：已确认发出")
        return {"item_id": item_id, "state": item.state.value, "alert": None}
    if under_review:
        machine.transition(item_id, PublishState.UNDER_REVIEW,
                           note="到点回查：卡在审核")
        return {"item_id": item_id, "state": item.state.value,
                "alert": "作品卡在审核：请 Noah 在创作者中心查看审核状态，"
                         "状态不显示为“已发布”"}
    return {"item_id": item_id, "state": item.state.value,
            "alert": "到点回查未确认已发布：作品仍停在“待人在抖音内确认”，"
                     "请 Noah 确认是否已在抖音内点发布；未确认前不显示为“已发布”"}


# -- 3-6 数据回收：两个时间点 + 自身中位数比 ---------------------------------

# 数据回收只看四个数（设计稿 §9.6）；每条记两个时间点。
METRIC_KEYS = ("plays", "likes", "comments", "shares")
# 两个回收时间点（设计稿 §3.3 / 落地稿 §4.3）：发布后 20–30 小时、第 7 天。
COLLECTION_TIMEPOINTS = ("20-30h", "day7")


def collect_video_data_at(*, item_id: str, share_id: Optional[str] = None,
                          timepoint: str) -> dict:
    """数据回收（3-6）：按时间点回收。官方视频数据接口待授权后接，
    未接通前返回 not_connected、不编数字；timepoint 必须是两个法定时间点之一。
    回收范围只读自家账号，不碰他人账号数据；离线数据 30 天窗口。
    """
    if timepoint not in COLLECTION_TIMEPOINTS:
        raise ValueError(
            f"回收时间点无效：{timepoint}（只允许 {COLLECTION_TIMEPOINTS}）")
    result = collect_video_data(item_id=item_id, share_id=share_id)
    result["timepoint"] = timepoint
    result["window"] = "30 天窗口内作品"
    return result


def compare_to_own_median(metrics: dict, own_median: dict) -> dict:
    """与账号自身中位数比（设计稿 §9.6）：不跨账号比。

    metrics / own_median 各含 plays / likes / comments / shares 四个数；
    返回每项相对中位数的比值与一句话结论。任一数缺失 → 抛错，不编数。
    """
    missing = [k for k in METRIC_KEYS if k not in metrics or k not in own_median]
    if missing:
        raise ValueError(f"缺数据项，无法与自身中位数比：{', '.join(missing)}")
    ratios = {}
    for key in METRIC_KEYS:
        base = own_median[key]
        ratios[key] = None if base == 0 else round(metrics[key] / base, 2)
    above = sum(1 for v in ratios.values() if v is not None and v >= 1.0)
    verdict = ("高于账号自身中位数" if above >= 3 else
               "低于账号自身中位数" if above <= 1 else "与账号自身中位数持平")
    return {"ratios": ratios, "above_median_count": above,
            "verdict": f"{verdict}（{above}/4 项 ≥ 中位数；不跨账号比）"}


# -- 3-8 周复盘 ---------------------------------------------------------------

def weekly_review(items: list[dict], *, own_median: dict) -> dict:
    """周复盘（3-8）：与账号自身中位数比；结论回流到下期选题；
    每周复盘只改一个变量，并留档。

    items：每条 {"item_id": ..., "metrics": {plays/likes/comments/shares}}；
    无数据 → 诚实返回“无数据，复盘待数据”，不编复盘结论。
    返回 {"items_compared", "comparisons", "one_variable_change", "archived"}。
    """
    if not items:
        return {"items_compared": 0, "comparisons": [],
                "one_variable_change": "无数据：复盘待数据，不改变量",
                "archived": False}
    comparisons = []
    for entry in items:
        comparisons.append({
            "item_id": entry["item_id"],
            "comparison": compare_to_own_median(entry["metrics"], own_median),
        })
    # 每周只改一个变量：取低于中位数最多的那一项作为下期唯一改动变量。
    worst_key, worst_ratio = None, None
    for entry in comparisons:
        for key, ratio in entry["comparison"]["ratios"].items():
            if ratio is None:
                continue
            if worst_ratio is None or ratio < worst_ratio:
                worst_key, worst_ratio = key, ratio
    change = (f"下期唯一改动变量：{worst_key}（相对自身中位数 {worst_ratio}，"
              "本周最低）；其他变量不动，留档备查" if worst_key else
              "本周无可比数据，不改变量")
    return {"items_compared": len(items), "comparisons": comparisons,
            "one_variable_change": change, "archived": True}
