package app.marguerite.phone.ui

import app.marguerite.phone.ChatFailureKind
import app.marguerite.phone.DesktopRead
import app.marguerite.phone.JVal
import app.marguerite.phone.Json
import app.marguerite.phone.RpcPhase
import app.marguerite.phone.RpcResult
import app.marguerite.phone.chatFailureView
import app.marguerite.phone.label
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

/**
 * 桌面定时任务（只读）分区的解析与诚实口径（纯 JVM，不连网关、不连真机）。
 *
 * 夹具逐字段镜像 core 的真实返回（2026-12-15 实读）：
 * `cron.list` → `core/src/gateway/methods.rs:3245`（行字段 :3267-3296，裸数组 :3299）、
 * `cron.runs` → `core/src/gateway/methods.rs:3554`（`filter(|r| r.fired)`，行字段 :3560）。
 * 每条用例钉一条纪律：缺失字段写未知、形状未知不崩溃也不当成「桌面没有定时任务」、
 * 「已回读」只由真实成功回执支撑、相位非 READY 不给行、只发两条 Observe 方法。
 */
class DesktopCronParseTest {

    /** `cron.list` 的真实 res 帧（protocol.rs:1141 + methods.rs:3267-3296 逐字段）。 */
    private val LIST_FRAME = """
    {"type":"res","id":"r1","ok":true,"payload":[
      {"id":"rem-1","name":"该看今天的邮件了","enabled":true,"session":"agent:main:webchat:abc",
       "message":"该看今天的邮件了","agentId":"main","agent_id":"main",
       "next_run":"2026-12-15T01:00:00+00:00","next_run_local":"2026-12-15 09:00:00 +08:00",
       "catch_up_policy":"once","last_run":null,"lastStatus":null,
       "payloadKind":"reminder","payload_kind":"reminder",
       "scheduleKind":"every","schedule_kind":"every","scheduleRaw":"86400","schedule_raw":"86400",
       "trigger":{"kind":"every","value":86400},
       "created_at_ms":1765600000000,"next_fire_ms":1765700000000,"fired":false,
       "source":"rust_schedule_store"},
      {"id":"rem-2","name":"喝水","enabled":false,"session":"agent:main:cli:x","message":"喝水",
       "agentId":null,"agent_id":null,
       "next_run":"2026-12-14T01:00:00+00:00","next_run_local":"2026-12-14 09:00:00 +08:00",
       "catch_up_policy":"once","last_run":"2026-12-14T01:00:00+00:00","lastStatus":"ok",
       "payloadKind":"reminder","payload_kind":"reminder",
       "scheduleKind":"at","schedule_kind":"at","scheduleRaw":"1765700000000","schedule_raw":"1765700000000",
       "trigger":{"kind":"at","value":1765700000000},
       "created_at_ms":1765600000000,"next_fire_ms":1765700000000,"fired":true,
       "source":"rust_schedule_store"}
    ]}
    """.trimIndent()

    private fun parse(raw: String): JVal = Json.parse(raw)

    // ---------- cron.list ----------

    @Test fun listParsesCoreShapeFieldByFieldAndSurvivesPhoneFrameUnwrapping() {
        val frame = parse(LIST_FRAME)
        // Rpc.kt:119 只在 payload 是对象时取它；数组 payload 取不到对象 → 手机端回退整帧。
        assertNull("数组 payload 取不到对象，手机端回退整帧（Rpc.kt:119）", frame.obj("payload"))
        val asReceived: JVal = frame.obj("payload") ?: frame
        val snap = parseDesktopCronList(asReceived, 1_700_000_000_000L)
        assertTrue(snap.shapeKnown)
        assertEquals(0, snap.unparsedRows)
        assertEquals(2, snap.rows.size)

        val job = snap.rows[0]
        assertEquals("rem-1", job.id)
        assertEquals("该看今天的邮件了", job.name)
        assertEquals("该看今天的邮件了", job.message)
        assertEquals("agent:main:webchat:abc", job.session)
        assertEquals("main", job.agentId)
        assertTrue(job.agentIdReported)
        assertEquals(true, job.enabled)
        assertEquals(false, job.fired)
        assertEquals("2026-12-15T01:00:00+00:00", job.nextRun)
        assertEquals("2026-12-15 09:00:00 +08:00", job.nextRunLocal)
        assertEquals("once", job.catchUpPolicy)
        assertNull(job.lastRun)
        assertNull(job.lastStatus)
        assertEquals("reminder", job.payloadKind)
        assertEquals("every", job.scheduleKind)
        assertEquals("86400", job.scheduleRaw)
        assertEquals("every", job.triggerKind)
        assertEquals(1765600000000L, job.createdAtMs)
        assertEquals(1765700000000L, job.nextFireMs)
        assertEquals("rust_schedule_store", job.source)

        val firedJob = snap.rows[1]
        assertNull("agentId 明确为 null = 桌面标记为无 bot 归属", firedJob.agentId)
        assertTrue("字段在场（哪怕是 null）必须记为已上报", firedJob.agentIdReported)
        assertEquals(false, firedJob.enabled)
        assertEquals(true, firedJob.fired)
        assertEquals("ok", firedJob.lastStatus)
        assertEquals("at", firedJob.scheduleKind)

        val line = desktopCronJobLine(job)
        assertTrue(line, line.contains("状态 未触发"))
        assertTrue(line, line.contains("每 86400 秒循环一次"))
        assertTrue(line, line.contains("下次触发"))
        val meta = desktopCronJobMetaLine(job)
        assertTrue(meta, meta.contains("会话 agent:main:webchat:abc"))
        assertTrue(meta, meta.contains("归属 main"))
        assertTrue(meta, meta.contains("来源 rust_schedule_store"))
        assertEquals("已触发", desktopCronFiredLabel(true))
        assertEquals("未触发", desktopCronFiredLabel(false))
        assertTrue(desktopCronOwnerLabel(true, null).contains("无"))
    }

    @Test fun bareArrayPayloadIsAlsoAccepted() {
        val snap = parseDesktopCronList(parse("""[{"id":"rem-9","message":"x"}]"""), 1L)
        assertTrue(snap.shapeKnown)
        assertEquals(1, snap.rows.size)
        assertEquals("rem-9", snap.rows.single().id)
    }

    @Test fun missingFieldsReadAsUnknownNeverZeroOrSuccess() {
        val snap = parseDesktopCronList(parse("""[{"id":"k1"}]"""), 1L)
        val job = snap.rows.single()
        assertNull(job.name)
        assertNull(job.message)
        assertNull(job.session)
        assertNull(job.agentId)
        assertFalse("回包里没有这个字段 ≠ 明确为 null", job.agentIdReported)
        assertNull(job.enabled)
        assertNull(job.fired)
        assertNull(job.scheduleKind)
        assertNull(job.scheduleRaw)
        assertNull(job.createdAtMs)
        assertNull(job.nextFireMs)
        assertNull(job.source)

        val line = desktopCronJobLine(job)
        assertTrue(line, line.contains("未知"))
        assertFalse("缺失字段不得补 0：$line", line.contains("0"))
        assertFalse("缺失 fired 不得默认未触发 / 已触发：$line", line.contains("未触发") || line.contains("已触发"))
        val meta = desktopCronJobMetaLine(job)
        assertTrue(meta, meta.contains("未知"))
        assertFalse("缺失字段不得补 0：$meta", meta.contains("0"))

        assertEquals("未知（桌面未上报 fired）", desktopCronFiredLabel(null))
        assertEquals("未知（桌面未上报）", desktopCronTimeText(null))
        assertEquals("未知（桌面未上报）", desktopCronText(null))
        assertEquals("未知（回包里没有 agentId 字段）", desktopCronOwnerLabel(false, null))
        assertTrue(desktopCronScheduleLabel(null, null).contains("未知"))
        assertFalse(desktopCronScheduleLabel(null, null).contains("0"))
    }

    @Test fun serverReportedZeroAndFalseAreKeptInTheModel() {
        val snap = parseDesktopCronList(
            parse("""[{"id":"k","scheduleRaw":"0","fired":false,"enabled":true,"next_fire_ms":0,"created_at_ms":0}]"""),
            1L,
        )
        val job = snap.rows.single()
        assertEquals("服务端真给的 0 必须原样保留", "0", job.scheduleRaw)
        assertEquals(0L, job.nextFireMs)
        assertEquals(0L, job.createdAtMs)
        assertEquals(false, job.fired)
        assertEquals(true, job.enabled)
        assertTrue("真给的 0 原样回显", desktopCronScheduleLabel("after", job.scheduleRaw).contains("延迟 0 秒"))
        assertEquals("未触发", desktopCronFiredLabel(false))
        // 时刻 ≤0 不渲染成 1970（fmtTime 对 ≤0 直接回空串），但数据层保留真值。
        assertFalse(desktopCronTimeText(0L).contains("1970"))
        assertTrue(desktopCronTimeText(0L).contains("未知"))
    }

    @Test fun unknownShapesNeverCrashAndNeverReadAsEmptyDesktop() {
        listOf(
            "\"text\"", "42", "null", "{}", """{"payload":"nope"}""", """{"payload":{}}""",
            """{"payload":null}""", """{"items":[]}""",
        ).forEach { raw ->
            val snap = parseDesktopCronList(parse(raw), 1L)
            assertFalse("形状未知时不得当成「桌面没有定时任务」：$raw", snap.shapeKnown)
            assertTrue(snap.rows.isEmpty())
        }
        // 裸空数组是真的「没有定时任务」：形状可识别、行数为 0。
        val empty = parseDesktopCronList(parse("[]"), 1L)
        assertTrue(empty.shapeKnown)
        assertTrue(empty.rows.isEmpty())

        val mixed = parseDesktopCronList(
            parse("""[1,"x",null,[],{"noId":1},{"id":"k"},{"id":"  "}]"""),
            1L,
        )
        assertTrue(mixed.shapeKnown)
        assertEquals(listOf("k"), mixed.rows.map { it.id })
        assertEquals("无法识别的行必须如实计数，不静默丢", 6, mixed.unparsedRows)
    }

    // ---------- cron.runs ----------

    @Test fun runsParseCoreShapeAndEmptyStaysDistinctFromFailure() {
        val runs = parseDesktopCronRuns(
            parse("""{"items":[{"id":"rem-2","session":"s","message":"喝水","agentId":null,"agent_id":null,"fired_at_ms":1765700000000}]}"""),
            1L,
        )
        assertTrue(runs.shapeKnown)
        assertEquals(0, runs.unparsedRows)
        val run = runs.rows.single()
        assertEquals("rem-2", run.id)
        assertEquals("s", run.session)
        assertEquals("喝水", run.message)
        assertNull(run.agentId)
        assertTrue(run.agentIdReported)
        assertEquals(1765700000000L, run.firedAtMs)
        val line = desktopCronRunLine(run)
        assertTrue(line, line.contains("会话 s"))
        assertTrue(line, line.contains("记录时刻"))

        // 空 items = 「还没有触发记录」（可识别形状）；读取失败落 Failed，两者不可混。
        val empty = parseDesktopCronRuns(parse("""{"items":[]}"""), 1L)
        assertTrue("空 items 是可识别形状", empty.shapeKnown)
        assertTrue(empty.rows.isEmpty())

        val failed = desktopCronReadSource(
            RpcResult.ServerError(
                "INTERNAL", "业务操作失败",
                parse("""{"ok":false,"error":{"code":"cron.db_error","message":"打开提醒库失败: boom"}}"""),
            ),
        ) { parseDesktopCronRuns(it, 1L) }
        assertTrue("读取失败必须落 Failed，不得当成空", failed is DesktopRead.Failed)
        assertEquals("cron.db_error", (failed as DesktopRead.Failed).code)
        assertEquals("打开提醒库失败: boom", failed.message)
    }

    @Test fun runsShapeUnknownIsNotAnEmptyHistory() {
        listOf("[]", "\"text\"", "42", "null", "{}", """{"items":"nope"}""", """{"items":null}""").forEach { raw ->
            val snap = parseDesktopCronRuns(parse(raw), 1L)
            assertFalse("形状未知时不得当成「还没有触发记录」：$raw", snap.shapeKnown)
            assertTrue(snap.rows.isEmpty())
        }
        val mixed = parseDesktopCronRuns(parse("""{"items":[1,{"id":"k"},{"noId":true}]}"""), 1L)
        assertTrue(mixed.shapeKnown)
        assertEquals(listOf("k"), mixed.rows.map { it.id })
        assertEquals(2, mixed.unparsedRows)
    }

    // ---------- 失败信封与四态 ----------

    @Test fun dbErrorEnvelopeSurfacesTheRealCodeNotTheFrameCode() {
        assertNull(cronPayloadFailure(parse("""{"ok":true}""")))
        assertNull("缺 ok 字段按成功处理（与 core ok_frame 同口径）", cronPayloadFailure(parse("""{"items":[]}""")))
        assertEquals(
            "cron.db_error" to "打开提醒库失败: boom",
            cronPayloadFailure(parse("""{"ok":false,"error":{"code":"cron.db_error","message":"打开提醒库失败: boom"}}""")),
        )
        val read = desktopCronReadSource(
            RpcResult.ServerError("INTERNAL", "业务操作失败", parse("""{"ok":false,"error":{"code":"cron.db_error","message":"boom"}}""")),
        ) { parseDesktopCronList(it, 1L) }
        assertEquals("帧级码被提升成 INTERNAL，真实业务码必须从 payload 读回来", "cron.db_error", (read as DesktopRead.Failed).code)
    }

    @Test fun fourFailureStatesStayDistinctAndScopeNeverRepairs() {
        val parseList: (JVal) -> DesktopCronListSnapshot = { parseDesktopCronList(it, 1L) }
        val scope = desktopCronReadSource(RpcResult.ServerError("SCOPE_MISSING", "需要 observe 作用域", JVal.EMPTY_OBJ), parseList)
        val method = desktopCronReadSource(RpcResult.ServerError("DEVICE_METHOD_NOT_ALLOWED", "未对设备开放", JVal.EMPTY_OBJ), parseList)
        val token = desktopCronReadSource(RpcResult.AuthRejected, parseList)
        val dead = desktopCronReadSource(RpcResult.Unreachable, parseList)
        listOf(scope, method, token, dead).forEach { assertTrue(it is DesktopRead.Failed) }
        assertEquals("SCOPE_MISSING", (scope as DesktopRead.Failed).code)
        assertEquals("DEVICE_METHOD_NOT_ALLOWED", (method as DesktopRead.Failed).code)
        assertEquals("UNAUTHORIZED", (token as DesktopRead.Failed).code)
        assertEquals("UNREACHABLE", (dead as DesktopRead.Failed).code)

        val views = listOf(scope, method, token, dead).map { chatFailureView((it as DesktopRead.Failed).code, it.message, false, 0L) }
        assertEquals("四种失败必须两两可区分", 4, views.map { it.kind }.distinct().size)
        assertEquals(4, views.map { it.title }.distinct().size)
        assertEquals(ChatFailureKind.SCOPE_INSUFFICIENT, views[0].kind)
        assertEquals(ChatFailureKind.METHOD_NOT_OPEN, views[1].kind)
        assertEquals(ChatFailureKind.TOKEN_INVALID, views[2].kind)
        assertEquals(ChatFailureKind.GATEWAY_UNREACHABLE, views[3].kind)
        assertFalse("权限不足不得引导重新配对", views[0].requiresRepair)
        assertFalse("方法不开放不得引导重新配对", views[1].requiresRepair)
        assertTrue("只有令牌失效才引导重新配对", views[2].requiresRepair)
        assertFalse("网关不可达不得引导重新配对", views[3].requiresRepair)
        assertFalse(views[0].body, views[0].body.contains("重新配对"))
        assertFalse(views[1].body, views[1].body.contains("重新配对"))
    }

    // ---------- 诚实口径 ----------

    @Test fun rowsAreHiddenUnlessChannelIsReady() {
        assertTrue(desktopCronVisible(RpcPhase.READY))
        for (phase in listOf(RpcPhase.IDLE, RpcPhase.CONNECTING, RpcPhase.RPC_UNAUTHORIZED, RpcPhase.UNREACHABLE)) {
            assertFalse("通道 ${phase.label()} 时不得渲染桌面定时任务行", desktopCronVisible(phase))
        }
    }

    @Test fun syncLineNeverClaimsOnlineOrSyncedWithoutReceipt() {
        val okList = DesktopRead.Ok(parseDesktopCronList(parse("[]"), 1_700_000_000_000L))
        val okRuns = DesktopRead.Ok(parseDesktopCronRuns(parse("""{"items":[]}"""), 1_700_000_000_000L))
        val ready = desktopCronSyncLine(RpcPhase.READY, okList, okRuns, 1_700_000_000_000L)
        assertTrue(ready, ready.contains("已回读"))

        for (phase in listOf(RpcPhase.IDLE, RpcPhase.CONNECTING, RpcPhase.RPC_UNAUTHORIZED, RpcPhase.UNREACHABLE)) {
            val text = desktopCronSyncLine(phase, okList, okRuns, 1_700_000_000_000L)
            assertFalse(text, text.contains("已回读"))
            assertFalse(text, text.contains("已同步"))
            assertFalse(text, text.contains("在线"))
            assertTrue(text, text.contains(phase.label()))
            assertTrue(text, text.contains("最近一次成功回执"))
        }
        val never = desktopCronSyncLine(RpcPhase.READY, DesktopRead.Pending, DesktopRead.Pending, 0L)
        assertTrue(never, never.contains("尚未取得"))
        assertTrue(never, never.contains("从未成功过"))
        val partial = desktopCronSyncLine(RpcPhase.READY, okList, DesktopRead.Failed("SCOPE_MISSING", ""), 0L)
        assertTrue(partial, partial.contains("未全部成功"))
        assertFalse(partial, partial.contains("已回读"))
        val unknownShape = desktopCronSyncLine(
            RpcPhase.READY,
            DesktopRead.Ok(parseDesktopCronList(parse("{}"), 1L)),
            okRuns,
            0L,
        )
        assertFalse("形状未知不得写已回读", unknownShape.contains("已回读"))
    }

    // ---------- 回读器状态机（脚本化发送面） ----------

    private class FakeSource(
        private val listResult: RpcResult,
        private val runsResult: RpcResult,
    ) : DesktopCronSource {
        val calls = ArrayList<String>()
        override suspend fun list(): RpcResult { calls += "cron.list"; return listResult }
        override suspend fun runs(): RpcResult { calls += "cron.runs"; return runsResult }
    }

    private fun okList(): RpcResult = RpcResult.Ok(parse("""[{"id":"rem-1","message":"m"}]"""))
    private fun okRuns(): RpcResult = RpcResult.Ok(parse("""{"items":[]}"""))

    @Test fun readerKeepsReportedRowsAndStampsSuccessOnlyForRealReceipts() = runBlocking {
        val source = FakeSource(okList(), okRuns())
        val reader = DesktopCronReader(source)
        reader.refresh()
        assertTrue(reader.list is DesktopRead.Ok)
        assertEquals(1, (reader.list as DesktopRead.Ok).value.rows.size)
        assertTrue(reader.runs is DesktopRead.Ok)
        assertTrue("真实成功回执必须落时间戳", reader.lastSuccessAtMs > 0)
        assertEquals(listOf("cron.list", "cron.runs"), source.calls)
    }

    @Test fun readerNeverSendsRunsAfterTheChannelDies() = runBlocking {
        val source = FakeSource(RpcResult.Unreachable, okRuns())
        val reader = DesktopCronReader(source)
        reader.refresh()
        assertEquals("通道断开后 cron.runs 不得发出", listOf("cron.list"), source.calls)
        assertEquals("UNREACHABLE", (reader.list as DesktopRead.Failed).code)
        assertTrue("没发出去的方法必须记 Skipped，不得假装已读或已失败", reader.runs is DesktopRead.Skipped)
        assertEquals(0L, reader.lastSuccessAtMs)
    }

    @Test fun readerDoesNotStampSuccessWhenShapeIsUnknown() = runBlocking {
        val source = FakeSource(RpcResult.Ok(parse("{}")), okRuns())
        val reader = DesktopCronReader(source)
        reader.refresh()
        assertFalse((reader.list as DesktopRead.Ok).value.shapeKnown)
        assertEquals("形状未知不得记成成功回执", 0L, reader.lastSuccessAtMs)
    }

    @Test fun invalidateDropsRowsSoOldReceiptsCannotPoseAsCurrent() = runBlocking {
        val reader = DesktopCronReader(FakeSource(okList(), okRuns()))
        reader.refresh()
        assertTrue(reader.list is DesktopRead.Ok)
        reader.invalidate()
        assertTrue("作废后不得留任何行", reader.list is DesktopRead.Pending)
        assertTrue(reader.runs is DesktopRead.Pending)
        assertTrue("历史成功时间是真事实，不因作废而清零", reader.lastSuccessAtMs > 0)
    }

    // ---------- 分区本身的静态守卫（与 DesktopSessionsParseTest 同一口径） ----------

    @Test fun sectionIsReadOnlyGatedAndSendsOnlyTheTwoObserveMethods() {
        val root = listOf(
            File("src/main/java/app/marguerite/phone"),
            File("mobile/android/src/main/java/app/marguerite/phone"),
        ).firstOrNull { it.isDirectory }
        assertTrue("找不到源码根（工作目录 ${File(".").absolutePath}）", root != null)
        val file = File(root!!, "ui/DesktopCronSection.kt")
        assertTrue("找不到 ui/DesktopCronSection.kt", file.isFile)
        val raw = file.readText(Charsets.UTF_8)
        val code = stripKotlinComments(raw)

        assertTrue("分区必须明确标注为「桌面定时任务 · 只读」", raw.contains("桌面定时任务 · 只读"))
        assertTrue("行渲染必须走相位闸门", code.contains("if (!rowsVisible)"))
        assertTrue("闸门必须来自 desktopCronVisible(rpc.phase)", code.contains("desktopCronVisible(rpc.phase)"))
        assertTrue("相位非 READY 时必须作废旧回执", code.contains("reader.invalidate()"))
        assertTrue("必须给出真实重试入口", raw.contains("重试"))
        assertTrue("必须调用真实回读", code.contains("reader.refresh()"))

        // 发送面：只许这两条 Observe 方法；Command 档写操作一条都不许出现。
        val sendSite = Regex("\\b(?:invoke|invokeForModel|read)\\(\\s*\"([A-Za-z][A-Za-z0-9_]*(?:\\.[A-Za-z0-9_]+)+)\"")
        val sent = sendSite.findAll(code).map { it.groupValues[1] }.toSet()
        assertEquals("本分区只许发 cron.list / cron.runs 两条 Observe 方法", setOf("cron.list", "cron.runs"), sent)
        listOf("cron.create", "cron.update", "cron.remove", "cron.run").forEach { method ->
            assertFalse("不得出现 Command 档方法 $method", code.contains("\"$method\""))
        }

        // 不得声称已同步 / 会在本机响铃 / 立即运行 / 在线（判的是会被渲染的代码与文案，注释不算）。
        listOf("已同步", "会在本机响铃", "立即运行", "在线").forEach { claim ->
            assertFalse("分区不得出现「$claim」断言", code.contains(claim))
        }
        // 与本机提醒台账的边界必须写清。
        assertTrue("必须写清两本台账独立", code.contains("两本独立台账"))
        assertTrue("必须写清本机提醒不会同步到桌面", code.contains("不会同步到桌面"))
        assertTrue("必须写清桌面定时任务不会在这台手机上响铃", code.contains("不会在这台手机上响铃"))
        // 不得新增路由 / 页签。
        assertFalse("不得新增路由声明", code.contains("data object"))
        assertFalse("不得新增页签", code.contains("nav.tab("))

        val tasks = File(root, "ui/Tasks.kt").readText(Charsets.UTF_8)
        assertTrue(
            "分区必须真的挂在既有任务页里（空态 + 列表末尾各一处）",
            tasks.split("DesktopCronSection(model, nav)").size - 1 >= 2,
        )
    }
}
