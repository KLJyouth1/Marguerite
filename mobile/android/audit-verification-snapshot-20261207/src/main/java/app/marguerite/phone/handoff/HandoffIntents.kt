package app.marguerite.phone.handoff

import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.net.Uri
import androidx.core.content.FileProvider
import app.marguerite.phone.PermProbe
import java.io.File

/**
 * 微信 / 企业微信 / 短信 / 电话的唯一系统出口。
 *
 * 纪律：这些 Intent 只负责把内容交到系统选择器或对应 App，之后由用户亲自确认。
 * 没有任何发送成功回调，因此界面只能停在「已打开交接入口，等待你确认」。
 */
object HandoffIntents {
    const val WECHAT_PACKAGE = "com.tencent.mm"
    const val WORK_WECHAT_PACKAGE = "com.tencent.wework"

    /** 文本分享：不指定微信包名，系统选择器里可由用户选微信、企业微信或其他 App。 */
    fun textSend(text: String): Intent {
        require(text.isNotBlank()) { "交接文本不能为空" }
        requireFinancialContentAllowed(text)
        return Intent(Intent.ACTION_SEND)
            .setType("text/plain")
            .putExtra(Intent.EXTRA_TEXT, text)
            .putExtra(Intent.EXTRA_TITLE, "Marguerite 交接卡")
    }

    /** 图片分享的纯 Uri 版本，便于 JVM 单测核对 action/type/权限，不触碰文件系统。 */
    fun imageSend(uri: Uri, caption: String = ""): Intent {
        requireFinancialContentAllowed(caption)
        return Intent(Intent.ACTION_SEND)
            .setType("image/*")
            .putExtra(Intent.EXTRA_STREAM, uri)
            .apply {
                if (caption.isNotBlank()) putExtra(Intent.EXTRA_TEXT, caption)
                addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
            }
    }

    /**
     * 复用 Manifest 现有 FileProvider 与 PermProbe 的真实 authority。
     * 只接受已经由 file_paths.xml 暴露的目录；越界路径由 FileProvider 直接拒绝。
     */
    fun imageSend(context: Context, path: String, caption: String = ""): Intent {
        val file = File(path)
        require(file.isFile) { "待分享图片不存在" }
        val authority = PermProbe.fileProviderAuthority(context)
            ?: throw IllegalStateException("FileProvider 未在 Manifest 声明，不能分享图片")
        val uri = FileProvider.getUriForFile(context, authority, file)
        return imageSend(uri, caption)
    }

    fun chooser(sendIntent: Intent, title: String = "选择微信、企业微信或其他应用"): Intent {
        return Intent.createChooser(sendIntent, title)
            .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
    }

    /** 短信只打开编写界面；ACTION_SENDTO + smsto: 不需要 SEND_SMS 权限，也不会自动发送。 */
    fun sms(number: String, body: String): Intent {
        val safeNumber = checkedPhoneNumber(number)
        requireFinancialContentAllowed(body)
        return Intent(Intent.ACTION_SENDTO, Uri.fromParts("smsto", safeNumber, null))
            .putExtra("sms_body", body)
    }

    /** 打电话只到拨号盘；绝不使用 ACTION_CALL，也不申请 CALL_PHONE。 */
    fun dial(number: String): Intent {
        val safeNumber = checkedPhoneNumber(number)
        return Intent(Intent.ACTION_DIAL, Uri.fromParts("tel", safeNumber, null))
    }

    /** 所有携带文本的外发工厂共用同一道资金闸，防止调用方绕过卡片直接构造 Intent。 */
    fun requireFinancialContentAllowed(text: String) {
        val kind = FinanceGuard.blockedKind(text) ?: return
        throw IllegalArgumentException(FinanceGuard.blockMessage(kind))
    }

    /** 拒绝控制字符、分号、USSD 等额外拨号串，避免一段文本把附加动作带进拨号器。 */
    fun checkedPhoneNumber(raw: String): String {
        val number = raw.trim()
        require(number.isNotEmpty()) { "电话号码不能为空" }
        require(number.count { it.isDigit() } >= 3) { "电话号码至少需要 3 位数字" }
        require(number.all { it.isDigit() || it in "+- ()" }) { "电话号码含不支持的字符" }
        return number
    }

    fun launch(context: Context, intent: Intent): LaunchResult {
        return try {
            if (context !is Activity) intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            context.startActivity(intent)
            // startActivity 返回只代表系统接受了跳转，不代表用户已发送 / 已拨打。
            LaunchResult.OPENED
        } catch (_: ActivityNotFoundException) {
            LaunchResult.NO_HANDLER
        } catch (_: SecurityException) {
            LaunchResult.DENIED
        } catch (_: Exception) {
            LaunchResult.FAILED
        }
    }
}

enum class LaunchResult { OPENED, NO_HANDLER, DENIED, FAILED }

fun LaunchResult.userMessage(): String = when (this) {
    LaunchResult.OPENED -> "已打开交接入口，等待你确认；Marguerite 不会替你发送。"
    LaunchResult.NO_HANDLER -> "没有找到可处理此操作的应用，未完成交接。"
    LaunchResult.DENIED -> "系统拒绝了这次跳转，未完成交接；请检查应用权限或改用复制。"
    LaunchResult.FAILED -> "交接入口打开失败，未完成交接；请改用复制后手动粘贴。"
}
