package app.marguerite.phone.ui

import android.content.Context
import android.content.SharedPreferences
import android.os.Build
import androidx.compose.foundation.layout.Column
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Animation
import androidx.compose.material.icons.rounded.Palette
import androidx.compose.material3.ColorScheme
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.dynamicDarkColorScheme
import androidx.compose.material3.dynamicLightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext

/**
 * 个性化层（主题 / 动效 / 取色）的应用内偏好 —— 应用内开关的**单一真源**。
 *
 * 只影响呈现，不改数据：这里没有任何业务状态，只有两个本机偏好。
 * 动效站点一律经 [rememberReduceMotion] 取值，设置行经 [rememberAppearance] 读写同一个实例，
 * 因此「应用内减少动效」只有一条真相路径，不存在第二个开关副本。
 */
object AppearancePrefs {
    /** 与 AppModel 同一份本机偏好文件（MainActivity 用它建 AppModel）。 */
    const val FILE = "marguerite"
    const val KEY_REDUCE_MOTION = "reduceMotion"
    const val KEY_DYNAMIC_COLOR = "dynamicColor"
}

/**
 * 应用内外观偏好：读自本机偏好文件、写回同一份文件。
 * 状态用 Compose 快照持有，所以设置行一改，所有读它的动效站点当场重算（不必重启 APP）。
 */
class AppearanceStore(private val prefs: SharedPreferences) {
    var reduceMotion by mutableStateOf(prefs.getBoolean(AppearancePrefs.KEY_REDUCE_MOTION, false))
        private set
    var dynamicColor by mutableStateOf(prefs.getBoolean(AppearancePrefs.KEY_DYNAMIC_COLOR, false))
        private set

    fun applyReduceMotion(value: Boolean) {
        reduceMotion = value
        prefs.edit().putBoolean(AppearancePrefs.KEY_REDUCE_MOTION, value).apply()
    }

    fun applyDynamicColor(value: Boolean) {
        dynamicColor = value
        prefs.edit().putBoolean(AppearancePrefs.KEY_DYNAMIC_COLOR, value).apply()
    }

    companion object {
        private val lock = Any()
        private var bound: SharedPreferences? = null
        private var instance: AppearanceStore? = null

        /** 同一份本机偏好只给一个实例：写一处、所有读取方看到同一份状态。 */
        fun of(prefs: SharedPreferences): AppearanceStore = synchronized(lock) {
            val current = instance
            if (current != null && bound === prefs) return@synchronized current
            val created = AppearanceStore(prefs)
            bound = prefs
            instance = created
            created
        }

        fun of(context: Context): AppearanceStore =
            of(context.getSharedPreferences(AppearancePrefs.FILE, Context.MODE_PRIVATE))
    }
}

/**
 * 减少动效的**唯一判定**：系统要求减少 ∨ 应用内开关打开。
 *
 * 应用内开关只能「再减少」，永远不能把系统已经关掉的动效改回开启 ——
 * 两个来源里只要有一个要求减少，结果就是减少。
 */
fun resolveReduceMotion(systemRequestsReduce: Boolean, appRequestsReduce: Boolean): Boolean =
    systemRequestsReduce || appRequestsReduce

/**
 * 主题模式 → 是否深色：只有显式「深色 / 浅色」才固定外观，
 * 其余（跟随系统、以及任何未知值）一律跟随系统，不猜。
 */
fun resolveDark(theme: String, systemDark: Boolean): Boolean = when (theme) {
    "dark" -> true
    "light" -> false
    else -> systemDark
}

/** 动态取色只在 Android 12（API 31）及以上可用；更低版本如实显示「不支持」，不假装有。 */
fun dynamicColorSupported(): Boolean = Build.VERSION.SDK_INT >= Build.VERSION_CODES.S

/** 取系统动态配色；系统不支持或读取失败时返回 null，调用方回落到品牌配色（绝不半途崩）。 */
fun dynamicSchemeOrNull(context: Context, dark: Boolean): ColorScheme? {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.S) return null
    return runCatching { if (dark) dynamicDarkColorScheme(context) else dynamicLightColorScheme(context) }.getOrNull()
}

/**
 * 动态取色只允许改写**非品牌**角色；品牌主色（primary 系）与强调色（tertiary）原样保留，
 * 永远由品牌配色说了算 —— 个性化不得把品牌改掉。
 */
fun ColorScheme.withBrandAnchors(brand: ColorScheme): ColorScheme = copy(
    primary = brand.primary,
    onPrimary = brand.onPrimary,
    primaryContainer = brand.primaryContainer,
    onPrimaryContainer = brand.onPrimaryContainer,
    tertiary = brand.tertiary,
    onTertiary = brand.onTertiary,
)

@Composable
fun rememberAppearance(): AppearanceStore {
    val context = LocalContext.current
    return remember(context) { AppearanceStore.of(context) }
}

/**
 * 「外观」设置里的动效 / 取色两行。全部大白话，逐项说明它影响什么；
 * 系统已经要求减少动效时，开关如实显示为已开启且不可再关掉（不能跟系统打架）。
 */
@Composable
fun AppearanceSettingsRows() {
    val mq = LocalMq.current
    val appearance = rememberAppearance()
    val systemReduce = rememberSystemReduceMotion()
    val dynamicSupported = remember { dynamicColorSupported() }
    val reduceOn = resolveReduceMotion(systemReduce, appearance.reduceMotion)
    Column {
        HorizontalDivider(color = mq.line)
        RowAction(
            Icons.Rounded.Animation,
            "减少动效",
            if (systemReduce) "你的手机系统已经要求减少动效，APP 会一直遵守；这里的开关不能再把动效打开。"
            else if (reduceOn) "已关掉界面里一直循环播放的动画（头像、进度环、进场动效）。"
            else "关掉界面里一直循环播放的动画（头像、进度环、进场动效）。",
            { if (!systemReduce) appearance.applyReduceMotion(!appearance.reduceMotion) },
        ) {
            Switch(
                checked = reduceOn,
                onCheckedChange = { if (!systemReduce) appearance.applyReduceMotion(it) },
                enabled = !systemReduce,
                colors = SwitchDefaults.colors(checkedTrackColor = mq.accent, checkedThumbColor = mq.onAccent),
            )
        }
        HorizontalDivider(color = mq.line)
        RowAction(
            Icons.Rounded.Palette,
            "跟随壁纸配色",
            if (dynamicSupported) "让按钮、提示条这些系统控件的颜色跟着你的手机壁纸走；品牌蓝和强调橙不会被改掉。"
            else "你的手机系统不支持（需要 Android 12 及以上），这里无法开启。",
            { if (dynamicSupported) appearance.applyDynamicColor(!appearance.dynamicColor) },
        ) {
            Switch(
                checked = dynamicSupported && appearance.dynamicColor,
                onCheckedChange = { if (dynamicSupported) appearance.applyDynamicColor(it) },
                enabled = dynamicSupported,
                colors = SwitchDefaults.colors(checkedTrackColor = mq.accent, checkedThumbColor = mq.onAccent),
            )
        }
    }
}
