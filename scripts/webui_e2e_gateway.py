"""Run Playwright against a private, parent-pipe-owned loopback gateway."""
import http.client
import json
import os
from pathlib import Path
import socket
import subprocess
import sys
import tempfile
import time


class GatewayExit(RuntimeError):
    pass


def run(binary, port, specs, *, expect_collision=False):
    with tempfile.TemporaryDirectory(prefix='marguerite-e2e-') as root:
        home = Path(root)
        config = home / '.marguerite'
        data = home / 'AppData/Local/Marguerite'
        config.mkdir()
        data.mkdir(parents=True)
        (config / 'config.yaml').write_text('model:\n  provider: ollama\n  model_name: "qwen2.5:3b"\n  base_url: "http://127.0.0.1:11434"\n', encoding='utf-8')
        env = dict(os.environ, HOME=root, USERPROFILE=root, LOCALAPPDATA=str(data.parent),
                   APPDATA=str(home / 'AppData/Roaming'), MARGUERITE_CONFIG_DIR=str(config),
                   MARGUERITE_DATA_DIR=str(data), OPENSQUILLA_STATE_DIR=str(data / 'pyengine-home/default'),
                   MARGUERITE_SIDECAR_LOG_DIR=str(home / 'sidecar-logs'))
        with (home / 'gw.log').open('w+b') as log:
            gateway = subprocess.Popen([binary, 'gateway', '--port', str(port)], stdin=subprocess.PIPE,
                                       stdout=log, stderr=log, env=dict(env, MARGUERITE_GATEWAY_PARENT_PIPE='1'))
            try:
                actual = wait_for_pointer(data, gateway)
                if expect_collision:
                    raise AssertionError('occupied port unexpectedly published a listener')
                token = (data / 'gateway-token').read_text(encoding='utf-8').strip()
                deadline = time.monotonic() + 120
                last_status = None
                while time.monotonic() < deadline:
                    if gateway.poll() is not None:
                        raise RuntimeError('gateway exited before sidecar readiness')
                    conn = http.client.HTTPConnection('127.0.0.1', actual, timeout=3)
                    try:
                        conn.request('GET', '/api/config', headers={'Authorization': 'Bearer ' + token})
                        status = conn.getresponse().status
                        if status != last_status:
                            print(f'private GET /api/config: HTTP {status}', file=sys.stderr)
                            last_status = status
                        if status == 200:
                            break
                    except (OSError, http.client.HTTPException) as error:
                        print(f'private readiness probe: {error}', file=sys.stderr)
                    finally:
                        conn.close()
                    time.sleep(1)
                else:
                    raise RuntimeError('private sidecar not ready in 120 seconds')
                # Keep the installed browser cache available across profile isolation.
                if os.name == 'nt' and 'PLAYWRIGHT_BROWSERS_PATH' not in env:
                    env['PLAYWRIGHT_BROWSERS_PATH'] = str(Path(os.environ['LOCALAPPDATA']) / 'ms-playwright')
                env['OPENSQUILLA_WEBUI_BASE_URL'] = f'http://127.0.0.1:{actual}'
                return subprocess.run(['node', 'node_modules/@playwright/test/cli.js', 'test', *specs],
                                      cwd='webui', env=env).returncode
            finally:
                gateway.stdin.close()
                status = gateway.wait(timeout=120)
                if status:
                    log.seek(max(0, log.tell() - 4096))
                    diagnostic = log.read().decode('utf-8', errors='replace')
                    # Windows reports WSAEACCES for SO_EXCLUSIVEADDRUSE collisions.
                    conflict = f'gateway bind {port}: AddrInUse' in diagnostic or (
                        os.name == 'nt' and f'gateway bind {port}: PermissionDenied' in diagnostic
                        and '10013' in diagnostic)
                    if expect_collision and conflict:
                        raise GatewayExit('confirmed port collision')
                    print(diagnostic, file=sys.stderr)
                    raise RuntimeError(f'private gateway exited with {status}')


def wait_for_pointer(data, gateway):
    deadline = time.monotonic() + 40
    while time.monotonic() < deadline:
        if gateway.poll() is not None:
            raise RuntimeError('private gateway exited before publishing its listener')
        for path in (data / 'instances').glob('*.json'):
            pointer = json.loads(path.read_text(encoding='utf-8'))
            if pointer['pid'] == gateway.pid and Path(pointer['dataDir']) == data:
                return int(pointer['port'])
        time.sleep(0.1)
    raise TimeoutError('private gateway did not publish its listener in 40 seconds')


if __name__ == '__main__':
    binary = Path(sys.argv[1]).resolve()
    # Regression: a pre-existing listener must survive an explicit port collision.
    with socket.socket() as sentinel:
        if os.name == 'nt':
            sentinel.setsockopt(socket.SOL_SOCKET, socket.SO_EXCLUSIVEADDRUSE, 1)
        sentinel.bind(('127.0.0.1', 0))
        sentinel.listen()
        address = sentinel.getsockname()
        try:
            run(binary, address[1], [], expect_collision=True)
        except GatewayExit as error:
            print(error, file=sys.stderr)
        else:
            sys.exit('occupied port did not fail')
        sentinel.settimeout(3)
        with socket.create_connection(address, timeout=3) as client, sentinel.accept()[0] as peer:
            client.sendall(b'x')
            if peer.recv(1) != b'x':
                sys.exit('foreign listener failed after collision')
    sys.exit(run(binary, int(sys.argv[2]), sys.argv[3:]))
