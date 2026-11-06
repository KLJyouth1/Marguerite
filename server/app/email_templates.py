from __future__ import annotations

TEMPLATES = {
    "registration_verification": ("Marguerite 注册验证", "你的注册验证码是：{code}\n验证码仅用于本次验证。"),
    "review_notification": ("Marguerite 审核通知", "你的申请审核结果：{status}\n{note}"),
    "invite": ("Marguerite 邀请码", "你的一次性邀请码：{code}\n有效期至：{expires_at}\n请勿转发。"),
    "marketing": ("Marguerite 产品动态", "{content}\n\n退订：{unsubscribe_url}"),
}


def render_email(kind: str, recipient: str, data: dict) -> dict[str, str]:
    if kind not in TEMPLATES:
        raise ValueError("未知邮件模板")
    subject, template = TEMPLATES[kind]
    defaults = {
        "code": "未提供",
        "status": "未提供",
        "note": "",
        "expires_at": "未提供",
        "content": "Marguerite 产品动态",
        "unsubscribe_url": "",
    }
    values = dict(defaults)
    values.update({key: str(value) for key, value in data.items()})
    if kind == "marketing" and not values["unsubscribe_url"]:
        raise ValueError("营销邮件必须含退订链接")
    return {"subject": subject, "body": template.format(**values), "recipient": recipient}
