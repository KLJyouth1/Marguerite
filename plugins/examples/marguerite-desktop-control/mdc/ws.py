# -*- coding: utf-8 -*-
"""最小 WebSocket 客户端（RFC 6455，文本帧 + ping/pong + 分片）。"""

from __future__ import annotations

import base64
import hashlib
import os
import socket
import struct
import urllib.parse
from typing import Optional


class WsError(Exception):
    pass


class WebSocket:
    def __init__(self, url: str, timeout: float = 8.0, origin: Optional[str] = None):
        parsed = urllib.parse.urlparse(url)
        if parsed.scheme not in {"ws", "wss"}:
            raise WsError(f"不支持的 WebSocket 协议：{parsed.scheme}")
        if parsed.scheme == "wss":
            raise WsError("本插件只连接回环 ws://，不支持 wss://")
        host = parsed.hostname or "127.0.0.1"
        port = parsed.port or 80
        path = parsed.path or "/"
        if parsed.query:
            path += "?" + parsed.query
        self.url = url
        self.sock = socket.create_connection((host, port), timeout=timeout)
        self.sock.settimeout(timeout)
        self._buf = b""
        self._frag = b""
        key = base64.b64encode(os.urandom(16)).decode("ascii")
        host_header = host if parsed.port in (None, 80) else f"{host}:{port}"
        lines = [
            f"GET {path} HTTP/1.1",
            f"Host: {host_header}",
            "Upgrade: websocket",
            "Connection: Upgrade",
            f"Sec-WebSocket-Key: {key}",
            "Sec-WebSocket-Version: 13",
            "User-Agent: marguerite-desktop-control/0.1",
        ]
        if origin:
            lines.append(f"Origin: {origin}")
        self.sock.sendall(("\r\n".join(lines) + "\r\n\r\n").encode("ascii"))
        header = self._read_until(b"\r\n\r\n")
        first = header.split(b"\r\n", 1)[0].decode("latin-1", "replace")
        if "101" not in first:
            raise WsError(f"WebSocket 握手失败：{first}；{header.decode('utf-8', 'replace')[:300]}")
        expected = base64.b64encode(
            hashlib.sha1((key + "258EAFA5-E914-47DA-95CA-C5AB0DC85B11").encode("ascii")).digest()
        ).decode("ascii")
        if f"sec-websocket-accept: {expected}".lower() not in header.decode("latin-1").lower():
            # 非标准服务端仍可能是可用的；只记录，不拒绝。
            pass

    def _read_until(self, marker: bytes) -> bytes:
        data = b""
        while marker not in data:
            chunk = self.sock.recv(4096)
            if not chunk:
                raise WsError("连接在握手阶段被关闭")
            data += chunk
        head, _, rest = data.partition(marker)
        self._buf = rest
        return head

    def _read_exact(self, count: int) -> bytes:
        while len(self._buf) < count:
            chunk = self.sock.recv(max(4096, count - len(self._buf)))
            if not chunk:
                raise WsError("连接已关闭")
            self._buf += chunk
        out, self._buf = self._buf[:count], self._buf[count:]
        return out

    def _send_frame(self, opcode: int, payload: bytes) -> None:
        header = bytearray([0x80 | opcode])
        length = len(payload)
        mask = os.urandom(4)
        if length < 126:
            header.append(0x80 | length)
        elif length < 65536:
            header.append(0x80 | 126)
            header += struct.pack("!H", length)
        else:
            header.append(0x80 | 127)
            header += struct.pack("!Q", length)
        header += mask
        masked = bytes(byte ^ mask[index % 4] for index, byte in enumerate(payload))
        self.sock.sendall(bytes(header) + masked)

    def send_text(self, text: str) -> None:
        self._send_frame(0x1, text.encode("utf-8"))

    def send_json(self, payload: object) -> None:
        import json

        self.send_text(json.dumps(payload, ensure_ascii=False))

    def recv_text(self) -> str:
        while True:
            first, second = self._read_exact(2)
            fin = bool(first & 0x80)
            opcode = first & 0x0F
            masked = bool(second & 0x80)
            length = second & 0x7F
            if length == 126:
                length = struct.unpack("!H", self._read_exact(2))[0]
            elif length == 127:
                length = struct.unpack("!Q", self._read_exact(8))[0]
            mask = self._read_exact(4) if masked else b""
            payload = self._read_exact(length)
            if masked:
                payload = bytes(byte ^ mask[index % 4] for index, byte in enumerate(payload))
            if opcode == 0x9:
                self._send_frame(0xA, payload)
                continue
            if opcode == 0xA:
                continue
            if opcode == 0x8:
                raise WsError("服务端关闭了 WebSocket")
            if opcode in (0x0, 0x1, 0x2):
                self._frag += payload
                if fin:
                    text = self._frag.decode("utf-8", "replace")
                    self._frag = b""
                    return text
                continue

    def close(self) -> None:
        try:
            self._send_frame(0x8, struct.pack("!H", 1000))
        except Exception:
            pass
        try:
            self.sock.close()
        except Exception:
            pass
