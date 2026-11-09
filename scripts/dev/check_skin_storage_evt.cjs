const path = require('path');
const REPO_ROOT = path.resolve(__dirname, '..', '..').replace(/\\/g, '/');
// 检查 setCurrentSkin 是否派发 storage 事件（跨窗口同步的关键缺失）
const fs = require('fs');
const sk = fs.readFileSync(REPO_ROOT + '/webui/src/components/pet/skins.ts', 'utf8');
console.log(sk.slice(sk.indexOf('export function setCurrentSkin')));
