package app.marguerite.phone.ui

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp

data class PrivacyFact(val id: String, val title: String, val body: String)

/**
 * 隐私说明的唯一真源。逐项对照 AndroidManifest 的真实声明与真实读写/上传代码写出；
 * 核对不了的写「未核实」，不写结论。
 *
 * [violations] 是这份文案自己的诚实性自检：出现与 relay 上传事实矛盾的绝对断言、
 * 缺少必需披露、或者「不上传」没带范围限定，都会判红。单测钉住它。
 */
object PrivacyStatement {
    val FACTS: List<PrivacyFact> = listOf(
        PrivacyFact(
            "chat_upload",
            "对话内容会离开这台手机",
            "选择「官网模型」时，APP 把本轮输入与会话历史（最多 20 条用户/助手文本）POST 到官网 " +
                "/api/v1/relay/chat/completions，请求体里的 messages 就是这些对话内容，会上传到服务端。" +
                "选择「自定义模型」时，同样的内容连同你保存的 API Key 发往你自己填的第三方端点。" +
                "选择「桌面模型」时，本轮消息经 /ws 的 chat.send 发到桌面网关。只有「本机规则」模式不发起网络请求。",
        ),
        PrivacyFact(
            "chat_attachment",
            "会话附件：图片、拍照与文件",
            "会话输入区可以从相册选图、用系统相机拍照、选任意文件；附件在发送前可见、可移除。" +
                "附件本体（图片与文件字节）只以本机 content:// URI 存在这台手机上，附件不上传字节；" +
                "发送带附件的消息时，随对话一起发出去的只有一行附件说明（附件数量与类型，不含 URI、文件名与字节），" +
                "这段文字和你的输入一样会 POST 到官网 relay、发往自定义端点或经 /ws 发到桌面网关；" +
                "只有「本机规则」模式不发网络请求。" +
                "票据图片点「识别成存单」时，OCR 在本机完成，存单与明细写入本机 SQLite，附件只保存本机 URI。",
        ),
        PrivacyFact(
            "voice_input",
            "语音输入：录音权限与系统识别服务",
            "只有点会话输入区的麦克风时才申请 RECORD_AUDIO；被拒绝时界面如实显示「未授权」并给再次申请入口，" +
                "其余功能照常可用。识别由系统的 SpeechRecognizer 交给本机的语音识别服务完成，APP 自身不保存音频，" +
                "转写出的文字直接写进输入框。音频是否离开这台手机由该识别服务决定" +
                "（多数厂商实现会把音频送到它自己的服务器），APP 没有核验这一点，因此不写结论。",
        ),
        PrivacyFact(
            "account",
            "账号、权益与用量",
            "应用内登录把邮箱、密码与设备名 POST 到 /api/v1/auth/mobile/login，之后刷新用 /api/v1/auth/mobile/refresh、" +
                "退出用 /api/v1/auth/mobile/logout；权益读 /api/license/mobile/entitlement，模型目录读 " +
                "/api/license/mobile/models/catalog，用量读 /api/v1/account/usage 与 /api/v1/account/usage/summary，" +
                "relay 状态读 /api/v1/relay/status。",
        ),
        PrivacyFact(
            "desktop",
            "桌面配对与常驻链路",
            "六位配对码与设备令牌发往你填的桌面网关：/api/phone/redeem、/api/phone/progress、/api/phone/revoke。" +
                "打开「常驻链路」后，前台服务按 45 秒基准间隔（失败退避到 300 秒）重复读取进度。",
        ),
        PrivacyFact(
            "mcp_diag",
            "官方 MCP 诊断",
            "你输入的 MCP Key 作为 Bearer 发到配置的 endpoint，只发 initialize 与 tools/list，不调用任何工具；" +
                "Key 不写入 SharedPreferences。",
        ),
        PrivacyFact(
            "local_reads",
            "授权后在 APP 内读取的系统数据",
            "通讯录（姓名、号码）、日历（标题、起止、地点）、短信（地址、正文、时间）、相册与截图（URI、时间、文件名）、" +
                "位置（经纬度）、各应用前台使用时长、已安装应用列表（包名、名称、图标、是否可启动）——" +
                "这些读取结果在代码里没有被写进任何网络请求体，只在 APP 内展示；" +
                "如果你自己把其中内容粘贴进对话或交接卡，那条内容就会随对话或系统分享发出去。",
        ),
        PrivacyFact(
            "app_enumeration",
            "应用列表确实被枚举",
            "清单声明了 QUERY_ALL_PACKAGES，授权中心「连接应用」页会枚举本机已安装应用（含不可启动项），这是真实读取。" +
                "拿不到该声明时只能看到可启动项，页面会如实标注。",
        ),
        PrivacyFact(
            "receipts_local",
            "存单与导入文件留在应用私有目录",
            "截图与照片的 OCR 在本机完成（随包下发的离线模型），存单正文与明细写入本机 SQLite，附件只保存本机 content:// URI，" +
                "导入的成果文件放在 files/artifacts。存单库代码不引用任何网络类型。这两类数据不上传。",
        ),
        PrivacyFact(
            "handoff",
            "交接卡由你亲手发出",
            "文本与图片走系统分享器，短信只打开编写页，拨号只打开拨号盘；APP 不自动发送，也没有发送成功回执。",
        ),
        PrivacyFact(
            "overlay_projection",
            "悬浮窗与投屏抓帧",
            "视频调研用 SYSTEM_ALERT_WINDOW 显示悬浮球，并用 MediaProjection 前台服务（FOREGROUND_SERVICE_MEDIA_PROJECTION）" +
                "在你每次授权后抓帧；抓到的帧在本机 OCR 后落存单，识别到密码、验证码、银行卡/支付账号、身份证、手机号或卡片安全码时在保存前阻断。",
        ),
        PrivacyFact(
            "declared_unused",
            "声明了但当前没有读取调用的权限",
            "WRITE_CALENDAR（清单声明，代码 0 处调用）、READ_MEDIA_VIDEO 与 READ_MEDIA_AUDIO（只有声明与状态判定）、" +
                "ACCESS_BACKGROUND_LOCATION（只有声明与状态判定；位置读取是前台单次，15 秒后摘掉监听）。" +
                "以上按本次代码检索结论写出，未在真机逐项复核。",
        ),
        PrivacyFact(
            "not_declared",
            "清单里没有声明的能力",
            "没有 CAMERA（拍照走系统相机 Intent 加 FileProvider，不需要 CAMERA 权限）、" +
                "没有 SEND_SMS、没有 CALL_PHONE；应用声明 android:allowBackup=\"false\"。",
        ),
        PrivacyFact(
            "unverified",
            "未核实的部分",
            "未核实：① 官网服务端如何存储与保留已上传的对话内容、保留多久；" +
                "② 第三方依赖（ML Kit 离线文字识别、Compose 与 AndroidX 等）自身是否有联网或统计行为；" +
                "③ 系统输入法与厂商 ROM 的行为。客户端无法从代码里回答这三项，因此不写结论。",
        ),
        PrivacyFact(
            "permission_list",
            "清单声明的全部权限",
            "INTERNET、ACCESS_NETWORK_STATE、POST_NOTIFICATIONS、READ_CALENDAR、WRITE_CALENDAR、READ_CONTACTS、READ_SMS、" +
                "READ_MEDIA_IMAGES、READ_MEDIA_VIDEO、READ_MEDIA_AUDIO、READ_MEDIA_VISUAL_USER_SELECTED、READ_EXTERNAL_STORAGE、" +
                "ACCESS_FINE_LOCATION、ACCESS_COARSE_LOCATION、ACCESS_BACKGROUND_LOCATION、SCHEDULE_EXACT_ALARM、USE_EXACT_ALARM、" +
                "RECEIVE_BOOT_COMPLETED、PACKAGE_USAGE_STATS、QUERY_ALL_PACKAGES、FOREGROUND_SERVICE、FOREGROUND_SERVICE_DATA_SYNC、" +
                "REQUEST_IGNORE_BATTERY_OPTIMIZATIONS、SYSTEM_ALERT_WINDOW、FOREGROUND_SERVICE_MEDIA_PROJECTION、RECORD_AUDIO。",
        ),
    )

    private val REQUIRED = listOf(
        "/api/v1/relay/chat/completions", "上传", "QUERY_ALL_PACKAGES", "枚举",
        "READ_SMS", "READ_CONTACTS", "READ_CALENDAR", "位置", "使用时长", "未核实",
        // 会话输入区新增的语音与附件：漏写任一条披露都判红（2026-12-13）。
        "附件不上传字节", "语音识别服务", "RECORD_AUDIO",
    )

    private val BANNED = listOf(
        "不上传任何", "不收集任何", "不会上传任何", "永不上传", "绝不", "零上传",
        "所有数据都", "全部数据都", "任何数据都不", "完全不联网", "本应用不联网", "从不联网",
    )

    private val SCOPED_NO_UPLOAD = listOf("存单", "OCR", "附件", "导入", "私有目录", "本机 SQLite")

    fun text(facts: List<PrivacyFact> = FACTS): String =
        facts.joinToString("\n\n") { "${it.title}\n${it.body}" }

    /** 空列表 = 这份说明没有违反诚实性判据。 */
    fun violations(facts: List<PrivacyFact> = FACTS): List<String> {
        val full = text(facts)
        val out = ArrayList<String>()
        REQUIRED.forEach { if (!full.contains(it)) out += "缺少必需披露：$it" }
        BANNED.forEach { if (full.contains(it)) out += "含与事实矛盾的绝对断言：$it" }
        facts.forEach { fact ->
            if (fact.body.contains("不上传") && SCOPED_NO_UPLOAD.none { fact.body.contains(it) }) {
                out += "「不上传」缺少范围限定：${fact.id}"
            }
        }
        return out
    }
}

@Composable
fun PrivacyFactsList(modifier: Modifier = Modifier) {
    val mq = LocalMq.current
    Column(modifier.verticalScroll(rememberScrollState())) {
        Text(
            "下面逐项写的是清单声明了什么、代码实际读什么、什么会发出去。核对不了的写「未核实」。",
            style = MaterialTheme.typography.bodySmall, color = mq.textSoft,
        )
        Spacer(Modifier.height(SpaceSmPlus))
        PrivacyStatement.FACTS.forEach { fact ->
            Text(fact.title, style = MaterialTheme.typography.titleSmall, color = mq.text)
            Spacer(Modifier.height(SpaceXs))
            Text(fact.body, style = MaterialTheme.typography.bodySmall, color = mq.textSoft)
            Spacer(Modifier.height(SpaceMd))
        }
    }
}

/** 隐私说明做成对话框，不新增路由或页面。 */
@Composable
fun PrivacyDialog(onDismiss: () -> Unit) {
    val mq = LocalMq.current
    AlertDialog(
        onDismissRequest = onDismiss,
        containerColor = mq.surface,
        titleContentColor = mq.text,
        title = { Text("隐私说明") },
        text = { PrivacyFactsList() },
        confirmButton = { TextButton(onClick = onDismiss) { Text("知道了", color = mq.accent) } },
    )
}
