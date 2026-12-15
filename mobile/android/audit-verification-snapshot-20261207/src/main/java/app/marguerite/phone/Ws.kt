package app.marguerite.phone

import java.io.EOFException
import java.io.InputStream
import java.io.OutputStream
import java.net.Socket
import java.net.URI
import java.security.SecureRandom
import java.util.Base64
import java.util.concurrent.ConcurrentLinkedQueue
import java.util.concurrent.TimeUnit

/**
 * 极简 RFC6455 WebSocket 客户端（不引第三方依赖，build.gradle 里没有 okhttp）。
 * 只为 Marguerite 网关 /ws 的 JSON-RPC 帧服务：文本帧 + 分片重组 + close/ping/pong。
 * 编解码是纯函数（[WsFrames]），可在 JVM 单测里逐字节断言；socket 部分在 [WsSocket]。
 */
object WsFrames {
    const val OP_CONT = 0x0
    const val OP_TEXT = 0x1
    const val OP_BINARY = 0x2
    const val OP_CLOSE = 0x8
    const val OP_PING = 0x9
    const val OP_PONG = 0xA

    data class Frame(val fin: Boolean, val op: Int, val payload: ByteArray)

    /** 客户端 → 服务端必须掩码（RFC6455 §5.3）。mask 传 4 字节固定值以便测试可复现。 */
    fun encode(op: Int, payload: ByteArray, mask: ByteArray): ByteArray {
        require(mask.size == 4)
        val header = ArrayList<Int>(14)
        header.add(0x80 or op)
        val n = payload.size
        when {
            n < 126 -> header.add(0x80 or n)
            n <= 0xFFFF -> {
                header.add(0x80 or 126)
                header.add((n ushr 8) and 0xFF); header.add(n and 0xFF)
            }
            else -> {
                header.add(0x80 or 127)
                for (sh in 56 downTo 0 step 8) header.add(((n.toLong() ushr sh) and 0xFF).toInt())
            }
        }
        header.addAll(mask.map { it.toInt() })
        val out = ByteArray(header.size + n)
        for (i in header.indices) out[i] = header[i].toByte()
        for (i in 0 until n) out[header.size + i] = (payload[i].toInt() xor mask[i and 3].toInt()).toByte()
        return out
    }

    /** 服务端 → 客户端帧不得掩码；len 上限护栏，防畸形帧撑爆内存。 */
    fun read(input: InputStream, maxLen: Int = 16 * 1024 * 1024): Frame {
        val b0 = input.read()
        if (b0 < 0) throw EOFException("websocket closed")
        val b1 = input.read()
        if (b1 < 0) throw EOFException("websocket closed")
        val fin = b0 and 0x80 != 0
        val op = b0 and 0x0F
        if (b1 and 0x80 != 0) throw IllegalArgumentException("masked server frame")
        var len = b1 and 0x7F
        if (len == 126) {
            len = (read1(input) shl 8) or read1(input)
        } else if (len == 127) {
            var l = 0L
            for (i in 0 until 8) l = (l shl 8) or read1(input).toLong()
            if (l > maxLen) throw IllegalArgumentException("frame too long: $l")
            len = l.toInt()
        }
        if (len > maxLen) throw IllegalArgumentException("frame too long: $len")
        val payload = readExact(input, len)
        return Frame(fin, op, payload)
    }

    private fun read1(input: InputStream): Int {
        val b = input.read()
        if (b < 0) throw EOFException("websocket closed")
        return b
    }

    private fun readExact(input: InputStream, n: Int): ByteArray {
        val buf = ByteArray(n)
        var off = 0
        while (off < n) {
            val r = input.read(buf, off, n - off)
            if (r < 0) throw EOFException("websocket closed mid-frame")
            off += r
        }
        return buf
    }

    sealed class In {
        data class Text(val value: String) : In()
        data class Ping(val value: ByteArray) : In()
        object Pong : In()
        data class Closed(val code: Int) : In()
    }

    /** 读一条完整消息：自动重组分片；控制帧单独上抛（ping 需要回 pong）。 */
    fun nextMessage(input: InputStream, maxLen: Int = 16 * 1024 * 1024): In {
        var data: ByteArray? = null
        var dataOp = -1
        while (true) {
            val f = read(input, maxLen)
            when (f.op) {
                OP_PING -> return In.Ping(f.payload)
                OP_PONG -> return In.Pong
                OP_CLOSE -> {
                    val code = if (f.payload.size >= 2) ((f.payload[0].toInt() and 0xFF) shl 8) or (f.payload[1].toInt() and 0xFF) else 1005
                    return In.Closed(code)
                }
                OP_TEXT, OP_BINARY -> {
                    require(dataOp == -1) { "interleaved data frames" }
                    dataOp = f.op
                    data = f.payload
                    if (f.fin) break
                }
                OP_CONT -> {
                    val prev = data ?: throw IllegalArgumentException("continuation without start")
                    require(prev.size + f.payload.size <= maxLen) { "message too long" }
                    data = prev + f.payload
                    if (f.fin) break
                }
                else -> throw IllegalArgumentException("bad opcode ${f.op}")
            }
        }
        if (dataOp == OP_BINARY) throw IllegalArgumentException("binary frames unsupported")
        return In.Text(String(data!!, Charsets.UTF_8))
    }

    internal fun randMask(): ByteArray = ByteArray(4).also { SecureRandom().nextBytes(it) }
}

/**
 * 真实 socket 传输：完成 HTTP Upgrade 握手后暴露成 [RpcPipe]。
 * 网关侧（core/src/gateway/server.rs）对无 Origin 头的升级请求按原生客户端放行，
 * 与桌面 webui 浏览器的 Origin 校验路径不同，这里不需要带 Origin。
 */
class WsSocket private constructor(private val socket: Socket) : RpcPipe {
    private val input = socket.getInputStream()
    private val output: OutputStream = socket.getOutputStream()
    private val inbox = ConcurrentLinkedQueue<String>()
    @Volatile private var failure: Exception? = null
    @Volatile private var closed = false
    private val waiter = Object()

    companion object {
        const val MAGIC = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11"

        fun connect(wsUrl: String, timeoutMs: Int = 5000): WsSocket {
            val uri = URI(wsUrl)
            require(uri.scheme == "ws" || uri.scheme == "wss") { "unsupported scheme" }
            val host = uri.host ?: throw IllegalArgumentException("missing host")
            val port = if (uri.port > 0) uri.port else if (uri.scheme == "wss") 443 else 80
            val path = (uri.rawPath ?: "/").ifEmpty { "/" } + if (uri.rawQuery != null) "?" + uri.rawQuery else ""
            val socket = Socket()
            socket.connect(java.net.InetSocketAddress(host, port), timeoutMs)
            socket.soTimeout = 0
            val key = Base64.getEncoder().encodeToString(ByteArray(16).also { SecureRandom().nextBytes(it) })
            val handshake = buildString {
                append("GET ").append(path).append(" HTTP/1.1\r\n")
                append("Host: ").append(host).append(':').append(port).append("\r\n")
                append("Upgrade: websocket\r\n")
                append("Connection: Upgrade\r\n")
                append("Sec-WebSocket-Key: ").append(key).append("\r\n")
                append("Sec-WebSocket-Version: 13\r\n\r\n")
            }
            socket.getOutputStream().apply { write(handshake.toByteArray(Charsets.US_ASCII)); flush() }
            verifyUpgrade(readResponseHead(socket.getInputStream()), key)
            return WsSocket(socket)
        }

        /** 读 HTTP 响应头（到空行为止）。测试可见的纯函数。 */
        internal fun readResponseHead(input: InputStream): List<String> {
            val lines = ArrayList<String>()
            val sb = StringBuilder()
            while (true) {
                val c = input.read()
                if (c < 0) break
                if (c == '\n'.code) {
                    val line = sb.toString().trimEnd('\r')
                    sb.setLength(0)
                    lines.add(line)
                    if (line.isEmpty()) break
                } else sb.append(c.toChar())
            }
            return lines
        }

        internal fun verifyUpgrade(head: List<String>, key: String) {
            if (head.isEmpty()) throw IllegalArgumentException("empty handshake response")
            val status = head[0]
            if (!status.contains(" 101")) throw IllegalArgumentException("expected 101 switching protocols, got: $status")
            val accept = head.firstOrNull { it.lowercase().startsWith("sec-websocket-accept:") }
                ?.substringAfter(':')?.trim()
            val expected = Base64.getEncoder().encodeToString(
                java.security.MessageDigest.getInstance("SHA-1").digest((key + MAGIC).toByteArray(Charsets.US_ASCII))
            )
            if (accept != expected) throw IllegalArgumentException("bad sec-websocket-accept")
        }
    }

    init {
        val reader = Thread({ pump() }, "ws-reader").apply { isDaemon = true }
        reader.start()
    }

    private fun pump() {
        try {
            while (!closed) {
                when (val m = WsFrames.nextMessage(input)) {
                    is WsFrames.In.Text -> { inbox.add(m.value); synchronized(waiter) { waiter.notifyAll() } }
                    is WsFrames.In.Ping -> sendFrame(WsFrames.OP_PONG, m.value)
                    is WsFrames.In.Pong -> { /* 心跳回执，无需处理 */ }
                    is WsFrames.In.Closed -> fail(EOFException("server closed (${m.code})"))
                }
            }
        } catch (e: Exception) {
            fail(e)
        }
    }

    private fun fail(e: Exception) {
        if (failure == null) failure = e
        closed = true
        synchronized(waiter) { waiter.notifyAll() }
        runCatching { socket.close() }
    }

    private fun sendFrame(op: Int, payload: ByteArray): Boolean {
        if (closed) return false
        return try {
            output.write(WsFrames.encode(op, payload, WsFrames.randMask()))
            output.flush()
            true
        } catch (e: Exception) {
            fail(e)
            false
        }
    }

    override fun write(text: String): Boolean = sendFrame(WsFrames.OP_TEXT, text.toByteArray(Charsets.UTF_8))

    /** 阻塞至多有界时间取一条文本；null = 通道已断。 */
    override fun read(timeoutMs: Long): String? {
        val deadline = System.currentTimeMillis() + timeoutMs
        while (true) {
            inbox.poll()?.let { return it }
            failure?.let { return null }
            if (closed) return null
            val left = deadline - System.currentTimeMillis()
            if (left <= 0) return null
            synchronized(waiter) {
                if (inbox.isEmpty() && failure == null && !closed) {
                    try { waiter.wait(minOf(left, 200L)) } catch (e: InterruptedException) { Thread.currentThread().interrupt(); return null }
                }
            }
        }
    }

    override fun close() {
        if (closed) return
        sendFrame(WsFrames.OP_CLOSE, byteArrayOf(0x03, 0xE8.toByte())) // 1000 = normal closure
        closed = true
        runCatching { socket.close() }
    }
}

/** RPC 通道对传输层的最小要求：读一条文本 / 写一条文本 / 关闭。JVM 测试注入脚本化 fake。 */
interface RpcPipe {
    /** 返回 null 表示超时仍无数据或通道已断（调用方结合状态判断）。 */
    fun read(timeoutMs: Long): String?
    fun write(text: String): Boolean
    fun close()
}
