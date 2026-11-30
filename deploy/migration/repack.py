from hashlib import sha256
import json
from zipfile import ZipFile, ZIP_DEFLATED

from build import HERE, OUT, VERSION, files


def repack():
    target = OUT / 'single-domain'
    target.mkdir(exist_ok=True)
    sums = []
    inputs = (OUT / 'SHA256SUMS').read_text().splitlines()
    for platform in ('linux-x86_64', 'windows-x64'):
        name = f'marguerite-site-{VERSION}-{platform}.zip'
        source = OUT / name
        if f'{sha256(source.read_bytes()).hexdigest()}  {name}' not in inputs:
            raise ValueError(name)
        payload = files()
        scripts = ('setup.sh', 'install.sh', 'site-app.service', 'site-caddy.service') if platform.startswith('linux') else ('setup.ps1', 'install.ps1', 'register.ps1')
        for script in scripts:
            payload[script] = (HERE / script).read_bytes()
        with ZipFile(source) as old:
            for inventory, prefix in [('runtime-inventory.json', 'vendor/'), ('wheel-inventory.json', 'wheels/')]:
                payload[inventory] = old.read(inventory)
                records = json.loads(payload[inventory])
                if prefix == 'vendor/' and records != json.loads((HERE / 'runtime-lock.json').read_bytes())[platform]:
                    raise ValueError(inventory)
                for row in records:
                    path = prefix + row['file']
                    payload[path] = old.read(path)
                    if sha256(payload[path]).hexdigest() != row['sha256']:
                        raise ValueError(path)
            payload['requirements.lock'] = old.read('requirements.lock')
        locked = {line.split()[0].lower() for line in payload['requirements.lock'].decode().splitlines()}
        for line in payload['requirements.txt'].decode().splitlines():
            if line and not line.startswith(('#', 'pytest==')) and line.lower() not in locked:
                raise ValueError('Missing runtime requirement: ' + line)
        manifest = ''.join(f'{sha256(v).hexdigest()}  {k}\n' for k, v in sorted(payload.items())).encode()
        payload['SHA256SUMS'] = manifest
        archive = target / name
        with ZipFile(archive, 'w', ZIP_DEFLATED) as out:
            for path, data in sorted(payload.items()):
                out.writestr(path, data)
        archive.with_suffix('.manifest').write_bytes(manifest)
        sums.append(f'{sha256(archive.read_bytes()).hexdigest()}  {name}\n')
    (target / 'SHA256SUMS').write_bytes(''.join(sums).encode())


if __name__ == '__main__':
    repack()
