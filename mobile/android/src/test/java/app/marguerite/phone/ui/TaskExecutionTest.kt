package app.marguerite.phone.ui

import android.content.Context
import app.marguerite.phone.Status
import app.marguerite.phone.Task
import app.marguerite.phone.reminders.ReminderScheduler
import app.marguerite.phone.reminders.ReminderStore
import app.marguerite.phone.reminders.ReminderTrigger
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import java.io.File

/**
 * S6 执行结果可见 + 批量逐项结果（本机侧）。
 *
 * 判据：
 * 1. 「已跳过」必须与「已完成」可区分（借鉴 Airflow：skipped ≠ success）；
 * 2. 不可得的证据必须显示「未知」，不得补 0、不得编造；
 * 3. 失败必须带原因；
 * 4. 批量操作逐项给结果：部分失败时成功的项保留，失败项带原因，绝不整批失败。
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class TaskExecutionTest {
    private val nowMs = 1_700_000_000_000L

    private fun task(
        id: String = "t1",
        status: String = Status.TODO,
        due: Long = 0L,
        reminded: Boolean = false,
    ) = Task(id, "任务 $id", "", status, due, emptyList(), "", nowMs - 1_000L, reminded)

    private fun evidence(
        readable: Boolean = true,
        armed: Boolean = false,
        firedAtMs: Long = 0L,
        shown: Boolean? = null,
        failureReason: String = "",
    ) = ExecutionEvidence(readable, armed, firedAtMs, shown, failureReason)

    private fun context(): Context = RuntimeEnvironment.getApplication()

    private fun clearReminderPrefs() {
        context().getSharedPreferences(ReminderStore.PREFS, Context.MODE_PRIVATE).edit().clear().commit()
        context().getSharedPreferences("a4_reminder_delivery", Context.MODE_PRIVATE).edit().clear().commit()
    }

    private fun sourceText(rel: String): String {
        val root = listOf(
            File("src/main/java/app/marguerite/phone"),
            File("mobile/android/src/main/java/app/marguerite/phone"),
        ).firstOrNull { it.isDirectory }
        assertTrue("找不到源码根（工作目录 ${File(".").absolutePath}）", root != null)
        val file = File(root!!, rel)
        assertTrue("找不到源码 $rel", file.isFile)
        return file.readText(Charsets.UTF_8)
    }

    // ── 状态可区分：已跳过 ≠ 已完成 ───────────────────────────────────────────

    @Test fun skippedIsNeverRenderedAsDone() {
        val state = executionStateOf(
            ExecutionInput(Status.TODO, nowMs - 60_000L),
            evidence(armed = false),
            nowMs,
        )
        assertEquals(ExecutionState.Skipped, state)
        assertEquals("已跳过", executionStateLabel(state))
        assertNotEquals(executionStateLabel(ExecutionState.Done), executionStateLabel(state))
        assertTrue(
            "跳过必须明说它不算完成：${executionStateDetail(state)}",
            executionStateDetail(state).contains("不算完成"),
        )
    }

    @Test fun doneOnlyForRealCompletionSignals() {
        assertEquals(
            ExecutionState.Done,
            executionStateOf(ExecutionInput(Status.DONE, 0L), evidence(), nowMs),
        )
        assertEquals(
            ExecutionState.Done,
            executionStateOf(ExecutionInput(Status.TODO, nowMs - 60_000L), evidence(armed = true, firedAtMs = nowMs - 30_000L, shown = true), nowMs),
        )
        // 没有真实完成信号的一律不得显示「已完成」。
        assertNotEquals(
            ExecutionState.Done,
            executionStateOf(ExecutionInput(Status.TODO, nowMs + 60_000L), evidence(armed = true), nowMs),
        )
        assertNotEquals(
            ExecutionState.Done,
            executionStateOf(ExecutionInput(Status.TODO, 0L), evidence(), nowMs),
        )
    }

    @Test fun disabledReminderThatNeverFiredIsSkippedNotDone() {
        val state = executionStateOf(ExecutionInput(null, nowMs + 60_000L, enabled = false), evidence(armed = true), nowMs)
        assertEquals(ExecutionState.Skipped, state)
        assertNotEquals(ExecutionState.Done, state)
    }

    // ── 失败必须带原因 ────────────────────────────────────────────────────────

    @Test fun failureAlwaysCarriesARealReason() {
        val rejected = executionStateOf(
            ExecutionInput(Status.TODO, nowMs + 60_000L),
            evidence(armed = true, failureReason = "系统拒绝设置闹钟"),
            nowMs,
        )
        assertTrue(rejected is ExecutionState.Failed)
        assertEquals("系统拒绝设置闹钟", (rejected as ExecutionState.Failed).reason)
        assertEquals("失败", executionStateLabel(rejected))
        assertTrue(executionStateDetail(rejected).contains("系统拒绝设置闹钟"))

        val notShown = executionStateOf(
            ExecutionInput(Status.TODO, nowMs - 60_000L),
            evidence(armed = true, firedAtMs = nowMs - 30_000L, shown = false),
            nowMs,
        ) as ExecutionState.Failed
        assertTrue("通知没展示出来必须写明原因：${notShown.reason}", notShown.reason.contains("通知"))

        val blocked = executionStateOf(ExecutionInput(Status.BLOCKED, 0L), evidence(), nowMs) as ExecutionState.Failed
        assertTrue("没有记录原因时必须如实说明：${blocked.reason}", blocked.reason.contains("没有记录"))

        // 真实失败记录不得被「已完成」盖住。
        val doneButFailed = executionStateOf(
            ExecutionInput(Status.DONE, 0L),
            evidence(failureReason = "重排被拒：接收器已禁用"),
            nowMs,
        )
        assertTrue("真实失败记录不得被已完成盖住", doneButFailed is ExecutionState.Failed)
    }

    // ── 不可得 = 未知，不得补 0 / 不得编造 ───────────────────────────────────

    @Test fun unreadableEvidenceIsUnknownAndNeverZero() {
        val state = executionStateOf(
            ExecutionInput(Status.TODO, nowMs - 60_000L),
            evidence(readable = false, armed = true),
            nowMs,
        )
        assertEquals(ExecutionState.Unknown, state)
        assertEquals("未知", executionStateLabel(state))
        assertFalse("未知不得渲染成 0：${executionStateLabel(state)}", executionStateLabel(state).contains("0"))
        assertNotEquals(ExecutionState.Skipped, state)
        assertNotEquals(ExecutionState.Done, state)
        assertNotEquals(ExecutionState.Failed::class, state::class)
    }

    @Test fun armedButWithoutFireRecordPastDueStaysUnknown() {
        val state = executionStateOf(
            ExecutionInput(Status.TODO, nowMs - 60_000L),
            evidence(armed = true, firedAtMs = 0L),
            nowMs,
        )
        assertEquals("排上过但本机没有触发记录：不得编造响没响", ExecutionState.Unknown, state)
    }

    @Test fun firedWithoutVisibilityStaysUnknown() {
        val state = executionStateOf(
            ExecutionInput(Status.TODO, nowMs - 60_000L),
            evidence(armed = true, firedAtMs = nowMs - 30_000L, shown = null),
            nowMs,
        )
        assertEquals("可见性不可得必须未知，不得补成完成或失败", ExecutionState.Unknown, state)
    }

    @Test fun overviewKeepsUnknownOutOfEveryOtherBucket() {
        val line = executionOverviewLine(
            listOf(ExecutionState.Done, ExecutionState.Done, ExecutionState.Unknown, ExecutionState.Skipped),
        )
        assertTrue(line, line.contains("已完成 2"))
        assertTrue(line, line.contains("未知 1"))
        assertTrue(line, line.contains("已跳过 1"))
        assertTrue("未知项必须写明不计入完成或失败：$line", line.contains("不计入完成或失败"))
    }

    @Test fun emptyOverviewIsNotAFakeZero() {
        assertEquals("本机没有可统计的条目。", executionOverviewLine(emptyList()))
    }

    // ── 六态互斥可区分 ────────────────────────────────────────────────────────

    @Test fun allSixStatesHaveDistinctLabelsAndHonestDetails() {
        val states = listOf(
            ExecutionState.Running,
            ExecutionState.Done,
            ExecutionState.Failed("原因"),
            ExecutionState.Skipped,
            ExecutionState.AwaitingConfirmation,
            ExecutionState.Unknown,
        )
        assertEquals(6, states.size)
        assertEquals(6, states.map { executionStateLabel(it) }.toSet().size)
        states.forEach { state ->
            assertTrue("${state::class.simpleName} 的说明不能为空", executionStateDetail(state).isNotBlank())
        }
    }

    @Test fun runningAndAwaitingConfirmationAreReachable() {
        assertEquals(
            ExecutionState.Running,
            executionStateOf(ExecutionInput(Status.TODO, nowMs + 60_000L), evidence(armed = true), nowMs),
        )
        assertEquals(
            ExecutionState.Running,
            executionStateOf(ExecutionInput(Status.DOING, 0L), evidence(), nowMs),
        )
        assertEquals(
            ExecutionState.AwaitingConfirmation,
            executionStateOf(ExecutionInput(Status.TODO, nowMs + 60_000L), evidence(armed = false), nowMs),
        )
        assertEquals(
            ExecutionState.AwaitingConfirmation,
            executionStateOf(ExecutionInput(Status.TODO, 0L), evidence(), nowMs),
        )
    }

    // ── 批量：逐项给结果，不整批失败 ─────────────────────────────────────────

    @Test fun batchKeepsSuccessesAndReportsReasonsWhenSomeItemsFail() {
        val ids = listOf("a", "b", "c", "d")
        val report = runBatch(
            items = ids,
            idOf = { it },
            labelOf = { "条目 $it" },
            attempt = { id ->
                when (id) {
                    "a" -> BatchItemResult.Ok(id, "条目 $id", "已排")
                    "b" -> BatchItemResult.Failed(id, "条目 $id", "提醒时刻已过，未自动补排")
                    "c" -> BatchItemResult.Ok(id, "条目 $id", "已排")
                    else -> throw IllegalStateException("这一条抛错")
                }
            },
        )
        assertEquals("每一项都必须被尝试", 4, report.results.size)
        assertEquals(listOf("a", "c"), report.succeeded.map { it.id })
        assertEquals(listOf("b", "d"), report.failed.map { it.id })
        assertTrue(report.failed.all { it.reason.isNotBlank() })
        assertTrue(
            "抛错的项必须如实记成失败并带原因：${report.failed.last().reason}",
            report.failed.last().reason.contains("IllegalStateException"),
        )
        // 成功的项不得被失败项带走。
        assertEquals(listOf("a", "c"), report.results.filterIsInstance<BatchItemResult.Ok>().map { it.id })
    }

    @Test fun batchUnknownItemIsNeitherSuccessNorFailure() {
        val report = runBatch(
            items = listOf("a", "b"),
            idOf = { it },
            labelOf = { it },
            attempt = { id ->
                if (id == "a") BatchItemResult.Ok(id, id, "已排")
                else BatchItemResult.Unknown(id, id, "读不到投递记录")
            },
        )
        assertEquals(listOf("a"), report.succeeded.map { it.id })
        assertEquals(emptyList<String>(), report.failed.map { it.id })
        assertEquals(listOf("b"), report.unknown.map { it.id })
        val line = report.summaryLine()
        assertTrue(line, line.contains("成功 1 项"))
        assertTrue(line, line.contains("未知 1 项"))
        assertTrue(line, line.contains("不计入成功或失败"))
    }

    @Test fun batchSummaryNeverHidesFailures() {
        val report = runBatch(
            items = listOf("a", "b"),
            idOf = { it },
            labelOf = { it },
            attempt = { id -> if (id == "a") BatchItemResult.Ok(id, id, "已排") else BatchItemResult.Failed(id, id, "系统拒绝") },
        )
        val line = report.summaryLine()
        assertTrue(line, line.contains("失败 1 项"))
        assertTrue(line, line.contains("成功的项已保留"))
    }

    @Test fun batchIdsComeFromTheRequestedItem() {
        val report = runBatch(
            items = listOf("real"),
            idOf = { it },
            labelOf = { "真实条目" },
            attempt = { BatchItemResult.Ok("说谎的 id", "说谎的标签", "已排") },
        )
        assertEquals("real", report.results.single().id)
        assertEquals("真实条目", report.results.single().label)
    }

    // ── 真实批量排提醒：部分失败时成功项保留 ─────────────────────────────────

    @Test fun batchArmRemindersKeepsAcceptedItemsAndExplainsRejectedOnes() {
        clearReminderPrefs()
        val past = task("past", Status.TODO, nowMs - 60_000L)
        val futureA = task("future-a", Status.TODO, nowMs + 600_000L)
        val futureB = task("future-b", Status.TODO, nowMs + 900_000L)
        val report = armTaskReminders(context(), listOf(past, futureA, futureB), remindersEnabled = true, nowMs = nowMs)

        assertEquals(3, report.results.size)
        assertEquals(listOf("future-a", "future-b"), report.succeeded.map { it.id })
        assertEquals(listOf("past"), report.failed.map { it.id })
        assertTrue(
            "被拒项必须带真实原因：${report.failed.single().reason}",
            report.failed.single().reason.isNotBlank(),
        )
        // 成功项必须真的落在本机台账里，失败项不得留下假记录。
        val stored = ReminderStore(context()).all().map { it.id }.toSet()
        assertTrue("成功的项必须保留本机记录：$stored", stored.contains("task:future-a"))
        assertTrue("成功的项必须保留本机记录：$stored", stored.contains("task:future-b"))
        assertFalse("失败项不得留下本机记录：$stored", stored.contains("task:past"))
        listOf("task:past", "task:future-a", "task:future-b").forEach { ReminderScheduler.cancel(context(), it) }
        clearReminderPrefs()
    }

    @Test fun batchArmReportsPerItemReasonWhenReminderSwitchIsOff() {
        clearReminderPrefs()
        val future = task("switch-off", Status.TODO, nowMs + 600_000L)
        val report = armTaskReminders(context(), listOf(future), remindersEnabled = false, nowMs = nowMs)
        assertEquals(1, report.results.size)
        assertTrue(report.results.single() is BatchItemResult.Failed)
        assertTrue(report.failed.single().reason.contains("开关"))
        assertTrue("开关关着就不得留下假排期", ReminderStore(context()).all().isEmpty())
        clearReminderPrefs()
    }

    // ── 证据读取：只读既有台账 ───────────────────────────────────────────────

    @Test fun evidenceReaderPicksUpRealDeliveryRecords() {
        clearReminderPrefs()
        val id = "task:reader"
        val delivery = context().getSharedPreferences("a4_reminder_delivery", Context.MODE_PRIVATE)
        delivery.edit()
            .putLong("last_fire_$id", nowMs - 30_000L)
            .putBoolean("last_shown_$id", true)
            .commit()
        val armed = taskExecutionEvidence(context(), task("reader", Status.TODO, nowMs + 600_000L, reminded = true))
        assertTrue(armed.readable)
        assertTrue(armed.armed)
        assertEquals(nowMs - 30_000L, armed.firedAtMs)
        assertTrue("可见性必须读到真实记录", armed.shown == true)
        assertEquals("", armed.failureReason)

        delivery.edit().putString("last_rearm_error_$id", "接收器已被禁用").commit()
        val failed = taskExecutionEvidence(context(), task("reader", Status.TODO, nowMs + 600_000L, reminded = true))
        assertEquals("接收器已被禁用", failed.failureReason)
        clearReminderPrefs()
    }

    @Test fun unreadableLedgerIsUnknownNotAnEmptySchedule() {
        clearReminderPrefs()
        val ledger = context().getSharedPreferences(ReminderStore.PREFS, Context.MODE_PRIVATE)
        ledger.edit().putString("records", """[{"id":"broken","kind":"unknown","value":1}]""").commit()
        // ReminderStore 把损坏原文备份后返回空集；那不是「没有提醒」，是读不到。
        assertTrue(ReminderStore(context()).all().isEmpty())
        val evidence = taskExecutionEvidence(context(), task("ledger", Status.TODO, nowMs + 600_000L, reminded = true))
        assertFalse("损坏台账必须判为不可读", evidence.readable)
        assertEquals(
            ExecutionState.Unknown,
            taskExecutionState(task("ledger", Status.TODO, nowMs + 600_000L, reminded = true), evidence, nowMs),
        )
        clearReminderPrefs()
    }

    @Test fun deliveryKeysStayAlignedWithTheWriter() {
        val scheduler = sourceText("reminders/ReminderScheduler.kt")
        listOf("last_fire_\$id", "last_shown_\$id", "last_error_\$id", "last_rearm_error_\$id").forEach { key ->
            assertTrue("读取侧用的键 $key 必须仍由 ReminderScheduler 写入", scheduler.contains(key))
        }
        assertTrue(scheduler.contains("\"a4_reminder_delivery\""))
        // 读取侧用的损坏标记是 records.corrupt：它必须仍由 KEY="records" 派生而来。
        val store = sourceText("reminders/ReminderStore.kt")
        assertTrue("损坏标记必须由 KEY=records 派生", store.contains("private const val KEY = \"records\""))
        assertTrue("损坏标记必须写成 \$KEY.corrupt", store.contains("\"\$KEY.corrupt\""))
    }

    @Test fun taskEvidenceTreatsLedgerRecordAsArmedEvenWithoutTaskFlag() {
        clearReminderPrefs()
        val id = ReminderScheduler.TASK_ID_PREFIX + "flagless"
        ReminderStore(context()).upsert(
            app.marguerite.phone.reminders.ReminderRecord(
                id = id,
                title = "已排过",
                message = "已排过",
                trigger = ReminderTrigger.At(nowMs + 600_000L),
                createdAtMs = nowMs,
                nextFireMs = nowMs + 600_000L,
            ),
        )
        val evidence = taskExecutionEvidence(context(), task("flagless", Status.TODO, nowMs + 600_000L, reminded = false))
        assertTrue("台账里有记录就必须算排上过", evidence.armed)
        clearReminderPrefs()
    }
}
