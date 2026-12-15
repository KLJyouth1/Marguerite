package app.marguerite.phone.ui

import app.marguerite.phone.ContractError
import app.marguerite.phone.ErrorContract
import app.marguerite.phone.ErrorGuidance
import app.marguerite.phone.JVal
import app.marguerite.phone.RpcResult
import app.marguerite.phone.chatFailureView
import app.marguerite.phone.ChatFailureKind
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

/**
 * guidance → 动作入口的映射取证（纯 JVM，不起 Robolectric）。
 *
 * 钉的五件事：
 *  1. 每个 guidance 都有**自己**的动作入口，且逐条如实（不夸大手机端能力）；
 *  2. 没有任何 guidance 允许自动重发或自动清设备凭据；只有凭据失效才要求重新配对；
 *  3. 能力面四态仍两两可区分，且只有凭据失效那一条要求重新配对；
 *  4. 资源面方法仍然坍缩成同一个入口（不泄露存在性）；
 *  5. UI 文案改了也不改变计划（文案与契约解耦），界面接线读的是这唯一映射；
 *  6. 供应商错误的「下一步」文案与来源无关：不许说「网关」，也不许暗示设备配对。
 */
class ErrorGuidanceActionsTest {

    private fun planFor(guidance: ErrorGuidance) = ErrorGuidanceActions.planFor(guidance)

    private fun gatewayPlan(code: String) = ErrorGuidanceActions.planForGatewayCode(code)

    // ---------- 1. 每个 guidance 一条用例：它驱动了哪个入口、是否如实 ----------

    private val entryTable = listOf(
        ErrorGuidance.REPAIR_PAIRING to ErrorActionEntry.OPEN_PAIRING,
        ErrorGuidance.FIX_GATEWAY_ADDRESS to ErrorActionEntry.OPEN_GATEWAY_ADDRESS,
        ErrorGuidance.WAIT_AND_RETRY to ErrorActionEntry.RETRY_LATER,
        ErrorGuidance.VERIFY_BEFORE_RESEND to ErrorActionEntry.VERIFY_THEN_RESEND,
        ErrorGuidance.UPGRADE_DEVICE_SCOPE to ErrorActionEntry.EXPLAIN_DESKTOP_SCOPE,
        ErrorGuidance.OPERATE_ON_DESKTOP to ErrorActionEntry.EXPLAIN_DESKTOP_OPERATION,
        ErrorGuidance.UPGRADE_CLIENT_OR_DESKTOP to ErrorActionEntry.EXPLAIN_UPGRADE,
        ErrorGuidance.CHECK_DESKTOP_RUNNING to ErrorActionEntry.CHECK_DESKTOP_RUNNING,
        ErrorGuidance.REVIEW_REQUEST to ErrorActionEntry.REVIEW_REQUEST,
        ErrorGuidance.NONE to ErrorActionEntry.NONE,
    )

    @Test fun everyGuidanceDrivesItsOwnActionEntry() {
        assertEquals(
            "guidance 枚举必须逐个有映射（新增 guidance 漏映射即红）",
            ErrorGuidance.values().toSet(),
            entryTable.map { it.first }.toSet(),
        )
        entryTable.forEach { (guidance, entry) ->
            assertEquals("$guidance 的动作入口", entry, planFor(guidance).entry)
        }
        assertEquals(
            "九个真实 guidance（不含 NONE）必须给出九个互不相同的入口（不得两个 guidance 共用一个入口）",
            9,
            entryTable.filter { it.first != ErrorGuidance.NONE }.map { it.second }.distinct().size,
        )
    }

    @Test fun repairPairingGuidesButNeverDestroysTheDeviceToken() {
        val plan = planFor(ErrorGuidance.REPAIR_PAIRING)
        assertEquals(ErrorActionEntry.OPEN_PAIRING, plan.entry)
        assertTrue("重新配对必须真的要求重新配对", plan.requiresRepair)
        assertFalse("绝不得自动销毁设备令牌", plan.clearsDeviceCredential)
        assertTrue(errorActionLabel(plan.entry).isNotEmpty())

        ErrorGuidance.values().forEach { guidance ->
            assertFalse("$guidance 不得自动清设备凭据", planFor(guidance).clearsDeviceCredential)
            assertFalse("$guidance 不得自动重发", planFor(guidance).autoResend)
        }
        ErrorGuidance.values().filter { it != ErrorGuidance.REPAIR_PAIRING }.forEach { guidance ->
            assertFalse("$guidance 不得要求重新配对", planFor(guidance).requiresRepair)
        }
    }

    @Test fun phoneNeverPretendsToDoWhatOnlyDesktopCanDo() {
        val desktopOnly = listOf(
            ErrorGuidance.UPGRADE_DEVICE_SCOPE,
            ErrorGuidance.OPERATE_ON_DESKTOP,
            ErrorGuidance.UPGRADE_CLIENT_OR_DESKTOP,
            ErrorGuidance.CHECK_DESKTOP_RUNNING,
            ErrorGuidance.REVIEW_REQUEST,
            ErrorGuidance.NONE,
        )
        desktopOnly.forEach { guidance ->
            val plan = planFor(guidance)
            assertFalse("$guidance：手机端做不到，不得画成可执行入口", plan.canActOnPhone)
            assertTrue(
                "$guidance：主入口不得被画成按钮",
                errorActionEntries(plan, setOf(plan.entry)).isEmpty(),
            )
            assertTrue("$guidance：必须给出如实说明", errorActionNote(plan.entry).isNotEmpty() || guidance == ErrorGuidance.NONE)
        }
        // 升档只能说明：手机端没有升档入口。
        val scope = planFor(ErrorGuidance.UPGRADE_DEVICE_SCOPE)
        assertEquals(ErrorActionEntry.EXPLAIN_DESKTOP_SCOPE, scope.entry)
        assertTrue(scope.inspect == ErrorActionEntry.OPEN_DEVICE_STATUS)
    }

    @Test fun verifyBeforeResendNeverAutoResends() {
        val plan = planFor(ErrorGuidance.VERIFY_BEFORE_RESEND)
        assertEquals(ErrorActionEntry.VERIFY_THEN_RESEND, plan.entry)
        assertFalse("不得直接自动重发", plan.autoResend)
        // 桌面回合终态两条（结果未确认 / 空回复）都必须落到这个入口。
        listOf("RESULT_UNCONFIRMED", "EMPTY_REPLY").forEach { code ->
            assertEquals(ErrorActionEntry.VERIFY_THEN_RESEND, gatewayPlan(code).entry)
        }
    }

    @Test fun gatewayCodesDriveTheSameEntriesAsTheContract() {
        val table = listOf(
            "UNAUTHORIZED" to ErrorActionEntry.OPEN_PAIRING,
            "SCOPE_MISSING" to ErrorActionEntry.EXPLAIN_DESKTOP_SCOPE,
            "DEVICE_METHOD_NOT_ALLOWED" to ErrorActionEntry.EXPLAIN_DESKTOP_OPERATION,
            "METHOD_NOT_FOUND" to ErrorActionEntry.EXPLAIN_UPGRADE,
            "NOT_FOUND" to ErrorActionEntry.EXPLAIN_DESKTOP_OPERATION,
            "INVALID_REQUEST" to ErrorActionEntry.REVIEW_REQUEST,
            "RATE_LIMITED" to ErrorActionEntry.RETRY_LATER,
            "UNAVAILABLE" to ErrorActionEntry.RETRY_LATER,
            "INTERNAL" to ErrorActionEntry.RETRY_LATER,
            "UNREACHABLE" to ErrorActionEntry.CHECK_DESKTOP_RUNNING,
            "RESULT_UNCONFIRMED" to ErrorActionEntry.VERIFY_THEN_RESEND,
            "EMPTY_REPLY" to ErrorActionEntry.VERIFY_THEN_RESEND,
            "SHAPE_UNKNOWN" to ErrorActionEntry.EXPLAIN_UPGRADE,
            "SOMETHING_BRAND_NEW" to ErrorActionEntry.REVIEW_REQUEST,
        )
        table.forEach { (code, entry) ->
            assertEquals("网关码 $code 的动作入口", entry, gatewayPlan(code).entry)
        }
    }

    // ---------- 2. 既有四态不回退 ----------

    @Test fun fourCapabilityStatesStayDistinctAndOnlyCredentialFailureAsksForRepair() {
        val scope = ErrorContract.classifyRpc("chat.send", RpcResult.ServerError("SCOPE_MISSING", "raw", JVal.EMPTY_OBJ))!!
        val method = ErrorContract.classifyRpc("chat.send", RpcResult.ServerError("DEVICE_METHOD_NOT_ALLOWED", "raw", JVal.EMPTY_OBJ))!!
        val token = ErrorContract.classifyRpc("chat.send", RpcResult.AuthRejected)!!
        val dead = ErrorContract.classifyRpc("chat.send", RpcResult.Unreachable)!!
        val errors = listOf(scope, method, token, dead)

        assertEquals(4, errors.map { it.code }.distinct().size)
        assertEquals(4, errors.map { it.reason }.distinct().size)
        assertEquals("四态必须给出四个可区分的动作入口", 4, errors.map { ErrorGuidanceActions.planFor(it).entry }.distinct().size)

        assertTrue("只有凭据失效要求重新配对", ErrorGuidanceActions.planFor(token).requiresRepair)
        assertEquals(ErrorActionEntry.OPEN_PAIRING, ErrorGuidanceActions.planFor(token).entry)
        assertEquals(ErrorActionEntry.EXPLAIN_DESKTOP_SCOPE, ErrorGuidanceActions.planFor(scope).entry)
        assertEquals(ErrorActionEntry.EXPLAIN_DESKTOP_OPERATION, ErrorGuidanceActions.planFor(method).entry)
        assertEquals(ErrorActionEntry.CHECK_DESKTOP_RUNNING, ErrorGuidanceActions.planFor(dead).entry)
        listOf(scope, method, dead).forEach {
            assertFalse("权限不足 / 方法不开放 / 网关不可达都不得要求重新配对", ErrorGuidanceActions.planFor(it).requiresRepair)
        }

        // 既有四态呈现（chatFailureView）口径一个字节都没动。
        val views = listOf(
            chatFailureView("SCOPE_MISSING", "raw", false, 0L),
            chatFailureView("DEVICE_METHOD_NOT_ALLOWED", "raw", false, 0L),
            chatFailureView("UNAUTHORIZED", "raw", false, 0L),
            chatFailureView("UNREACHABLE", "raw", false, 0L),
        )
        assertEquals(4, views.map { it.kind }.distinct().size)
        assertEquals(ChatFailureKind.SCOPE_INSUFFICIENT, views[0].kind)
        assertEquals(ChatFailureKind.METHOD_NOT_OPEN, views[1].kind)
        assertEquals(ChatFailureKind.TOKEN_INVALID, views[2].kind)
        assertEquals(ChatFailureKind.GATEWAY_UNREACHABLE, views[3].kind)
        assertTrue(views[2].requiresRepair)
        assertFalse(views[0].requiresRepair)
        assertFalse(views[1].requiresRepair)
        assertFalse(views[3].requiresRepair)
    }

    // ---------- 3. 资源面坍缩 + 文案解耦 + 全覆盖 ----------

    @Test fun resourceScopedMethodsCollapseToOneEntry() {
        ErrorContract.RESOURCE_SCOPED_METHODS.forEach { method ->
            val plans = listOf("SCOPE_MISSING", "DEVICE_METHOD_NOT_ALLOWED", "NOT_FOUND", "SESSION_NOT_FOUND").map { code ->
                ErrorGuidanceActions.planForRpc(method, RpcResult.ServerError(code, "raw", JVal.EMPTY_OBJ))!!
            }
            assertEquals("方法 $method：权限拒绝与资源不存在必须落到同一个入口", 1, plans.distinct().size)
            assertEquals(ErrorActionEntry.EXPLAIN_DESKTOP_OPERATION, plans.first().entry)
        }
    }

    @Test fun uiCopyNeverChangesThePlan() {
        val a = ErrorGuidanceActions.planForRpc(
            "sessions.list", RpcResult.ServerError("SCOPE_MISSING", "文案 A：去升档", JVal.EMPTY_OBJ),
        )!!
        val b = ErrorGuidanceActions.planForRpc(
            "sessions.list", RpcResult.ServerError("SCOPE_MISSING", "另一段彻底不同的文案", JVal.EMPTY_OBJ),
        )!!
        assertEquals("文案变了动作计划不得变", a, b)
        assertEquals(null, ErrorGuidanceActions.planForRpc("sessions.list", RpcResult.Ok(JVal.EMPTY_OBJ)))
    }

    @Test fun everyContractEntryHasARealNextStep() {
        ErrorContract.ENTRIES.forEach { entry ->
            val plan = planFor(entry.guidance)
            assertNotEquals("${entry.code}/${entry.reason} 必须给出下一步", ErrorActionEntry.NONE, plan.entry)
            assertTrue("${entry.code} 的说明不得为空", errorActionNote(plan.entry).isNotEmpty())
        }
    }

    @Test fun providerNextStepCopyIsSourceAgnosticAndNeverImpliesDevicePairing() {
        val providerEntries = ErrorContract.ENTRIES.filter { it.code.startsWith("PROVIDER_") }
        assertTrue("供应商面条目必须存在（供应商错误已在契约覆盖范围内）", providerEntries.isNotEmpty())
        providerEntries.forEach { entry ->
            val plan = planFor(entry.guidance)
            val note = errorActionNote(plan.entry)
            assertTrue("${entry.code} 必须给出下一步说明", note.isNotEmpty())
            assertFalse("${entry.code} 的下一步不得说「网关」：$note", note.contains("网关"))
            assertFalse("${entry.code} 的下一步不得暗示设备配对：$note", note.contains("配对"))
            assertFalse("${entry.code} 的下一步不得提设备令牌：$note", note.contains("令牌"))
            assertFalse("${entry.code} 不得要求重新配对", plan.requiresRepair)
            assertNotEquals("${entry.code} 不得引导去配对页", ErrorActionEntry.OPEN_PAIRING, plan.entry)
        }
        // REVIEW_REQUEST 同时被网关面与供应商面使用：文案必须与来源无关（既不暗示网关，也不暗示设备配对）。
        val review = errorActionNote(planFor(ErrorGuidance.REVIEW_REQUEST).entry)
        assertFalse("REVIEW_REQUEST 的文案不得说「网关」：$review", review.contains("网关"))
        assertFalse("REVIEW_REQUEST 的文案不得暗示设备配对：$review", review.contains("配对"))
    }

    @Test fun onlyEntriesTheHostCanRunAreDrawn() {
        val scope = planFor(ErrorGuidance.UPGRADE_DEVICE_SCOPE)
        assertTrue("宿主一个都不支持时不得画按钮", errorActionEntries(scope, emptySet()).isEmpty())
        assertEquals(
            listOf(ErrorActionEntry.OPEN_DEVICE_STATUS),
            errorActionEntries(scope, setOf(ErrorActionEntry.OPEN_DEVICE_STATUS)),
        )
        val pairing = planFor(ErrorGuidance.REPAIR_PAIRING)
        assertTrue(
            "宿主不支持重新配对时不得画按钮",
            errorActionEntries(pairing, setOf(ErrorActionEntry.OPEN_DEVICE_STATUS)).isEmpty(),
        )
        assertEquals(
            listOf(ErrorActionEntry.OPEN_PAIRING),
            errorActionEntries(pairing, setOf(ErrorActionEntry.OPEN_PAIRING)),
        )
    }

    @Test fun blockedChannelFallsBackToRealStateOnly() {
        val notPaired = ErrorGuidanceActions.planForBlocked(null, credentialPresent = false)
        assertEquals(ErrorActionEntry.OPEN_PAIRING, notPaired.entry)
        val unknown = ErrorGuidanceActions.planForBlocked(null, credentialPresent = true)
        assertEquals(ErrorActionEntry.NONE, unknown.entry)
        val error: ContractError = ErrorContract.classifyHttp(0, app.marguerite.phone.Http.TransportError.DNS, true)
        assertEquals(ErrorActionEntry.OPEN_GATEWAY_ADDRESS, ErrorGuidanceActions.planForBlocked(error, true).entry)
    }

    // ---------- 4. 接线：界面读的是这唯一映射，手写判断已退场 ----------

    @Test fun errorSurfacesReadTheSingleMappingInsteadOfHandWrittenJudgments() {
        val root = listOf(
            File("src/main/java/app/marguerite/phone"),
            File("mobile/android/src/main/java/app/marguerite/phone"),
        ).firstOrNull { it.isDirectory }
        assertTrue("找不到源码根（工作目录 ${File(".").absolutePath}）", root != null)
        val mcp = File(root!!, "ui/Mcp.kt").readText(Charsets.UTF_8)
        val tasks = File(root, "ui/Tasks.kt").readText(Charsets.UTF_8)
        val chat = File(root, "ui/Chat.kt").readText(Charsets.UTF_8)
        val profile = File(root, "ui/Profile.kt").readText(Charsets.UTF_8)
        val devices = File(root, "ui/Devices.kt").readText(Charsets.UTF_8)

        assertTrue("MCP 页错误态必须读映射", mcp.contains("ErrorGuidanceActions.planForBlocked("))
        assertTrue("桌面会话失败卡必须读映射", tasks.contains("ErrorGuidanceActions.planForGatewayCode("))
        assertTrue("会话失败气泡必须读映射", chat.contains("ErrorGuidanceActions.planForGatewayCode("))
        assertTrue("配对页必须读映射", profile.contains("ErrorGuidanceActions.planFor("))
        assertTrue("设备页必须读映射", devices.contains("ErrorGuidanceActions.planFor("))

        // 手写判断必须真的退场：不再凭 requiresRepair / !paired 决定重新配对入口。
        assertFalse("桌面会话失败卡不得再凭 requiresRepair 给重新配对", tasks.contains("view.requiresRepair"))
        assertFalse("RPC 挡住态不得再凭 !paired 手写去配对", mcp.contains("if (!model.desktop.paired)"))
        // 会话页仍必须走既有四态文案（未回退）。
        assertTrue("会话页必须仍用 chatFailureView 呈现四态", chat.contains("chatFailureView("))
    }
}
