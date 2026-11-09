const path = require('path');
const REPO_ROOT = path.resolve(__dirname, '..', '..').replace(/\\/g, '/');
// 检查打包产物（Tauri dist）里的 pets 资源 —— 用户「打包后桌宠还是图片」的根因
const fs = require('fs');
const candidates = [
  REPO_ROOT + '/dist',
  REPO_ROOT + '/gui/src-tauri/dist',
  REPO_ROOT + '/marguerite/target/release',
];
for (const c of candidates) {
  if (fs.existsSync(c)) {
    console.log('存在:', c);
    const sub = c + '/pets';
    if (fs.existsSync(sub)) console.log('  pets:', fs.readdirSync(sub).slice(0,6).join(','));
    else console.log('  pets/ 不存在');
  }
}
