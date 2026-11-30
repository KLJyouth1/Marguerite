import argparse
import os
from pathlib import Path
import re
import secrets
import subprocess
import sys
from types import SimpleNamespace

ROOT = Path(__file__).resolve().parent
STATE = ROOT.parent.parent / 'shared'


def private_directory(path):
    path.mkdir(mode=0o700)
    if os.name == 'nt':
        import csv
        identity = subprocess.check_output(['whoami', '/user', '/fo', 'csv', '/nh'], encoding='oem')
        sid = next(csv.reader(identity.splitlines()))[1]
        subprocess.run(['icacls', str(path), '/inheritance:r', '/grant:r',
                        f'*{sid}:(OI)(CI)F', '*S-1-5-18:(OI)(CI)F'], check=True)


def initialize(domain, email):
    from app.auth import hash_password, ensure_owner
    from app.envfile import update_env
    from app.admin_keys import bootstrap
    from app.config import Settings
    from scripts.migrate import migrate

    if STATE.exists():
        raise SystemExit('shared 已存在，拒绝重新初始化。升级请使用 configure。')
    password = secrets.token_urlsafe(32)
    private_directory(STATE)
    with (STATE / 'owner.password').open('x', encoding='ascii') as output:
        output.write(password + '\n')
    (STATE / 'uploads').mkdir()
    (STATE / 'data').mkdir()
    env = STATE / '.env'
    env.write_bytes((ROOT / '.env.example').read_bytes())
    db = 'sqlite:///' + (STATE / 'data/site.db').as_posix()
    update_env(dict(DATABASE_URL=db, UPLOAD_DIR=str(STATE / 'uploads'),
                    MARKET_UPLOAD_DIR=str(STATE / 'uploads/market'),
                    CAMPAIGNS_JSON_FILE=str(STATE / 'data/campaigns.json'),
                    LICENSE_TIERS_JSON_FILE=str(STATE / 'data/license-tiers.json'),
                    ADMIN_PASSWORD_HASH=hash_password(password), ADMIN_EMAIL=email,
                    GW_SECRET_KEY=secrets.token_urlsafe(48),
                    SESSION_SECRET=secrets.token_urlsafe(48), SITE_BASE_URL='https://' + domain,
                    MARGUERITE_ENV='production', COOKIE_SECURE='true', MT_MAIL_MODE='smtp'))
    subprocess.run([sys.executable, 'scripts/bootstrap_auth.py', '--token-only'], check=True)
    update_env({'ADMIN_TOKEN': ''})
    migrate(db, ROOT / 'db/schema.sql', ROOT / 'db/seed.sql')
    ensure_owner(Settings())
    bootstrap(SimpleNamespace(username='owner', role='owner', password=None, out=str(STATE / 'owner.key')))
    (STATE / 'initialized').touch(exist_ok=False)


def configure(domain, port):
    from app.envfile import read_env

    if read_env().get('SITE_BASE_URL') != 'https://' + domain:
        raise SystemExit('请先在 shared/.env 中确认迁入站点的 SITE_BASE_URL')
    if not (STATE / 'data/site.db').is_file() or read_env().get('DATABASE_URL') != 'sqlite:///' + (STATE / 'data/site.db').as_posix():
        raise SystemExit('数据库路径不符，拒绝另建空库')
    for file in (ROOT / 'website').rglob('*'):
        if file.suffix in {'.html', '.xml', '.txt', '.webmanifest'}:
            text = file.read_bytes()
            if b'https://kljyouth1.github.io/Marguerite' in text:
                file.write_bytes(text.replace(b'https://kljyouth1.github.io/Marguerite', ('https://' + domain).encode()))
    template = (ROOT / 'proxy.location.template').read_text(encoding='utf-8')
    public = (ROOT / 'website').as_posix()
    if any(c in public for c in '"$;{}\n\r'):
        raise SystemExit('站点路径含 Nginx 特殊字符')
    caddy = (ROOT / 'Caddyfile.template').read_text(encoding='utf-8')
    for name, content in [('proxy.location.conf', template.replace('@PUBLIC@', public)),
                          ('Caddyfile', caddy.replace('@DOMAIN@', domain))]:
        try:
            with (ROOT / name).open('x', encoding='utf-8') as output:
                output.write(content.replace('@PORT@', str(port)))
        except FileExistsError:
            if (ROOT / name).read_text(encoding='utf-8') != content.replace('@PORT@', str(port)):
                raise SystemExit('配置冲突: ' + name)
    endpoint = ROOT / 'backend.port'
    if not endpoint.exists():
        with endpoint.open('x', encoding='ascii') as output:
            output.write(str(port))
    if endpoint.read_text(encoding='ascii') != str(port):
        raise SystemExit('后端端口配置冲突')


if __name__ == '__main__':
    parser = argparse.ArgumentParser()
    parser.add_argument('action', choices=['init', 'configure'])
    parser.add_argument('domain')
    parser.add_argument('--admin-email')
    parser.add_argument('--port', type=int, default=18800)
    args = parser.parse_args()
    if not 1024 <= args.port <= 65535:
        parser.error('后端端口范围 1024–65535')
    domain = args.domain.lower()
    label = r'[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?'
    if len(domain) > 253 or not re.fullmatch(rf'{label}(?:\.{label})+', domain):
        parser.error('请输入纯 DNS 域名')
    if ROOT.parent.name != 'releases':
        parser.error('请解压到 releases 下的独立版本目录')
    os.chdir(ROOT)
    os.umask(0o077)
    os.environ['SITE_ENV_FILE'] = str(STATE / '.env')
    if args.action == 'init':
        if not re.fullmatch(r'[^\s@=]+@[^\s@=]+\.[^\s@=]+', args.admin_email or ''):
            parser.error('需要 --admin-email 管理员邮箱')
        initialize(domain, args.admin_email)
    configure(domain, args.port)
