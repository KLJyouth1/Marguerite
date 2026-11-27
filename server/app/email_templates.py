from __future__ import annotations

import html
import re

PLACEHOLDER = re.compile(r"\{([a-zA-Z_][a-zA-Z0-9_]*)\}")

# 默认模板；后台可在 mt_email_templates 覆盖主题与正文。
# 正文保持纯文本，作为 HTML 邮件的 fallback，也便于后台直接编辑。
TEMPLATES = {
    "registration_verification": (
        "Marguerite 注册验证",
        "你的注册验证码是：{code}\n验证码仅用于本次验证，请勿转发给他人。",
    ),
    "review_notification": (
        "Marguerite 审核通知",
        "你的申请审核结果：{status}\n{note}",
    ),
    "invite": (
        "Marguerite 邀请码",
        "你的一次性邀请码：{code}\n有效期至：{expires_at}\n请勿转发。",
    ),
    "marketing": (
        "Marguerite 产品动态",
        "{content}\n\n退订：{unsubscribe_url}",
    ),
}

# 每个模板允许的变量与正文必需变量；保存时强校验，避免线上渲染出字面量 {xxx}。
TEMPLATE_VARIABLES = {
    "registration_verification": {"required": {"code"}, "optional": set()},
    "review_notification": {"required": {"status"}, "optional": {"note"}},
    "invite": {"required": {"code", "expires_at"}, "optional": set()},
    "marketing": {"required": {"content", "unsubscribe_url"}, "optional": set()},
}

DEFAULTS = {
    "code": "未提供",
    "status": "未提供",
    "note": "",
    "expires_at": "未提供",
    "content": "Marguerite 产品动态",
    "unsubscribe_url": "",
}

_LINK_TEMPLATES = {
    "verify": (
        "Marguerite 邮箱验证",
        "请在 {expires_text}内完成邮箱验证。",
        "验证邮箱",
        "如果这不是你的操作，请忽略这封邮件。验证链接只能使用一次。",
    ),
    "reset": (
        "Marguerite 口令找回",
        "请在 {expires_text}内重置口令。",
        "重置口令",
        "如果这不是你的操作，请忽略这封邮件，你的口令不会改变。链接只能使用一次。",
    ),
}

_BRAND_INK = "#0B0E14"
_BRAND_BLUE = "#1A56DB"
_BRAND_BRIGHT = "#60A5FA"
_BRAND_MUTED = "#5F6B7A"


def variables_of(text: str) -> set[str]:
    return set(PLACEHOLDER.findall(text or ""))


def allowed_variables(kind: str) -> set[str]:
    spec = TEMPLATE_VARIABLES.get(kind)
    if spec is None:
        raise ValueError("未知邮件模板")
    return set(spec["required"]) | set(spec["optional"])


def validate_template(kind: str, subject: str, body: str) -> None:
    """保存前校验变量：未知变量拒绝，正文缺少必需变量拒绝。"""
    if kind not in TEMPLATES:
        raise ValueError("未知邮件模板")
    allowed = allowed_variables(kind)
    for field, value in (("主题", subject), ("正文", body)):
        unknown = variables_of(value) - allowed
        if unknown:
            raise ValueError(f"{field}包含未知变量：{', '.join(sorted(unknown))}")
    missing = set(TEMPLATE_VARIABLES[kind]["required"]) - variables_of(body)
    if missing:
        raise ValueError(f"正文缺少必需变量：{', '.join(sorted(missing))}")


def load_overrides(connection) -> dict[str, tuple[str, str]]:
    try:
        rows = connection.execute("SELECT kind, subject, body FROM mt_email_templates").fetchall()
    except Exception:  # 老库尚未迁移时退回默认模板，不影响发送记录
        return {}
    overrides: dict[str, tuple[str, str]] = {}
    for row in rows:
        try:
            kind, subject, body = row["kind"], row["subject"], row["body"]
        except (TypeError, IndexError):
            kind, subject, body = row[0], row[1], row[2]
        overrides[str(kind)] = (str(subject), str(body))
    return overrides


def _plain_paragraphs(text: str) -> list[str]:
    return [line.strip() for line in (text or "").splitlines() if line.strip()]


def _render_body_html(text: str) -> str:
    """把后台纯文本正文渲染为安全的段落；URL 自动成为可点击链接。"""
    blocks: list[str] = []
    for line in _plain_paragraphs(text):
        safe = html.escape(line)
        safe = re.sub(
            r"(https?://[^\s<]+)",
            lambda match: f'<a href="{match.group(1)}" style="color:{_BRAND_BLUE};text-decoration:underline;">{match.group(1)}</a>',
            safe,
        )
        blocks.append(
            f'<p style="margin:0 0 14px;font-size:15px;line-height:1.75;color:{_BRAND_INK};">{safe}</p>'
        )
    return "".join(blocks) or f'<p style="margin:0;font-size:15px;color:{_BRAND_INK};">&nbsp;</p>'


def _shell(*, subject: str, body_html: str, preheader: str = "", footer_note: str = "") -> str:
    """品牌 HTML 邮件外壳。内联样式，兼容主流邮箱；不依赖远程图片。"""
    safe_subject = html.escape(subject)
    safe_preheader = html.escape(preheader or subject)
    safe_footer = html.escape(footer_note or "你收到这封邮件，是因为你的邮箱已用于 Marguerite 账户操作。")
    return f"""<!doctype html>
<html lang="zh-CN">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<meta name="color-scheme" content="light only">
<title>{safe_subject}</title>
</head>
<body style="margin:0;padding:0;background:#F3F6FB;-webkit-text-size-adjust:100%;">
<div style="display:none;max-height:0;overflow:hidden;opacity:0;color:transparent;">{safe_preheader}</div>
<table role="presentation" width="100%" cellpadding="0" cellspacing="0" border="0" style="background:#F3F6FB;padding:28px 12px;">
  <tr><td align="center">
    <table role="presentation" width="100%" cellpadding="0" cellspacing="0" border="0" style="max-width:600px;background:#FFFFFF;border:1px solid #E3E9F2;border-radius:16px;overflow:hidden;font-family:-apple-system,BlinkMacSystemFont,'Segoe UI','PingFang SC','Microsoft YaHei',sans-serif;">
      <tr>
        <td style="background:{_BRAND_INK};padding:22px 28px;">
          <table role="presentation" cellpadding="0" cellspacing="0" border="0"><tr>
            <td style="width:34px;height:34px;border-radius:10px;background:{_BRAND_BLUE};text-align:center;vertical-align:middle;color:#FFFFFF;font-size:18px;font-weight:700;font-family:Georgia,serif;">M</td>
            <td style="padding-left:12px;color:#FFFFFF;font-size:17px;font-weight:600;letter-spacing:.01em;">Marguerite</td>
          </tr></table>
        </td>
      </tr>
      <tr><td style="padding:30px 28px 8px;">
        <div style="font-size:11px;letter-spacing:.12em;text-transform:uppercase;color:{_BRAND_BLUE};font-weight:700;margin-bottom:10px;">MARGUERITE ACCOUNT</div>
        <h1 style="margin:0 0 20px;font-size:22px;line-height:1.35;color:{_BRAND_INK};font-weight:650;">{safe_subject}</h1>
        {body_html}
      </td></tr>
      <tr><td style="padding:8px 28px 26px;">
        <div style="border-top:1px solid #E8EDF5;padding-top:18px;font-size:12px;line-height:1.7;color:{_BRAND_MUTED};">
          {safe_footer}<br>
          Marguerite · 本地优先的桌面 AI Agent 工作台
        </div>
      </td></tr>
    </table>
    <div style="max-width:600px;margin:14px auto 0;font-size:11px;line-height:1.6;color:#8B97A8;text-align:center;">
      此邮件由系统自动发送，请勿直接回复。
    </div>
  </td></tr>
</table>
</body>
</html>"""


def render_email(kind: str, recipient: str, data: dict, overrides: dict | None = None) -> dict[str, str]:
    if kind not in TEMPLATES:
        raise ValueError("未知邮件模板")
    subject, template = (overrides or {}).get(kind) or TEMPLATES[kind]
    values = dict(DEFAULTS)
    values.update({key: str(value) for key, value in data.items()})
    if kind == "marketing" and not values["unsubscribe_url"]:
        raise ValueError("营销邮件必须含退订链接")
    body = template.format(**values)
    return {
        "subject": subject,
        "body": body,
        "html": _shell(subject=subject, body_html=_render_body_html(body)),
        "recipient": recipient,
        "kind": kind,
    }


def render_link_email(*, purpose: str, recipient: str, url: str, expires_minutes: int,
                      base_url: str = "") -> dict[str, str]:
    """验证邮箱 / 找回口令的一次性链接邮件（品牌 HTML + 纯文本回退）。"""
    if purpose not in _LINK_TEMPLATES:
        raise ValueError("未知链接邮件类型")
    subject, lead, action, note = _LINK_TEMPLATES[purpose]
    safe_url = html.escape(url, quote=True)
    if expires_minutes >= 120 and expires_minutes % 60 == 0:
        expires_text = f"{expires_minutes // 60} 小时"
    else:
        expires_text = f"{expires_minutes} 分钟"
    lead_text = lead.format(expires_text=expires_text)
    text = f"{lead_text}\n\n{action}：{url}\n\n{note}\n"
    button = f"""
<table role="presentation" cellpadding="0" cellspacing="0" border="0" style="margin:4px 0 22px;">
  <tr><td style="border-radius:10px;background:{_BRAND_BLUE};">
    <a href="{safe_url}" style="display:inline-block;padding:13px 24px;font-size:15px;font-weight:600;color:#FFFFFF;text-decoration:none;border-radius:10px;">{html.escape(action)}</a>
  </td></tr>
</table>
<p style="margin:0 0 16px;font-size:13px;line-height:1.7;color:{_BRAND_MUTED};">按钮无法打开时，请复制以下链接到浏览器：<br>
<a href="{safe_url}" style="color:{_BRAND_BLUE};word-break:break-all;text-decoration:underline;">{safe_url}</a></p>
<p style="margin:0;font-size:13px;line-height:1.7;color:{_BRAND_MUTED};">{html.escape(note)}</p>
"""
    body_html = (
        f'<p style="margin:0 0 8px;font-size:15px;line-height:1.75;color:{_BRAND_INK};">{html.escape(lead_text)}</p>'
        f'<p style="margin:0 0 18px;font-size:13px;line-height:1.7;color:{_BRAND_MUTED};">为保护账户安全，链接只能使用一次，过期后请重新发起。</p>'
        f"{button}"
    )
    return {
        "subject": subject,
        "body": text,
        "html": _shell(subject=subject, body_html=body_html, preheader=lead_text),
        "recipient": recipient,
        "kind": f"link_{purpose}",
    }