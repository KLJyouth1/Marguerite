# 云端订阅上线部署清单（微信支付 v3 Native）

> 目标：把 server/ 部署到一台有公网 HTTPS 的机器后，官网 `pro.html` 的「立即订阅」能真实收款、回调发放权益、后台能退款。
> 代码路径：`server/app/multitenant/wechat_pay.py`（渠道）、`payments.py`（状态机）、`api.py`（下单/回调/二维码）。

## 1. 必需环境变量

| 变量 | 说明 |
|---|---|
| `MARGUERITE_ENV` | 生产必须设为 `production`；否则沙箱渠道仍可用 |
| `SITE_BASE_URL` | 公网地址，如 `https://your-domain.com`（回调地址由它拼接） |
| `DATABASE_URL` | 例如 `sqlite:////var/lib/marguerite/site.db` |
| `SESSION_SECRET` | 会话签名密钥，部署前生成新值 |
| `WECHAT_MCHID` | 微信支付商户号 |
| `WECHAT_APPID` | 已绑定该商户号的 AppID |
| `WECHAT_APIV3_KEY` | APIv3 密钥，**必须 32 字节** |
| `WECHAT_CERT_PATH` | 商户 API 私钥 `apiclient_key.pem` 的绝对路径 |
| `WECHAT_CERT_SERIAL` | 商户证书序列号 |
| `WECHAT_NOTIFY_URL` | `https://your-domain.com/api/v1/payments/wechat/callback` |
| `WECHAT_PLATFORM_CERT_PATH` | 微信支付平台证书（PEM）。缺省时仍用 AEAD 解密校验，但会记录告警 |

缺任一微信变量时：`/api/store/catalog` 的 `payments.wechat = false`，下单会返回 `PAYMENT_NOT_CONFIGURED`，不会产生假订单。

## 2. 依赖与启动

```bash
cd server
python -m pip install -r requirements.txt   # 含 segno（支付二维码 SVG）
python -m uvicorn app.main:app --host 127.0.0.1 --port 8790
```

前置：反向代理必须把 `/api/v1/payments/wechat/callback` 原样透传（不要改 body、不要加认证），并把 `X-Forwarded-Proto` 设为 `https`。

## 3. 回调地址登记

微信商户平台 → 产品中心 → 开发配置 → 支付回调，填写与 `WECHAT_NOTIFY_URL` 完全一致的地址。回调处理：

1. 验签（配置平台证书时）→ 2. AEAD 解密 → 3. 金额/币种/单号比对 → 4. 幂等落 `mt_payment_events` → 5. 发放 `mt_entitlements` 与额度。

重复投递返回 `SUCCESS` 且不重复发放；金额不符返回 409（微信会重试，日志里可查 `PAYMENT_AMOUNT_MISMATCH`）。

## 4. 上线自检（逐条做，不要跳）

```bash
# 1) 目录暴露渠道
curl -s https://your-domain.com/api/store/catalog | python -c "import json,sys;print(json.load(sys.stdin)['payments'])"
# 期望 {"methods":["wechat"],"wechat":true,"sandbox":false}

# 2) 真实小额下单（测试账号）
#    官网 pro.html → 立即订阅 → 扫码支付 0.01 元（临时把价格改 1 分）
# 3) 支付后检查
#    账户中心订单状态 = paid；组织权益出现 active；额度余额增加
# 4) 后台退款
curl -X POST https://your-domain.com/api/admin/billing/orders/<order_id>/refund -H "Authorization: Bearer <ADMIN_TOKEN>"
#    期望 status=refunded，权益 revoked，额度回收
# 5) 回调重放
#    用同一 event id 重发，期望 200 且不产生第二条权益
```

## 5. 已知边界

- 只实现 Native（扫码）；JSAPI/H5 需要 openid 换 code，未接入。
- 退款走全额退款；部分退款仍只支持余额渠道。
- 发票与兑换核销仍是人工流程，页面已按「联系运营」表述。
- `segno` 未安装时 `/api/v1/payments/qr` 返回 503，前端会降级为「在微信中打开支付链接」。
