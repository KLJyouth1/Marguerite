/* Marguerite 作品墙
 *
 * 数据只来自同源 /api/eco/catalog?kind=work；后端不可达时显示空态，
 * 不用演示卡片冒充作品。Three.js 只负责空间呈现，购买、许可与评价仍由原站
 * 的 ecosystem.js / 后台 API 处理。
 */
import * as THREE from './three.module.min.js';

const host = document.querySelector('[data-wall]');
const canvas = document.querySelector('[data-wall-canvas]');
const panel = document.querySelector('[data-wall-panel]');
const panelBody = document.querySelector('[data-wall-panel-body]');
const empty = document.querySelector('[data-wall-empty]');
const emptyText = document.querySelector('[data-wall-empty-text]');
const status = document.querySelector('[data-wall-status]');

if (host && canvas && panel && panelBody) {
  const reduceMotion = window.matchMedia('(prefers-reduced-motion: reduce)').matches;
  const state = {
    items: [],
    selected: null,
    node: null,
    theta: -0.45,
    targetTheta: -0.45,
    zoom: 12,
    targetZoom: 12,
    dragging: false,
    moved: false,
    startX: 0,
    startTheta: 0,
    autoUntil: 0,
    raf: 0
  };

  const palette = {
    noir: ['#171a20', '#313843', '#F56600'],
    moss: ['#15211a', '#355441', '#d8e8c6'],
    indigo: ['#141831', '#343a6b', '#cfd4ff'],
    rose: ['#25161c', '#6b3344', '#ffd7df'],
    teal: ['#0e2423', '#1f5d58', '#baf5e8'],
    amber: ['#241b0f', '#63451f', '#ffe3a8'],
    violet: ['#1b1528', '#4a386b', '#e4d7ff'],
    sand: ['#241f16', '#5d4c2f', '#f2dfb3'],
    space: ['#111726', '#2d3e63', '#cfe0ff'],
    aurora: ['#102226', '#254c56', '#c8f4ee']
  };

  function esc(value) {
    return String(value == null ? '' : value)
      .replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;')
      .replace(/"/g, '&quot;').replace(/'/g, '&#39;');
  }

  function money(cents) {
    const value = Number(cents || 0) / 100;
    return value.toFixed(value % 1 === 0 ? 0 : 2);
  }

  function priceText(item) {
    if (item.pricing_model === 'free') return '免费体验';
    if (item.pricing_model === 'iap') return '免费 + 内购';
    return '¥' + money(item.price_cents);
  }

  function setStatus(text) {
    if (status) status.textContent = text;
  }

  function showEmpty(text) {
    if (!empty) return;
    empty.hidden = false;
    if (emptyText) emptyText.textContent = text;
  }

  function hideEmpty() {
    if (empty) empty.hidden = true;
  }

  function toast(message) {
    if (window.MargueriteEco && typeof window.MargueriteEco.toast === 'function') {
      window.MargueriteEco.toast(message);
      return;
    }
    let node = document.querySelector('[data-wall-toast]');
    if (!node) {
      node = document.createElement('div');
      node.className = 'eco-wall__toast';
      node.setAttribute('data-wall-toast', '');
      node.setAttribute('role', 'status');
      host.appendChild(node);
    }
    node.textContent = message;
    node.setAttribute('data-show', 'true');
    clearTimeout(node._timer);
    node._timer = setTimeout(() => node.setAttribute('data-show', 'false'), 2800);
  }

  function wrapText(ctx, text, maxWidth, maxLines) {
    const chars = Array.from(String(text || ''));
    const lines = [];
    let line = '';
    for (const char of chars) {
      const next = line + char;
      if (ctx.measureText(next).width > maxWidth && line) {
        lines.push(line);
        line = char;
        if (lines.length >= maxLines) break;
      } else {
        line = next;
      }
    }
    if (line && lines.length < maxLines) lines.push(line);
    if (lines.join('').length < chars.length && lines.length) {
      let last = lines[lines.length - 1];
      while (last.length && ctx.measureText(last + '…').width > maxWidth) last = last.slice(0, -1);
      lines[lines.length - 1] = last + '…';
    }
    return lines;
  }

  function cardTexture(item) {
    const width = 1024;
    const height = 640;
    const c = document.createElement('canvas');
    c.width = width;
    c.height = height;
    const ctx = c.getContext('2d');
    const colors = palette[item.cover_style] || palette.aurora;
    const bg = ctx.createLinearGradient(0, 0, width, height);
    bg.addColorStop(0, colors[0]);
    bg.addColorStop(0.58, colors[1]);
    bg.addColorStop(1, '#090c10');
    ctx.fillStyle = bg;
    ctx.fillRect(0, 0, width, height);

    ctx.globalAlpha = 0.2;
    ctx.strokeStyle = colors[2];
    ctx.lineWidth = 1;
    for (let x = 0; x < width; x += 64) {
      ctx.beginPath(); ctx.moveTo(x, 0); ctx.lineTo(x, height); ctx.stroke();
    }
    for (let y = 0; y < height; y += 64) {
      ctx.beginPath(); ctx.moveTo(0, y); ctx.lineTo(width, y); ctx.stroke();
    }
    ctx.globalAlpha = 1;

    ctx.fillStyle = colors[2];
    ctx.globalAlpha = 0.16;
    ctx.font = '700 340px "Songti SC", "Noto Serif SC", serif';
    ctx.textAlign = 'right';
    ctx.fillText('M', width - 44, height - 42);
    ctx.globalAlpha = 1;

    const pad = 64;
    ctx.fillStyle = 'rgba(242,241,236,.62)';
    ctx.font = '600 19px "SF Mono", Consolas, monospace';
    ctx.textAlign = 'left';
    ctx.fillText('WORK / ' + String(item.kind_label || '作品').toUpperCase(), pad, 72);

    ctx.fillStyle = '#f2f1ec';
    ctx.font = '700 66px "Songti SC", "Noto Serif SC", "STSong", serif';
    const titleLines = wrapText(ctx, item.title, width - pad * 2 - 40, 2);
    titleLines.forEach((line, index) => ctx.fillText(line, pad, 174 + index * 78));

    ctx.fillStyle = 'rgba(242,241,236,.72)';
    ctx.font = '400 25px "PingFang SC", "Microsoft YaHei", sans-serif';
    const summaryLines = wrapText(ctx, item.summary, width - pad * 2 - 90, 2);
    summaryLines.forEach((line, index) => ctx.fillText(line, pad, 388 + index * 38));

    ctx.fillStyle = 'rgba(242,241,236,.42)';
    ctx.font = '400 20px "PingFang SC", "Microsoft YaHei", sans-serif';
    ctx.fillText((item.seller && item.seller.name) || item.creator_name || '作者未署名', pad, height - 104);

    ctx.fillStyle = colors[2];
    ctx.font = '700 28px "SF Mono", Consolas, monospace';
    ctx.textAlign = 'right';
    ctx.fillText(priceText(item), width - pad, height - 96);

    ctx.strokeStyle = 'rgba(242,241,236,.24)';
    ctx.lineWidth = 2;
    ctx.strokeRect(22, 22, width - 44, height - 44);

    const texture = new THREE.CanvasTexture(c);
    texture.colorSpace = THREE.SRGBColorSpace;
    texture.anisotropy = 4;
    return texture;
  }

  let renderer;
  let scene;
  let camera;
  let group;
  let raycaster;
  let pointer;
  let start = 0;

  function buildScene() {
    renderer = new THREE.WebGLRenderer({ canvas, antialias: true, alpha: true, powerPreference: 'high-performance' });
    renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 2));
    renderer.outputColorSpace = THREE.SRGBColorSpace;

    scene = new THREE.Scene();
    scene.fog = new THREE.FogExp2(0x07090c, 0.026);

    camera = new THREE.PerspectiveCamera(46, 1, 0.1, 80);
    camera.position.set(0, 1.25, state.zoom);
    scene.add(camera);

    scene.add(new THREE.AmbientLight(0xffffff, 1.8));
    const key = new THREE.DirectionalLight(0x9ff5e7, 2.1);
    key.position.set(-4, 7, 8);
    scene.add(key);
    const rim = new THREE.PointLight(0xffb27a, 18, 30);
    rim.position.set(7, 2, 5);
    scene.add(rim);

    const floor = new THREE.GridHelper(38, 38, 0x60A5FA, 0x1E3A5F);
    floor.position.y = -3.05;
    floor.material.transparent = true;
    floor.material.opacity = 0.16;
    scene.add(floor);

    const starCount = 180;
    const positions = new Float32Array(starCount * 3);
    for (let i = 0; i < starCount; i += 1) {
      const r = 9 + Math.random() * 15;
      const angle = Math.random() * Math.PI * 2;
      positions[i * 3] = Math.cos(angle) * r;
      positions[i * 3 + 1] = -1 + Math.random() * 9;
      positions[i * 3 + 2] = Math.sin(angle) * r;
    }
    const starGeometry = new THREE.BufferGeometry();
    starGeometry.setAttribute('position', new THREE.BufferAttribute(positions, 3));
    const stars = new THREE.Points(starGeometry, new THREE.PointsMaterial({ color: 0x9ff5e7, size: 0.035, transparent: true, opacity: 0.6 }));
    scene.add(stars);

    group = new THREE.Group();
    scene.add(group);

    buildCards();
    bindPointer();
    resize();
    observeResize();
    animate();
  }

  function buildCards() {
    group.clear();
    const count = state.items.length;
    const geometry = new THREE.PlaneGeometry(2.9, 1.82, 1, 1);
    state.items.forEach((item, index) => {
      const texture = cardTexture(item);
      const material = new THREE.MeshBasicMaterial({
        map: texture,
        transparent: true,
        side: THREE.DoubleSide,
        toneMapped: false
      });
      const mesh = new THREE.Mesh(geometry, material);
      const angle = count <= 1 ? 0 : (index / count) * Math.PI * 2;
      const radius = 6.2;
      mesh.position.set(Math.sin(angle) * radius, (index % 3 - 1) * 0.28, Math.cos(angle) * radius);
      mesh.userData.item = item;
      mesh.userData.baseScale = 1;
      group.add(mesh);
    });
  }

  function resize() {
    const rect = host.getBoundingClientRect();
    const width = Math.max(320, Math.round(rect.width));
    const height = Math.max(320, Math.round(rect.height));
    renderer.setSize(width, height, false);
    camera.aspect = width / height;
    camera.updateProjectionMatrix();
  }

  let resizeObserver;
  function observeResize() {
    if ('ResizeObserver' in window) {
      resizeObserver = new ResizeObserver(resize);
      resizeObserver.observe(host);
    } else {
      window.addEventListener('resize', resize);
    }
  }

  function updateCamera() {
    const t = state.theta;
    camera.position.set(Math.sin(t) * state.zoom, 1.25, Math.cos(t) * state.zoom);
    camera.lookAt(0, 0, 0);
    group.children.forEach((mesh) => {
      if (mesh.isMesh) mesh.lookAt(camera.position);
    });
  }

  function animate(now) {
    state.raf = requestAnimationFrame(animate);
    if (!renderer) return;
    const time = typeof now === 'number' ? now : performance.now();
    if (!reduceMotion && !state.dragging && time > state.autoUntil) {
      state.targetTheta += 0.00055;
    }
    state.theta += (state.targetTheta - state.theta) * 0.075;
    state.zoom += (state.targetZoom - state.zoom) * 0.09;
    updateCamera();
    group.children.forEach((mesh) => {
      if (!mesh.isMesh) return;
      const selected = state.selected && mesh.userData.item && mesh.userData.item.id === state.selected.id;
      const target = selected ? 1.075 : 1;
      mesh.scale.lerp(new THREE.Vector3(target, target, 1), 0.08);
    });
    renderer.render(scene, camera);
  }

  function pick(event) {
    const rect = canvas.getBoundingClientRect();
    pointer.x = ((event.clientX - rect.left) / rect.width) * 2 - 1;
    pointer.y = -((event.clientY - rect.top) / rect.height) * 2 + 1;
    raycaster.setFromCamera(pointer, camera);
    const hits = raycaster.intersectObjects(group.children, false);
    return hits.length ? hits[0].object : null;
  }

  function bindPointer() {
    raycaster = new THREE.Raycaster();
    pointer = new THREE.Vector2();

    canvas.addEventListener('pointerdown', (event) => {
      state.dragging = true;
      state.moved = false;
      state.startX = event.clientX;
      state.startTheta = state.targetTheta;
      canvas.setPointerCapture?.(event.pointerId);
    });

    canvas.addEventListener('pointermove', (event) => {
      if (state.dragging) {
        const dx = event.clientX - state.startX;
        if (Math.abs(dx) > 4) state.moved = true;
        state.targetTheta = state.startTheta - dx * 0.006;
        state.autoUntil = performance.now() + 2600;
        return;
      }
      const hit = pick(event);
      canvas.style.cursor = hit ? 'pointer' : 'grab';
    });

    function end(event) {
      if (!state.dragging) return;
      const wasMoved = state.moved;
      state.dragging = false;
      state.autoUntil = performance.now() + 3200;
      if (!wasMoved) {
        const hit = pick(event);
        if (hit && hit.userData.item) showPanel(hit.userData.item);
      }
    }
    canvas.addEventListener('pointerup', end);
    canvas.addEventListener('pointercancel', () => {
      state.dragging = false;
      state.autoUntil = performance.now() + 3200;
    });

    canvas.addEventListener('wheel', (event) => {
      event.preventDefault();
      state.targetZoom = Math.max(8.6, Math.min(15.5, state.targetZoom + event.deltaY * 0.008));
      state.autoUntil = performance.now() + 2600;
    }, { passive: false });

    const close = document.querySelector('[data-wall-close]');
    if (close) close.addEventListener('click', closePanel);
    document.addEventListener('keydown', (event) => {
      if (event.key === 'Escape' && !panel.hidden) closePanel();
    });
  }

  function closePanel() {
    panel.hidden = true;
    state.selected = null;
  }

  function showPanel(item) {
    state.selected = item;
    panel.hidden = false;
    panelBody.innerHTML = ''
      + '<div class="eco-wall__eyebrow">' + esc(item.kind_label || '作品') + ' · v' + esc(item.version || '1.0.0') + '</div>'
      + '<h3>' + esc(item.title) + '</h3>'
      + '<p>' + esc(item.summary || item.description || '') + '</p>'
      + '<div class="eco-wall__facts">'
      + '<div><span>价格</span><b>' + esc(priceText(item)) + '</b></div>'
      + '<div><span>作者</span><b>' + esc((item.seller && item.seller.name) || item.creator_name || '未署名') + '</b></div>'
      + '<div><span>许可</span><b>' + esc(((item.work && item.work.license) || item.license_terms) === 'commercial' ? '可商用（按档位）' : '个人使用') + '</b></div>'
      + '</div>'
      + '<div class="eco-wall__share">'
      + '<button class="eco-btn eco-btn--ghost eco-btn--sm" type="button" data-wall-share>分享作品</button>'
      + '<button class="eco-btn eco-btn--primary eco-btn--sm" type="button" data-wall-open>查看交付与许可</button>'
      + '</div>'
      + '<div class="eco-wall__reviews" data-wall-reviews><span>正在读取评价…</span></div>'
      + '<form class="eco-wall__review" data-wall-review-form>'
      + '<div class="eco-wall__review-head"><b>留下交流</b><span>仅已购买用户可评价</span></div>'
      + '<div class="eco-wall__rating" role="radiogroup" aria-label="评分">'
      + [1, 2, 3, 4, 5].map((n) => '<label><input type="radio" name="wall-rating" value="' + n + '"' + (n === 5 ? ' checked' : '') + '><span>' + '★'.repeat(n) + '</span></label>').join('')
      + '</div>'
      + '<textarea name="body" maxlength="2000" rows="2" placeholder="写清楚哪里好用、哪里不适合，给后来的人一个判断。"></textarea>'
      + '<button class="eco-btn eco-btn--ghost eco-btn--sm" type="submit">发布评价</button>'
      + '</form>';

    panelBody.querySelector('[data-wall-close]')?.addEventListener('click', closePanel);
    panelBody.querySelector('[data-wall-share]')?.addEventListener('click', () => shareItem(item));
    panelBody.querySelector('[data-wall-open]')?.addEventListener('click', () => {
      if (window.MargueriteEco && typeof window.MargueriteEco.openListing === 'function') {
        window.MargueriteEco.openListing(item.id);
      } else {
        window.location.href = 'works.html?work=' + encodeURIComponent(item.id) + '#works';
      }
    });
    panelBody.querySelector('[data-wall-review-form]')?.addEventListener('submit', (event) => {
      event.preventDefault();
      submitReview(item, event.currentTarget);
    });
    loadReviews(item.id);
  }

  function shareItem(item) {
    const url = new URL(window.location.href);
    url.searchParams.set('work', item.id);
    url.hash = 'wall';
    const shareData = {
      title: item.title + ' · Marguerite',
      text: item.summary || item.title,
      url: url.toString()
    };
    if (navigator.share) {
      navigator.share(shareData).catch(() => copyLink(shareData.url));
      return;
    }
    copyLink(shareData.url);
  }

  function copyLink(text) {
    const done = () => toast('作品链接已复制');
    if (navigator.clipboard && window.isSecureContext) {
      navigator.clipboard.writeText(text).then(done).catch(() => fallbackCopy(text, done));
    } else {
      fallbackCopy(text, done);
    }
  }

  function fallbackCopy(text, done) {
    const input = document.createElement('textarea');
    input.value = text;
    input.setAttribute('readonly', '');
    input.style.position = 'fixed';
    input.style.opacity = '0';
    document.body.appendChild(input);
    input.select();
    try { document.execCommand('copy'); done(); } catch (e) { toast('复制失败，请手动复制地址'); }
    document.body.removeChild(input);
  }

  function loadReviews(id) {
    const target = panelBody.querySelector('[data-wall-reviews]');
    if (!target) return;
    fetch('/api/eco/listings/' + encodeURIComponent(id), { headers: { accept: 'application/json' }, credentials: 'same-origin' })
      .then((response) => {
        if (!response.ok) throw new Error('HTTP ' + response.status);
        return response.json();
      })
      .then((data) => {
        const reviews = Array.isArray(data.reviews) ? data.reviews : [];
        target.innerHTML = '<div class="eco-wall__review-head"><b>观展交流</b><span>' + reviews.length + ' 条公开评价</span></div>'
          + (reviews.length ? reviews.slice(0, 5).map((review) => '<article><div><b>' + esc(review.display_name || '匿名用户') + '</b><span>' + '★'.repeat(Number(review.rating) || 0) + '</span></div><p>' + esc(review.body || '') + '</p></article>').join('') : '<p class="eco-hint">还没有公开评价。购买后可以把真实体验留在这里。</p>');
      })
      .catch(() => {
        target.innerHTML = '<div class="eco-wall__review-head"><b>观展交流</b><span>未连接</span></div><p class="eco-hint">评价需要同源后台；当前无法读取，不显示示例评价。</p>';
      });
  }

  function submitReview(item, form) {
    const body = form.querySelector('textarea')?.value.trim() || '';
    const rating = Number(form.querySelector('input[name="wall-rating"]:checked')?.value || 0);
    if (!rating) { toast('先选一个评分'); return; }
    const button = form.querySelector('button[type="submit"]');
    if (button) { button.disabled = true; button.textContent = '发布中…'; }
    fetch('/api/eco/reviews', {
      method: 'POST',
      credentials: 'same-origin',
      headers: { 'content-type': 'application/json', accept: 'application/json' },
      body: JSON.stringify({ listing_id: item.id, rating, body })
    }).then(async (response) => {
      if (!response.ok) {
        const text = await response.text();
        let message = text;
        try { message = JSON.parse(text).detail || message; } catch (e) {}
        throw new Error(message || ('HTTP ' + response.status));
      }
      return response.json();
    }).then(() => {
      form.reset();
      toast('评价已发布');
      loadReviews(item.id);
    }).catch((error) => {
      const message = String(error.message || '');
      if (message.includes('购买') || message.includes('PURCHASE')) toast('先购买这件作品，再留下评价');
      else if (message.includes('登录') || message.includes('401')) toast('请先登录账户中心');
      else toast('评价未发布：' + message);
    }).finally(() => {
      if (button) { button.disabled = false; button.textContent = '发布评价'; }
    });
  }

  function boot() {
    setStatus('正在读取 /api/eco/catalog…');
    fetch('/api/eco/catalog?kind=work&page_size=60', { headers: { accept: 'application/json' }, credentials: 'same-origin' })
      .then((response) => {
        if (!response.ok) throw new Error('HTTP ' + response.status);
        return response.json();
      })
      .then((data) => {
        state.items = (Array.isArray(data.items) ? data.items : []).filter((item) => item.kind === 'work');
        setStatus(state.items.length ? '后台目录 · ' + state.items.length + ' 件作品' : '后台目录已连接 · 当前 0 件作品');
        if (!state.items.length) {
          showEmpty('后台已连接，但当前没有已上架的 work。发布并通过审核后，作品会进入这条展廊；目录没有条目时不会用前端假卡片填充。');
          return;
        }
        hideEmpty();
        try {
          buildScene();
        } catch (error) {
          setStatus('WebGL 不可用');
          showEmpty('当前浏览器没有可用的 WebGL。可以继续用下方作品列表浏览；三维展廊不会用静态假图替代。');
        }
      })
      .catch((error) => {
        setStatus('目录未连接');
        showEmpty('未连接到 /api/eco/catalog。请启动原站后台后刷新；这里不摆演示作品。');
      });
  }

  boot();
}
