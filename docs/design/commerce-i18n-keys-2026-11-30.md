# `LicenseStatus.vue` 的 i18n 键（已随本批补进六个 locale 文件）

> 组件：`webui/src/components/marguerite/LicenseStatus.vue`（新增，2026-11-30）。
> 状态：**本批已把下表补进 `webui/src/locales/{en,zh-Hans,ja,fr,de,es}.json`
> 的 `license.status` 对象**（注意：真实目录是 `webui/src/locales/`，初稿里写
> 的 `webui/src/i18n/locales/` 是笔误）。组件用 `useI18n()` 读
> `license.status.*`；测试用自带的最小 messages 挂载，不依赖仓库 locale。
> （`fallbackLocale: 'en'`，缺键回退英文，不会崩，但会显示英文。）

## 1. 键表（zh-Hans / en 为定稿；ja / fr / de / es 为初译，推送前请复核）

| 键 | zh-Hans | en | ja（初译） | fr（初译） | de（初译） | es（初译） |
|---|---|---|---|---|---|---|
| `license.status.title` | 许可状态 | License status | ライセンス状態 | État de la licence | Lizenzstatus | Estado de la licencia |
| `license.status.loading` | 正在读取许可状态… | Loading license status… | ライセンス状態を読み込み中… | Chargement de l’état de la licence… | Lizenzstatus wird geladen… | Cargando el estado de la licencia… |
| `license.status.notLoaded` | 未读取到许可。 | No license was read. | ライセンスが読み取れませんでした。 | Aucune licence lue. | Keine Lizenz gelesen. | No se leyó ninguna licencia. |
| `license.status.notReturned` | 未返回 | Not returned | 未返却 | Non renvoyé | Nicht zurückgegeben | No devuelto |
| `license.status.tier` | 档位 | Tier | プラン | Offre | Tarif | Plan |
| `license.status.status` | 状态 | Status | 状態 | État | Status | Estado |
| `license.status.expiresAt` | 到期时间 | Expires | 有効期限 | Expiration | Ablaufdatum | Vencimiento |
| `license.status.seats` | 席位 | Seats | シート | Sièges | Plätze | Puestos |
| `license.status.source` | 数据来源 | Source | データソース | Source | Quelle | Fuente |
| `license.status.hint` | 许可状态只来自传入的数据；未读取到的不代表没有。 | License status only reflects the data passed in; not read does not mean absent. | ライセンス状態は渡されたデータのみを示します。読み取れていないことは、存在しないことではありません。 | L’état de la licence reflète uniquement les données transmises ; non lu ne veut pas dire absent. | Der Lizenzstatus spiegelt nur die übergebenen Daten wider; nicht gelesen heißt nicht, dass keine vorhanden ist. | El estado de la licencia solo refleja los datos proporcionados; no leído no significa ausente. |
| `license.status.active` | 正常 | Active | 有効 | Active | Aktiv | Activa |
| `license.status.trial` | 试用中 | Trial | 試用中 | Essai | Testphase | Prueba |
| `license.status.expired` | 已过期 | Expired | 期限切れ | Expirée | Abgelaufen | Caducada |
| `license.status.revoked` | 已吊销 | Revoked | 取り消し済み | Révoquée | Widerrufen | Revocada |
| `license.status.suspended` | 已暂停 | Suspended | 一時停止中 | Suspendue | Pausiert | Suspendida |
| `license.status.unknown` | 未知状态 | Unknown status | 不明な状態 | État inconnu | Unbekannter Status | Estado desconocido |
| `license.status.errorUnauthenticated` | 未登录：请先登录后再查看许可。 | Not signed in: sign in to view your license. | 未ログイン：ライセンスを確認するにはログインしてください。 | Non connecté : connectez-vous pour voir votre licence. | Nicht angemeldet: Bitte melden Sie sich an, um Ihre Lizenz zu sehen. | No has iniciado sesión: inicia sesión para ver tu licencia. |
| `license.status.errorUnavailable` | 许可接口不可用，暂无法显示。 | License service unavailable. | ライセンスサービスを利用できません。 | Service de licence indisponible. | Lizenzdienst nicht verfügbar. | Servicio de licencias no disponible. |

## 2. 补键时的注意事项

1. 只加 `license.status` 这一个对象，不动已有键；`mcp.page.*` 与
   `mcp.catalog.*` 的缺键（GAP-AUDIT A2）是另一回事，不要混在这批改动里。
2. ja / fr / de / es 四个文件的 `catalogTitle` 已有另一重含义（provider
   目录的“追加提供商”），补键时不要误改（见 GAP-AUDIT A2）。
3. 补完后在完整检出上跑 `npm run typecheck` 与
   `npm run test:unit -- src/components/marguerite/LicenseStatus.test.ts`
   （测试本身带最小 messages，不依赖仓库 locale；typecheck 是防手误）。
