from concurrent.futures import ThreadPoolExecutor
from email import message_from_bytes
from hashlib import sha256
import json
import sys
from pathlib import Path
import urllib.request
from zipfile import ZipFile, ZIP_DEFLATED

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
sys.path.insert(0, str(HERE.parent))
from public_payload import include_payload
BAOTA = ROOT / 'deploy/baota'
OUT = HERE / 'dist'
VERSION = (ROOT / 'server/VERSION').read_text().strip()
OMIT = {'pytest', 'iniconfig', 'packaging', 'pluggy', 'pygments'}


def inventory(path):
    with ZipFile(path) as wheel:
        meta = message_from_bytes(wheel.read(next(n for n in wheel.namelist() if n.endswith('.dist-info/METADATA'))))
        licenses = [n for n in wheel.namelist() if 'license' in n.lower() or 'copying' in n.lower()]
    name, version = meta['Name'], meta['Version']
    with urllib.request.urlopen(f'https://pypi.org/pypi/{name}/{version}/json', timeout=30) as response:
        release = json.load(response)
    source = next(row for row in release['urls'] if row['filename'] == path.name)
    digest = sha256(path.read_bytes()).hexdigest()
    if digest != source['digests']['sha256'] or not licenses:
        raise ValueError(path.name)
    return dict(name=name, version=version, file=path.name, url=source['url'], sha256=digest,
                license=meta['License-Expression'] or release['info'].get('license_expression'), notices=licenses)


def files():
    result = {}
    for dirname in ('app', 'config', 'db', 'website'):
        base = ROOT / ('website' if dirname == 'website' else 'server/' + dirname)
        for p in base.rglob('*'):
            rel = p.relative_to(base)
            if not p.is_file() or any(s.startswith('.') or s in {'scripts', 'tools', '__pycache__'} for s in rel.parts):
                continue
            if p.suffix.lower() not in {'.py', '.html', '.js', '.css', '.json', '.sql', '.mp3', '.mp4', '.webp', '.jpg', '.png', '.svg', '.ico', '.txt', '.xml', '.webmanifest', '.zip'} and rel.as_posix() not in {'assets/three/LICENSE', 'THIRD_PARTY_NOTICES.md'}:
                continue
            name = f'{dirname}/{rel.as_posix()}'
            data = p.read_bytes()
            if include_payload(name, data):
                result[name] = data
    for name in ('VERSION', 'requirements.txt', 'scripts/migrate.py', 'scripts/bootstrap_auth.py', 'scripts/__init__.py', 'scripts/run_tier_grants.py'):
        result[name] = (ROOT / 'server' / name).read_bytes()
    for name in ('prepare.py', 'serve.py', 'proxy.location.template', 'Caddyfile.template', 'README.md'):
        result[name] = (HERE / name).read_bytes()
    result['.env.example'] = (ROOT / 'server/.env.example').read_bytes()
    result['LICENSE'] = (ROOT / 'LICENSE').read_bytes()
    return result


def build():
    OUT.mkdir(parents=True, exist_ok=True)
    wheels = [p for p in (BAOTA / 'wheels').glob('*.whl') if p.name.split('-')[0] not in OMIT]
    win = list((ROOT / 'artifacts/site-materials/win').glob('*.whl'))
    with ThreadPoolExecutor(max_workers=8) as pool:
        records = dict(zip(wheels + win, pool.map(inventory, wheels + win)))
    common = files()
    sums = []
    for platform in ('linux-x86_64', 'windows-x64'):
        selected = wheels if platform.startswith('linux') else [p for p in wheels if p.name.endswith('-any.whl')] + win
        if sorted(p.name.split('-')[:2] for p in selected) != sorted(p.name.split('-')[:2] for p in wheels):
            raise ValueError('平台依赖名称或版本不一致')
        entries = common.copy()
        linux = platform.startswith('linux')
        scripts = ('setup.sh', 'install.sh', 'site-app.service', 'site-caddy.service') if linux else ('setup.ps1', 'install.ps1', 'register.ps1')
        for script in scripts:
            entries[script] = (HERE / script).read_bytes()
        runtime = json.loads((HERE / 'runtime-lock.json').read_bytes())[platform]
        for item in runtime:
            cached = HERE / 'vendor-cache' / item['sha256']
            if cached.is_file():
                data = cached.read_bytes()
            else:
                with urllib.request.urlopen(item['url'], timeout=180) as response:
                    data = response.read()
            if sha256(data).hexdigest() != item['sha256']:
                raise ValueError(item['url'])
            entries['vendor/' + item['file']] = data
        entries['runtime-inventory.json'] = json.dumps(runtime, indent=2).encode()
        bom = [records[p] for p in sorted(selected)]
        entries['wheel-inventory.json'] = json.dumps(bom, indent=2).encode()
        entries['requirements.lock'] = ''.join(f"{r['name']}=={r['version']} --hash=sha256:{r['sha256']}\n" for r in bom).encode()
        for p in selected:
            entries['wheels/' + p.name] = p.read_bytes()
        manifest = ''.join(f'{sha256(data).hexdigest()}  {name}\n' for name, data in sorted(entries.items())).encode()
        entries['SHA256SUMS'] = manifest
        archive = OUT / f'marguerite-site-{VERSION}-{platform}.zip'
        with ZipFile(archive, 'w', ZIP_DEFLATED) as z:
            for name, data in sorted(entries.items()):
                z.writestr(name, data)
        (OUT / (archive.stem + '.manifest')).write_bytes(manifest)
        sums.append(f'{sha256(archive.read_bytes()).hexdigest()}  {archive.name}\n')
        print(archive.name, archive.stat().st_size, len(entries), len(bom))
    (OUT / 'SHA256SUMS').write_bytes(''.join(sums).encode())


if __name__ == '__main__':
    build()
