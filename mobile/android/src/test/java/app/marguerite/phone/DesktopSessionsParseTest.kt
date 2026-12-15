package app.marguerite.phone

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

/**
 * 桌面会话数据层的解析与诚实口径（纯 JVM，不连网关、不连真机）。
 *
 * 夹具逐字段镜像 core 的真实返回（2026-12-14 实读）：
 * `sessions_list` / `sessions_get` / `timeline` / `task_receipt`。
 * 每条用例钉一条纪律：缺失字段写未知、形状未知不崩溃也不当成「桌面没有会话」、
 * 「已回读」只由真实成功回执支撑、相位非 READY 不给行。
 */
class DesktopSessionsParseTest {

    private val LIST_PAYLOAD = """
    {
      "sessions": [
        {
          "key": "agent:main:webchat:abc",
          "session": "agent:main:webchat:abc",
          "sessionKey": "agent:main:webchat:abc",
          "title": "修一下登录页",
          "summary": "修一下登录页",
          "sessionKind": "chat",
          "surface": "webchat",
          "conversationKind": "direct",
          "effectiveAgentId": "main",
          "messageCount": 12,
          "updatedAt": 1765700000000,
          "createdAt": 1765600000000,
          "status": "idle",
          "runStatus": "failed",
          "subtitle": "",
          "projectPath": "/work/proj",
          "projectPaths": ["/work/proj"],
          "reasoningEffort": null,
          "contextWindow": null,
          "activeTask": null,
          "lastTask": {"taskId": "t-1", "status": "failed", "startedAtMs": 1765699000000, "finishedAtMs": 1765699500000},
          "lastAttempt": {"taskId": "t-1", "attempt": 1, "status": "failed", "errorCode": "E42", "errorClass": "tool", "errorMessage": "boom", "startedAtMs": 1765699000000, "finishedAtMs": 1765699500000},
          "terminalStatus": "failed",
          "failure": {"code": "E42", "class": "tool", "message": "boom", "atMs": 1765699500000},
          "startedAtMs": 1765699000000,
          "finishedAtMs": 1765699500000,
          "attemptKnown": true,
          "live": {"known": false, "running": false},
          "lastActiveAt": 1765699500000,
          "idleSeconds": 3600
        },
        {"key": "agent:main:cli:only-key"}
      ],
      "keys": ["agent:main:webchat:abc", "agent:main:cli:only-key"],
      "ok": true,
      "degraded": false,
      "error": null
    }
    """.trimIndent()

    private fun parse(raw: String): JVal = Json.parse(raw)

    // ---------- sessions.list ----------

    @Test fun listParsesCoreShapeAndKeepsReportedValues() {
        val snap = parseDesktopSessions(parse(LIST_PAYLOAD), 1_700_000_000_000L)
        assertTrue(snap.shapeKnown)
        assertEquals(0, snap.unparsedRows)
        assertEquals(true, snap.payloadOk)
        assertEquals(false, snap.degraded)
        assertEquals("", snap.error)
        assertEquals(2, snap.rows.size)

        val row = snap.rows[0]
        assertEquals("agent:main:webchat:abc", row.key)
        assertEquals("修一下登录页", row.title)
        assertEquals("webchat", row.surface)
        assertEquals("chat", row.sessionKind)
        assertEquals(12, row.messageCount)
        assertEquals(1765700000000L, row.updatedAtMs)
        assertEquals("failed", row.runStatus)
        assertEquals("failed", row.terminalStatus)
        assertEquals(true, row.attemptKnown)
        assertEquals("E42", row.failureCode)
        assertEquals("boom", row.failureMessage)
        assertEquals("t-1", row.lastTaskId)
        assertEquals("failed", row.lastTaskStatus)
        assertEquals(1765699000000L, row.startedAtMs)
        assertEquals(1765699500000L, row.finishedAtMs)
        assertEquals("/work/proj", row.projectPath)

        val line = desktopSessionRowLine(row)
        assertTrue(line, line.contains("桌面 · webchat"))
        assertTrue(line, line.contains("消息 12"))
        val state = desktopSessionStateLine(row)
        assertTrue(state, state.contains("失败"))
        assertTrue(state, state.contains("E42：boom"))
    }

    @Test fun missingFieldsReadAsUnknownNeverZeroOrSuccess() {
        val snap = parseDesktopSessions(parse("""{"sessions":[{"key":"k1"}],"ok":true}"""), 1L)
        val row = snap.rows.single()
        assertNull(row.title)
        assertNull(row.surface)
        assertNull(row.messageCount)
        assertNull(row.updatedAtMs)
        assertNull(row.runStatus)
        assertNull(row.terminalStatus)
        assertNull(row.attemptKnown)
        assertNull(row.failureCode)
        assertNull(row.lastTaskStatus)

        val line = desktopSessionRowLine(row)
        assertTrue(line, line.contains("未知"))
        assertFalse("缺失计数不得补 0", line.contains("消息 0"))

        val state = desktopSessionStateLine(row)
        assertTrue(state, state.contains("未知"))
        assertFalse("缺失运行态不得默认空闲 / 运行中", state.contains("空闲") || state.contains("运行中"))
        assertFalse("缺失终态不得默认成功", state.contains("已完成"))
        assertTrue(state, state.contains("回合记录未知"))

        assertEquals("未知", desktopCountText(null))
        assertEquals("未知", desktopTimeText(null))
        assertEquals("未知", desktopTimeText(0L))
        assertEquals("未知（桌面未上报）", desktopText(null))
        assertEquals("未知（桌面未上报标题）", desktopText(null, "未知（桌面未上报标题）"))
    }

    @Test fun explicitZeroAndFalseStayRealAssertions() {
        val snap = parseDesktopSessions(
            parse("""{"sessions":[{"key":"k","messageCount":0,"attemptKnown":false,"updatedAt":0,"terminalStatus":null}],"ok":true}"""),
            1L,
        )
        val row = snap.rows.single()
        assertEquals("0 是桌面真报的断言，必须保留", 0, row.messageCount)
        assertEquals(false, row.attemptKnown)
        assertNull("updatedAt=0 是 core 解析失败后的兜底值，按未知处理", row.updatedAtMs)
        assertNull("terminalStatus=null 不得当成成功态", row.terminalStatus)
        assertTrue(desktopSessionRowLine(row).contains("消息 0"))
        assertTrue(desktopSessionStateLine(row).contains("无回合记录"))
        assertEquals("0", desktopCountText(0))
    }

    @Test fun unknownShapesNeverCrashAndNeverReadAsEmptyDesktop() {
        listOf(
            "[]", "\"text\"", "42", "null", "{}", """{"sessions":"nope"}""",
            """{"sessions":{"a":1}}""", """{"sessions":null}""",
        ).forEach { raw ->
            val snap = parseDesktopSessions(parse(raw), 1L)
            assertFalse("形状未知时不得当成「桌面没有会话」：$raw", snap.shapeKnown)
            assertTrue(snap.rows.isEmpty())
        }
        val mixed = parseDesktopSessions(
            parse("""{"sessions":[1,"x",null,[],{"noKey":1},{"key":"k"},{"session":"s2"},{"sessionKey":"s3"}],"ok":true}"""),
            1L,
        )
        assertTrue(mixed.shapeKnown)
        assertEquals(listOf("k", "s2", "s3"), mixed.rows.map { it.key })
        assertEquals("无法识别的行必须如实计数，不静默丢", 5, mixed.unparsedRows)
    }

    @Test fun degradedPayloadKeepsLedgerRowsAndIsNotASuccess() {
        val snap = parseDesktopSessions(
            parse("""{"sessions":[{"key":"k"}],"ok":false,"degraded":true,"error":"读取会话数据库失败: boom"}"""),
            1L,
        )
        assertTrue(snap.shapeKnown)
        assertEquals(1, snap.rows.size)
        assertEquals(false, snap.payloadOk)
        assertEquals(true, snap.degraded)
        assertEquals("读取会话数据库失败: boom", snap.error)

        val line = desktopSessionsSyncLine(RpcPhase.READY, snap, 0L)
        assertTrue(line, line.contains("降级"))
        assertTrue(line, line.contains("从未成功过"))
        assertFalse(line, line.contains("已回读"))
        assertFalse(line, line.contains("已同步"))
        assertFalse(line, line.contains("在线"))
    }

    // ---------- 诚实口径 ----------

    @Test fun rowsAreHiddenUnlessChannelIsReady() {
        assertTrue(desktopSessionsVisible(RpcPhase.READY))
        for (phase in listOf(RpcPhase.IDLE, RpcPhase.CONNECTING, RpcPhase.RPC_UNAUTHORIZED, RpcPhase.UNREACHABLE)) {
            assertFalse("通道 ${phase.label()} 时不得渲染桌面会话行", desktopSessionsVisible(phase))
        }
    }

    @Test fun syncLineNeverClaimsOnlineOrSyncedWithoutReceipt() {
        val ok = parseDesktopSessions(parse("""{"sessions":[],"ok":true}"""), 1_700_000_000_000L)
        val ready = desktopSessionsSyncLine(RpcPhase.READY, ok, 1_700_000_000_000L)
        assertTrue(ready, ready.contains("已回读"))

        for (phase in listOf(RpcPhase.IDLE, RpcPhase.CONNECTING, RpcPhase.RPC_UNAUTHORIZED, RpcPhase.UNREACHABLE)) {
            val text = desktopSessionsSyncLine(phase, ok, 1_700_000_000_000L)
            assertFalse(text, text.contains("已回读"))
            assertFalse(text, text.contains("已同步"))
            assertFalse(text, text.contains("在线"))
            assertTrue(text, text.contains(phase.label()))
            assertTrue(text, text.contains("最近一次成功回执"))
        }
        val never = desktopSessionsSyncLine(RpcPhase.READY, null, 0L)
        assertTrue(never, never.contains("尚未取得"))
        assertTrue(never, never.contains("从未成功过"))
    }

    @Test fun statusVocabulariesAreNotConflated() {
        // 列表行的回合终态与回执终态是两套词表，不许互相冒充。
        assertEquals("中断", desktopTurnTerminalLabel("interrupted"))
        assertEquals("已验证", desktopReceiptTerminalLabel("verified"))
        assertEquals("人工接受（未验证）", desktopReceiptTerminalLabel("accepted_unverified"))
        assertEquals("未验证", desktopReceiptTerminalLabel("unverified"))
        assertEquals("未知（桌面未给出终态）", desktopReceiptTerminalLabel(null))
        assertEquals("未知（桌面未给出终态）", desktopTurnTerminalLabel(null))
        assertTrue("回合终态词表不得认回执词", desktopTurnTerminalLabel("verified").contains("未识别"))
        assertTrue("回执终态词表不得认回合词", desktopReceiptTerminalLabel("interrupted").contains("未识别"))

        assertEquals("未知（桌面未上报运行态）", desktopRunStatusLabel(null))
        assertEquals("运行中", desktopRunStatusLabel("running"))
        assertEquals("空闲", desktopRunStatusLabel("idle"))
        assertTrue("未知取值原样回显", desktopRunStatusLabel("weird").contains("weird"))
        assertEquals("未验证", desktopVerificationLabel("unverified"))
        assertEquals("未交付", desktopDeliveryLabel("not_delivered"))
        assertEquals("未知（桌面未上报）", desktopDeliveryLabel(null))
    }

    // ---------- sessions.get / sessions.timeline / task.receipt ----------

    @Test fun sessionMetaRequiresARecognizableSessionObject() {
        assertNull(parseDesktopSessionMeta(parse("""{"ok":true}""")))
        assertNull(parseDesktopSessionMeta(parse("""{"session":"x"}""")))
        val meta = parseDesktopSessionMeta(
            parse("""{"ok":true,"session":{"key":"k","title":"T","surface":"cli","messageCount":3,"createdAt":1765600000000,"updatedAt":1765700000000,"status":"idle","projectPath":null}}"""),
        )
        assertNotNull(meta)
        assertEquals("k", meta!!.key)
        assertEquals("T", meta.title)
        assertEquals("cli", meta.surface)
        assertEquals(3, meta.messageCount)
        assertEquals(1765600000000L, meta.createdAtMs)
        assertEquals("idle", meta.runStatus)
        assertNull(meta.projectPath)
    }

    @Test fun timelineAndReceiptParsersReportUnknownsInsteadOfGuessing() {
        assertNull("没有 events 数组就认不出时间轴", parseDesktopTimeline(parse("""{"ok":true}""")))
        val tl = parseDesktopTimeline(
            parse(
                """{"ok":true,"session":"k","totals":{"events":2},"scopeTotals":{"returned":1,"truncated":false},
                   "events":[{"kind":"tool","lane":"tool","status":"ok","label":"ls","ts":1765700000000,"source":"db"}],
                   "capabilities":{"view":true,"revert":false,"rerun":false,"rerunReason":"没有执行器"},
                   "sources":{"eventBus":"gateway EventBus（有界内存，最近 2000 条）","busEvents":0},"empty":false}""",
            ),
        )
        assertNotNull(tl)
        assertTrue(tl!!.shapeKnown)
        assertEquals(2, tl.totalEvents)
        assertEquals(1, tl.scopeReturned)
        assertEquals(false, tl.scopeTruncated)
        assertEquals(false, tl.rerun)
        assertEquals("没有执行器", tl.rerunReason)
        assertEquals(false, tl.empty)
        assertEquals(1, tl.events.size)
        assertEquals("tool", tl.events[0].kind)
        assertEquals(1765700000000L, tl.events[0].tsMs)

        // 回执：没有 terminalStatus 就认不出这是回执，不得当成「已交付」。
        assertNull(parseDesktopReceipt(parse("""{"ok":true,"delivery":{"status":"delivered"}}""")))
        val rc = parseDesktopReceipt(
            parse(
                """{"ok":true,"session":{"key":"k"},"scope":{"degraded":true,"note":"未提供时间窗"},
                   "counts":{"toolCalls":2,"toolFailures":1},"delivery":{"status":"not_delivered"},
                   "terminalStatus":"unverified","verification":{"status":"unverified","passedChecks":0,"totalChecks":0},
                   "unattested":[{"code":"no_verification"},{"code":"no_deliverables"}]}""",
            ),
        )
        assertNotNull(rc)
        assertEquals("unverified", rc!!.terminalStatus)
        assertEquals("not_delivered", rc.deliveryStatus)
        assertEquals("unverified", rc.verificationStatus)
        assertEquals(0, rc.passedChecks)
        assertEquals(0, rc.totalChecks)
        assertEquals(true, rc.scopeDegraded)
        assertEquals(2, rc.counts!!.toolCalls)
        assertEquals(1, rc.counts!!.toolFailures)
        assertNull("未上报的计数不得补 0", rc.counts!!.artifacts)
        assertEquals(listOf("no_verification", "no_deliverables"), rc.unattested)

        val bare = parseDesktopReceipt(parse("""{"terminalStatus":"unverified"}"""))
        assertNotNull(bare)
        assertNull("未证实项缺失 = 未知，不得写成「无」", bare!!.unattested)
        assertNull(bare.deliveryStatus)
        assertNull(bare.verificationStatus)
        assertNull(bare.counts)
    }

    @Test fun payloadFailureAndReadSourceSeparateTheFourOutcomes() {
        assertNull(desktopPayloadFailure(parse("""{"ok":true}""")))
        assertNull("缺 ok 字段按成功处理（与 core ok_frame 同口径）", desktopPayloadFailure(parse("""{"total":1}""")))
        assertEquals(
            "session.not_found" to "会话不存在",
            desktopPayloadFailure(parse("""{"ok":false,"error":"会话不存在","code":"session.not_found"}""")),
        )

        val parseMeta: (JVal) -> DesktopSessionMeta? = { parseDesktopSessionMeta(it) }
        assertTrue(
            "形状未知必须落 Failed，不得当成已读",
            desktopReadSource(RpcResult.Ok(parse("""{"ok":true}""")), parseMeta) is DesktopRead.Failed,
        )
        assertTrue(
            "payload 自报 ok:false 必须落 Failed",
            desktopReadSource(RpcResult.Ok(parse("""{"ok":false,"code":"X","error":"y"}""")), parseMeta) is DesktopRead.Failed,
        )
        assertTrue(
            desktopReadSource(RpcResult.Ok(parse("""{"ok":true,"session":{"key":"k"}}""")), parseMeta) is DesktopRead.Ok,
        )
        val scope = desktopReadSource(RpcResult.ServerError("SCOPE_MISSING", "denied", JVal.EMPTY_OBJ), parseMeta)
        assertEquals("SCOPE_MISSING", (scope as DesktopRead.Failed).code)
        assertEquals("UNAUTHORIZED", (desktopReadSource(RpcResult.AuthRejected, parseMeta) as DesktopRead.Failed).code)
        assertEquals("UNREACHABLE", (desktopReadSource(RpcResult.Unreachable, parseMeta) as DesktopRead.Failed).code)
    }

    // ---------- 分区本身的静态守卫（与 StateHonestyTest 同一口径） ----------

    @Test fun sectionIsLabelledReadOnlyAndGatedByPhase() {
        val root = listOf(
            File("src/main/java/app/marguerite/phone"),
            File("mobile/android/src/main/java/app/marguerite/phone"),
        ).firstOrNull { it.isDirectory }
        assertTrue("找不到源码根（工作目录 ${File(".").absolutePath}）", root != null)
        val tasks = File(root!!, "ui/Tasks.kt")
        assertTrue("找不到 ui/Tasks.kt", tasks.isFile)
        val text = tasks.readText(Charsets.UTF_8)
        assertTrue("分区必须明确标注为「桌面会话 · 只读」", text.contains("桌面会话 · 只读"))
        assertTrue("分区必须真的挂在既有任务页里", text.contains("DesktopSessionsSection(model, nav)"))
        assertTrue("行渲染必须走相位闸门", text.contains("if (!rowsVisible)"))
        assertTrue("闸门必须来自 desktopSessionsVisible(rpc.phase)", text.contains("desktopSessionsVisible(rpc.phase)"))
        assertTrue("必须给出真实重试入口", text.contains("重试"))
        assertTrue("必须调用真实回读方法", text.contains("rpc.refreshDesktopSessions()"))
        assertTrue("必须能回读单个会话详情", text.contains("rpc.loadDesktopSessionDetail("))
        val section = text.substringAfter("fun DesktopSessionsSection").substringBefore("fun DesktopSessionsBlocked")
        assertFalse("分区不得把桌面会话写成已同步到桌面", section.contains("已同步到桌面"))
        assertFalse("分区不得凭旧回包断言在线", section.contains("在线"))

        val rpc = File(root, "Rpc.kt").readText(Charsets.UTF_8)
        assertTrue("通道断开时必须作废桌面会话状态", rpc.contains("desktopSessions = null"))
        assertTrue("重新配对 / 撤销后必须清空桌面会话状态", rpc.contains("desktopSessionsLastSuccess = 0L"))
    }
}
