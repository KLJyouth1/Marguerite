package app.marguerite.phone.reminders

import android.content.Context
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class ReminderStoreTest {
    @Test fun corruptRecord_isNotSilentlyDropped_andRawTextIsBackedUp() {
        val context = RuntimeEnvironment.getApplication()
        val store = ReminderStore(context)
        val prefs = context.getSharedPreferences(ReminderStore.PREFS, Context.MODE_PRIVATE)
        prefs.edit().putString("records", """[{"id":"ok","kind":"unknown","value":1}]""").commit()

        assertTrue(store.all().isEmpty())
        assertTrue(prefs.getString("records.corrupt", null)!!.contains("unknown"))
    }

    @Test fun validRecord_roundTripsTriggerAndAnchor() {
        val context = RuntimeEnvironment.getApplication()
        val store = ReminderStore(context)
        prefs(context).edit().clear().commit()
        val record = ReminderRecord("r", "标题", "内容", ReminderTrigger.Every(300), 1000, 2000)
        store.upsert(record)
        assertEquals(listOf(record), store.all())
    }

    private fun prefs(context: Context) = context.getSharedPreferences(ReminderStore.PREFS, Context.MODE_PRIVATE)
}
