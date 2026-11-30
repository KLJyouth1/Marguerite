import os
from pathlib import Path

ROOT = Path(__file__).resolve().parent
shared = ROOT.parent.parent / 'shared'
if not (shared / '.env').is_file() or not (shared / 'data/site.db').is_file():
    raise SystemExit('缺少持久化配置或数据库')
os.chdir(ROOT)
os.environ['SITE_ENV_FILE'] = str(shared / '.env')
from app.envfile import read_env

os.environ.update(read_env())
os.environ['WEBSITE_DIR'] = str(ROOT / 'website')
os.environ['PAGE_WHITELIST_FILE'] = str(ROOT / 'config/pages.json')
if os.environ.get('MARGUERITE_ENV') != 'production' or os.environ.get('MT_MAIL_MODE') != 'smtp':
    raise SystemExit('请配置生产模式与 SMTP')
import uvicorn

uvicorn.run('app.main:app', host='127.0.0.1', port=int((ROOT / 'backend.port').read_text()), forwarded_allow_ips='127.0.0.1')
