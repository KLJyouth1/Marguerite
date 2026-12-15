package app.marguerite.phone.ui

import android.content.Context
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config

/**
 * 面板显隐与密度档位的持久化（S1 个性化）。
 *
 * 判据：写进 prefs 之后，**重新读一次（模拟重启）必须拿到同一份状态**；
 * 把 [DashboardPrefs.save] 摘掉，本文件必须红。
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class TodayDashboardPrefsTest {
    private fun prefs(name: String) = RuntimeEnvironment.getApplication()
        .getSharedPreferences("dashboard-prefs-$name-${System.nanoTime()}", Context.MODE_PRIVATE)

    @Test fun freshInstallKeepsDefaults() {
        val state = DashboardPrefs.load(prefs("fresh"))
        assertEquals("默认只隐藏与固定卡片重复的快捷动作面板", setOf(TodayPanel.QUICK), state.hidden)
        assertEquals(DashboardDensity.FULL, state.density)
    }

    @Test fun visibilityAndDensitySurviveRestart() {
        val store = prefs("roundtrip")
        val saved = DashboardPrefsState(
            hidden = setOf(TodayPanel.TIMELINE, TodayPanel.DONE),
            density = DashboardDensity.CALM,
        )
        DashboardPrefs.save(store, saved)

        assertTrue("显隐必须真的落盘", store.contains(DashboardPrefs.KEY_HIDDEN))
        assertTrue("密度必须真的落盘", store.contains(DashboardPrefs.KEY_DENSITY))

        val reloaded = DashboardPrefs.load(store)
        assertEquals(saved.hidden, reloaded.hidden)
        assertEquals(saved.density, reloaded.density)
    }

    @Test fun everyChangeCanBeSavedAgain() {
        val store = prefs("mutable")
        var state = DashboardPrefs.load(store)
        state = DashboardPrefs.toggle(state, TodayPanel.QUICK)
        DashboardPrefs.save(store, state)
        assertFalse(TodayPanel.QUICK in DashboardPrefs.load(store).hidden)

        state = DashboardPrefs.withDensity(state, DashboardDensity.CALM)
        DashboardPrefs.save(store, state)
        assertEquals(DashboardDensity.CALM, DashboardPrefs.load(store).density)

        state = DashboardPrefs.toggle(state, TodayPanel.QUICK)
        DashboardPrefs.save(store, state)
        assertTrue(TodayPanel.QUICK in DashboardPrefs.load(store).hidden)
    }

    @Test fun unknownStoredNamesFallBackInsteadOfCrashing() {
        val store = prefs("unknown")
        store.edit()
            .putStringSet(DashboardPrefs.KEY_HIDDEN, setOf("NOT_A_PANEL", "DONE"))
            .putString(DashboardPrefs.KEY_DENSITY, "NOT_A_DENSITY")
            .commit()

        val state = DashboardPrefs.load(store)
        assertEquals("不认识的枚举名必须被忽略，而不是当成「全部隐藏」", setOf(TodayPanel.DONE), state.hidden)
        assertEquals("不认识的密度必须回落默认档", DashboardDensity.FULL, state.density)
    }

    @Test fun hiddenPanelsReallyDisappearFromTheLayout() {
        val store = prefs("layout")
        DashboardPrefs.save(store, DashboardPrefsState(hidden = setOf(TodayPanel.TILES), density = DashboardDensity.FULL))
        val rows = dashboardRows(DashboardPrefs.load(store))
        val rendered = rows.flatMap { row ->
            when (row) {
                is DashRow.Wide -> listOf(row.panel)
                is DashRow.Two -> listOf(row.first, row.second)
            }
        }
        assertFalse("落盘的隐藏面板重启后不得再渲染", rendered.contains(TodayPanel.TILES))
        assertTrue(rendered.contains(TodayPanel.UP_NEXT))
    }
}
