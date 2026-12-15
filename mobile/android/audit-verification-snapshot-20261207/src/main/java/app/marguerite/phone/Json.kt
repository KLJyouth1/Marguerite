package app.marguerite.phone

/**
 * 极简纯 Kotlin JSON 解析 / 序列化（无 Android/org.json 依赖，可在 JVM 单测里直接跑）。
 *
 * 为什么不用 org.json：`testOptions.unitTests.returnDefaultValues = true` 下，
 * 单元测试里的 org.json 只是桩值，解析不了报文——RPC 通道必须能在 JVM 测试里
 * 对真实帧做断言，所以协议层用本文件解析。UI 旧数据仍走 org.json，不动。
 */
sealed class JVal {
    data class JStr(val v: String) : JVal()
    data class JNum(val v: Double) : JVal()
    data class JBool(val v: Boolean) : JVal()
    object JNull : JVal()
    data class JArr(val items: List<JVal>) : JVal()
    data class JObj(val fields: Map<String, JVal>) : JVal()

    private fun field(key: String): JVal? = (this as? JObj)?.fields?.get(key)
    fun str(key: String, def: String = ""): String = field(key)?.asStr() ?: def
    fun bool(key: String, def: Boolean = false): Boolean = field(key)?.asBool() ?: def
    fun int(key: String, def: Int? = null): Int? = field(key)?.asDouble()?.let { it.toInt() } ?: def
    fun lng(key: String, def: Long? = null): Long? = field(key)?.asDouble()?.let { it.toLong() } ?: def
    fun arr(key: String): List<JVal> = when (this) {
        is JArr -> items
        is JObj -> (field(key) as? JArr)?.items ?: emptyList()
        else -> emptyList()
    }
    fun obj(key: String? = null): JObj? = if (key == null) this as? JObj else field(key) as? JObj
    fun has(key: String): Boolean = field(key) != null
    fun opt(key: String): JVal? = field(key)

    fun asStr(): String? = (this as? JStr)?.v
    fun asBool(): Boolean? = (this as? JBool)?.v
    fun asDouble(): Double? = (this as? JNum)?.v
    fun asInt(): Int? = (this as? JNum)?.let { it.v.toInt() }
    fun asLong(): Long? = (this as? JNum)?.let { it.v.toLong() }
    fun asList(): List<JVal>? = (this as? JArr)?.items
    fun asObj(): JObj? = this as? JObj

    /** 数字字段可能被服务端写成字符串，取值时两者都收。 */
    fun intLoose(key: String): Int? = when (val v = field(key)) {
        is JNum -> v.v.toInt()
        is JStr -> v.v.trim().toIntOrNull()
        else -> null
    }

    companion object {
        val EMPTY_OBJ = JObj(emptyMap())
        fun str(v: String) = JStr(v)
        fun num(v: Number) = JNum(v.toDouble())
        fun bool(v: Boolean) = JBool(v)
        fun obj(vararg pairs: Pair<String, JVal>) = JObj(pairs.toMap())
        fun arr(items: List<JVal>) = JArr(items)
        fun objStr(vararg pairs: Pair<String, String>) = JObj(pairs.map { it.first to JStr(it.second) }.toMap())
        fun objBool(vararg pairs: Pair<String, Boolean>) = JObj(pairs.map { it.first to JBool(it.second) }.toMap())
    }
}

class JsonParseException(msg: String) : IllegalArgumentException(msg)

object Json {
    /** 解析失败抛 [JsonParseException]。 */
    fun parse(text: String): JVal {
        val p = Parser(text)
        p.skipWs()
        val v = p.value()
        p.skipWs()
        if (!p.eof()) throw JsonParseException("trailing characters at ${p.pos}")
        return v
    }

    fun parseOrNull(text: String): JVal? = try { parse(text) } catch (e: Exception) { null }

    /** 最小 writer（够拼 RPC 帧；键序按插入序）。 */
    fun write(v: JVal): String = buildString { writeVal(this, v) }

    private fun writeVal(sb: StringBuilder, v: JVal) {
        when (v) {
            is JVal.JStr -> writeString(sb, v.v)
            is JVal.JNum -> {
                val l = v.v.toLong()
                if (l.toDouble() == v.v) sb.append(l) else sb.append(v.v)
            }
            is JVal.JBool -> sb.append(if (v.v) "true" else "false")
            is JVal.JNull -> sb.append("null")
            is JVal.JArr -> {
                sb.append('[')
                v.items.forEachIndexed { i, it -> if (i > 0) sb.append(','); writeVal(sb, it) }
                sb.append(']')
            }
            is JVal.JObj -> {
                sb.append('{')
                v.fields.entries.forEachIndexed { i, e ->
                    if (i > 0) sb.append(',')
                    writeString(sb, e.key); sb.append(':'); writeVal(sb, e.value)
                }
                sb.append('}')
            }
        }
    }

    private fun writeString(sb: StringBuilder, s: String) {
        sb.append('"')
        for (c in s) when (c) {
            '"' -> sb.append("\\\"")
            '\\' -> sb.append("\\\\")
            '\n' -> sb.append("\\n")
            '\r' -> sb.append("\\r")
            '\t' -> sb.append("\\t")
            else -> if (c < ' ') sb.append("\\u%04x".format(c.code)) else sb.append(c)
        }
        sb.append('"')
    }

    private class Parser(val src: String) {
        var pos = 0
        fun eof(): Boolean = pos >= src.length
        fun skipWs() {
            while (!eof() && (src[pos] == ' ' || src[pos] == '\t' || src[pos] == '\n' || src[pos] == '\r')) pos++
        }

        fun value(): JVal {
            if (eof()) throw JsonParseException("unexpected end of input")
            return when (val c = src[pos]) {
                '{' -> objVal()
                '[' -> arrVal()
                '"' -> JVal.JStr(stringVal())
                't' -> lit("true", JVal.JBool(true))
                'f' -> lit("false", JVal.JBool(false))
                'n' -> lit("null", JVal.JNull)
                else -> if (c == '-' || c.isDigit()) numVal() else throw JsonParseException("unexpected '$c' at $pos")
            }
        }

        private fun lit(word: String, v: JVal): JVal {
            if (!src.startsWith(word, pos)) throw JsonParseException("bad literal at $pos")
            pos += word.length
            return v
        }

        private fun numVal(): JVal {
            val start = pos
            if (!eof() && src[pos] == '-') pos++
            while (!eof() && src[pos].isDigit()) pos++
            if (!eof() && src[pos] == '.') {
                pos++
                while (!eof() && src[pos].isDigit()) pos++
            }
            if (!eof() && (src[pos] == 'e' || src[pos] == 'E')) {
                pos++
                if (!eof() && (src[pos] == '+' || src[pos] == '-')) pos++
                while (!eof() && src[pos].isDigit()) pos++
            }
            val raw = src.substring(start, pos)
            val d = raw.toDoubleOrNull() ?: throw JsonParseException("bad number '$raw' at $start")
            return JVal.JNum(d)
        }

        private fun stringVal(): String {
            if (eof() || src[pos] != '"') throw JsonParseException("expected string at $pos")
            pos++
            val sb = StringBuilder()
            while (true) {
                if (eof()) throw JsonParseException("unterminated string")
                val c = src[pos++]
                if (c == '"') return sb.toString()
                if (c != '\\') { sb.append(c); continue }
                if (eof()) throw JsonParseException("bad escape")
                sb.append(unescape(src[pos++]))
            }
        }

        private fun unescape(e: Char): Char = when (e) {
            'b' -> Char(8)
            'f' -> Char(12)
            'n' -> Char(10)
            'r' -> Char(13)
            't' -> Char(9)
            'u' -> hex4()
            else -> e
        }

        private fun hex4(): Char {
            if (pos + 4 > src.length) throw JsonParseException("bad \\u escape at $pos")
            val raw = src.substring(pos, pos + 4)
            val code = raw.toIntOrNull(16) ?: throw JsonParseException("bad \\u escape '$raw'")
            pos += 4
            return code.toChar()
        }

        private fun objVal(): JVal {
            pos++ // '{'
            val map = LinkedHashMap<String, JVal>()
            skipWs()
            if (!eof() && src[pos] == '}') { pos++; return JVal.JObj(map) }
            while (true) {
                skipWs()
                val key = stringVal()
                skipWs()
                if (eof() || src[pos] != ':') throw JsonParseException("expected ':' at $pos")
                pos++
                skipWs()
                map[key] = value()
                skipWs()
                if (eof()) throw JsonParseException("unterminated object")
                when (src[pos++]) {
                    ',' -> continue
                    '}' -> return JVal.JObj(map)
                    else -> throw JsonParseException("expected ',' or '}' at ${pos - 1}")
                }
            }
        }

        private fun arrVal(): JVal {
            pos++ // '['
            val items = ArrayList<JVal>()
            skipWs()
            if (!eof() && src[pos] == ']') { pos++; return JVal.JArr(items) }
            while (true) {
                skipWs()
                items.add(value())
                skipWs()
                if (eof()) throw JsonParseException("unterminated array")
                when (src[pos++]) {
                    ',' -> continue
                    ']' -> return JVal.JArr(items)
                    else -> throw JsonParseException("expected ',' or ']' at ${pos - 1}")
                }
            }
        }
    }
}
