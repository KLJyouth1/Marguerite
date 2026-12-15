"""Build a debug APK offline with Android SDK 36.0.0 and JDK 17."""
import os
import argparse
import hashlib
import json
import re
from pathlib import Path
import subprocess
import tempfile
import zipfile
import xml.etree.ElementTree as ET

root = Path(__file__).resolve().parent
sdk = Path(os.environ['ANDROID_HOME'])
jdk = Path(os.environ['JAVA_HOME']) / 'bin'
bt = sdk / 'build-tools/36.0.0'
platform = sdk / 'platforms/android-35/android.jar'
parser = argparse.ArgumentParser()
parser.add_argument('variant', nargs='?', default='debug', choices=('debug', 'acceptance', 'release'))
variant = parser.parse_args().variant
site_base_url = os.environ.get('MARGUERITE_SITE_BASE_URL', 'http://127.0.0.1:8790').strip().rstrip('/')
if variant == 'release' and 'MARGUERITE_SITE_BASE_URL' not in os.environ:
    raise SystemExit('Missing protected input: MARGUERITE_SITE_BASE_URL')
if not re.fullmatch(r'https://[^/?#\s]+|http://127\.0\.0\.1(?::[0-9]+)?', site_base_url):
    raise SystemExit('MARGUERITE_SITE_BASE_URL must be one HTTPS origin or loopback development origin')
if variant == 'release' and not site_base_url.startswith('https://'):
    raise SystemExit('Release MARGUERITE_SITE_BASE_URL must use HTTPS')
out = root / 'build/outputs/apk' / variant
out.mkdir(parents=True, exist_ok=True)

def run(*args):
    subprocess.run(list(map(str, args)), check=True)

def signer_digest(report):
    values = re.findall(r'^Signer #[0-9]+ certificate SHA-256 digest: ([0-9a-fA-F]{64})\s*$', report, re.M)
    if len(values) != 1:
        raise SystemExit('Expected one verified APK signer')
    return values[0].lower()

if variant == 'release':
    required = ('MARGUERITE_RELEASE_KEYSTORE', 'MARGUERITE_RELEASE_ALIAS', 'MARGUERITE_RELEASE_STORE_PASS', 'MARGUERITE_RELEASE_KEY_PASS', 'MARGUERITE_RELEASE_CERT_SHA256')
    configured_names = set(os.environ)
    for name in required:
        if name not in configured_names:
            raise SystemExit('Missing protected input: ' + name)
    key = Path(os.environ[required[0]])
    if not key.is_absolute() or key.resolve().is_relative_to(root.parents[1]) or not key.is_file():
        raise SystemExit('Expected an existing external keystore')
    expected = os.environ[required[4]].replace(':', '').lower()
    if not re.fullmatch('[0-9a-f]{64}', expected):
        raise SystemExit('Invalid pinned SHA-256')
    alias = os.environ[required[1]]
    cert = subprocess.check_output([jdk / 'keytool.exe', '-exportcert', '-keystore', key, '-alias', alias, '-storepass:env', required[2]])
    if hashlib.sha256(cert).hexdigest() != expected:
        raise SystemExit('Pre-sign certificate mismatch')

with tempfile.TemporaryDirectory(dir=root / 'build') as temp:
    w = Path(temp)
    manifest = ET.parse(root / 'src/main/AndroidManifest.xml')
    ns = '{http://schemas.android.com/apk/res/android}'
    manifest.getroot().set('package', 'app.marguerite.phone')
    app = manifest.getroot().find('application')
    app.set(ns + 'debuggable', 'true' if variant == 'debug' else 'false')
    if variant == 'acceptance':
        manifest.getroot().set('package', 'app.marguerite.phone.acceptance')
        app.set(ns + 'label', 'Marguerite 验收')
        app.find('activity').set(ns + 'name', 'app.marguerite.phone.MainActivity')
    manifest.write(w / 'manifest.xml', encoding='utf-8')
    brand_gen = root / 'build/generated/res/brand'
    if not brand_gen.is_dir():
        raise SystemExit('缺少构建生成的品牌色（build/generated/res/brand/values/brand_colors.xml）。'
                         '先执行 `./gradlew generateBrandColors`（或完整 gradle 构建）再跑本脚本；'
                         '色值只许在 ui/Theme.kt 定义，本脚本不复制色值。')
    res_inputs = [(root.parents[1] / 'brand/app/android', 'brand'), (root / 'src/main/res', 'phone'), (brand_gen, 'brandgen')]
    for source, name in res_inputs:
        run(bt / 'aapt2.exe', 'compile', '--dir', source, '-o', w / (name + '.zip'))
    link_cmd = [bt / 'aapt2.exe', 'link', '-I', platform, '--manifest', w / 'manifest.xml',
                '--min-sdk-version', '24', '--target-sdk-version', '34', '--version-code', '1',
                '--version-name', '1.0', '-o', w / 'raw.apk', w / 'phone.zip',
                '-R', w / 'brand.zip', '-R', w / 'brandgen.zip', '--auto-add-overlay']
    run(*link_cmd)
    generated = w / 'app/marguerite/phone/BuildConfig.java'
    generated.parent.mkdir(parents=True)
    generated.write_text('package app.marguerite.phone; public final class BuildConfig { public static final String SITE_BASE_URL = ' + json.dumps(site_base_url) + '; }', encoding='utf-8')
    run(jdk / 'javac.exe', '-encoding', 'UTF-8', '-source', '8', '-target', '8', '-bootclasspath', os.pathsep.join(map(str, [platform, bt / 'core-lambda-stubs.jar'])),  '-d', w, generated, *root.glob('src/main/java/**/*.java'))
    run(jdk / 'java.exe', '-cp', bt / 'lib/d8.jar', 'com.android.tools.r8.D8', '--lib', platform, '--min-api', '24', '--output', w, *w.rglob('*.class'))
    with zipfile.ZipFile(w / 'raw.apk', 'a') as archive:
        archive.write(w / 'classes.dex', 'classes.dex')
    run(bt / 'zipalign.exe', '4', w / 'raw.apk', w / 'aligned.apk')
    if variant == 'release':
        passwords = ['--ks-pass', 'env:' + required[2], '--key-pass', 'env:' + required[3]]
    else:
        key = root / 'build' / ('android-debug.jks' if variant == 'debug' else 'android-acceptance.jks')
        alias = 'androiddebugkey' if variant == 'debug' else 'acceptance'
        if not key.exists():
            run(jdk / 'keytool.exe', '-genkeypair', '-keystore', key, '-storepass', 'android', '-keypass', 'android', '-alias', alias, '-dname', 'CN=Android ' + variant, '-keyalg', 'RSA', '-validity', '10000')
        passwords = ['--ks-pass', 'pass:android']
        expected = hashlib.sha256(subprocess.check_output([jdk / 'keytool.exe', '-exportcert', '-keystore', key, '-alias', alias, '-storepass', 'android'])).hexdigest()
    apk = out / ('Marguerite-' + variant + '.apk')
    signer = [jdk / 'java.exe', '-jar', bt / 'lib/apksigner.jar']
    run(*signer, 'sign', '--ks', key, '--ks-key-alias', alias, *passwords, '--v4-signing-enabled', 'false', '--out', w / 'signed.apk', w / 'aligned.apk')
    report = subprocess.check_output([*signer, 'verify', '--print-certs', w / 'signed.apk'], text=True)
    if signer_digest(report) != expected:
        raise SystemExit('Post-sign APK signer mismatch')
    (w / 'signed.apk').replace(apk)
    print('Signer SHA-256:', expected)
    print('APK SHA-256:', hashlib.sha256(apk.read_bytes()).hexdigest())
    print(apk)
