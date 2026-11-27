# -*- coding: utf-8 -*-
"""注入页面的 JavaScript 片段（复用 window.MargueriteAppControl，缺失时退回 DOM）。"""

from __future__ import annotations

import json
from typing import Any, Dict, Optional

DOM_HELPERS = r"""
var __mdcx = globalThis.__mdcx || (() => {
  const SEL = 'button,a[href],input,select,textarea,[role="button"],[role="tab"],[role="switch"],[role="checkbox"],[role="radio"],[role="menuitem"],[role="link"],[contenteditable="true"],[data-testid]';
  const cssEscape = (v) => (window.CSS && CSS.escape) ? CSS.escape(String(v)) : String(v).replace(/["\\\]]/g, '\\$&');
  const vis = (el) => {
    const r = el.getBoundingClientRect();
    const s = getComputedStyle(el);
    return (r.width > 0 || r.height > 0) && s.visibility !== 'hidden' && s.display !== 'none' && Number(s.opacity) !== 0;
  };
  const txt = (el) => ((el.innerText || el.textContent || '') + '').replace(/\s+/g, ' ').trim();
  const name = (el) => {
    const aria = el.getAttribute('aria-label');
    if (aria && aria.trim()) return aria.trim();
    const labelled = el.getAttribute('aria-labelledby');
    if (labelled) {
      const t = labelled.split(/\s+/).map(id => document.getElementById(id)?.textContent || '').join(' ').trim();
      if (t) return t;
    }
    const title = el.getAttribute('title');
    if (title && title.trim()) return title.trim();
    return txt(el) || el.getAttribute('placeholder') || el.value || '';
  };
  const role = (el) => {
    const explicit = el.getAttribute('role');
    if (explicit) return explicit;
    const tag = el.tagName.toLowerCase();
    if (tag === 'button') return 'button';
    if (tag === 'a') return 'link';
    if (tag === 'select') return 'combobox';
    if (tag === 'textarea') return 'textbox';
    if (tag === 'input') {
      const type = (el.type || 'text').toLowerCase();
      if (type === 'checkbox') return 'checkbox';
      if (type === 'radio') return 'radio';
      return 'textbox';
    }
    return tag;
  };
  const sel = (el) => {
    const testid = el.getAttribute('data-testid');
    if (testid) return `[data-testid="${cssEscape(testid)}"]`;
    if (el.id) return `#${cssEscape(el.id)}`;
    const aria = el.getAttribute('aria-label');
    if (aria) return `${el.tagName.toLowerCase()}[aria-label="${cssEscape(aria)}"]`;
    const parts = [];
    let node = el;
    while (node && node.nodeType === 1 && parts.length < 6) {
      const tag = node.tagName.toLowerCase();
      if (tag === 'html' || tag === 'body') break;
      const parent = node.parentElement;
      if (!parent) { parts.unshift(tag); break; }
      const siblings = Array.from(parent.children).filter(c => c.tagName === node.tagName);
      const index = siblings.indexOf(node) + 1;
      parts.unshift(siblings.length > 1 ? `${tag}:nth-of-type(${index})` : tag);
      node = parent;
    }
    return parts.join(' > ') || el.tagName.toLowerCase();
  };
  const info = (el) => {
    const r = el.getBoundingClientRect();
    return {
      tag: el.tagName.toLowerCase(),
      role: role(el),
      name: name(el).slice(0, 200),
      testid: el.getAttribute('data-testid') || null,
      selector: sel(el),
      disabled: el.disabled === true || el.getAttribute('aria-disabled') === 'true',
      value: ('value' in el) ? String(el.value ?? '') : null,
      checked: ('checked' in el) ? !!el.checked : null,
      visible: vis(el),
      rect: { x: Math.round(r.x), y: Math.round(r.y), width: Math.round(r.width), height: Math.round(r.height) }
    };
  };
  const all = (root = document) => Array.from(root.querySelectorAll(SEL)).filter(vis).slice(0, 400).map(info);
  const matches = (el, spec) => {
    if (spec.role && role(el) !== String(spec.role)) return false;
    if (spec.name) {
      const n = name(el).toLowerCase();
      const want = String(spec.name).toLowerCase();
      if (spec.exact ? n !== want : !n.includes(want)) return false;
    }
    if (spec.text) {
      const t = txt(el).toLowerCase();
      const want = String(spec.text).toLowerCase();
      if (spec.exact ? t !== want : !t.includes(want)) return false;
    }
    return true;
  };
  const find = (spec) => {
    if (typeof spec === 'string') {
      const value = spec.trim();
      if (!value) return null;
      if (value.startsWith('testid:')) return document.querySelector(`[data-testid="${cssEscape(value.slice(7))}"]`);
      try { const direct = document.querySelector(value); if (direct) return direct; } catch (e) {}
      try { return document.querySelector(`[data-testid="${cssEscape(value)}"]`); } catch (e) { return null; }
    }
    spec = spec || {};
    let nodes = [];
    if (spec.selector) {
      try { nodes = Array.from(document.querySelectorAll(spec.selector)); } catch (e) { nodes = []; }
    } else if (spec.testid) {
      nodes = Array.from(document.querySelectorAll(`[data-testid="${cssEscape(spec.testid)}"]`));
    } else if (spec.id) {
      const one = document.getElementById(spec.id);
      nodes = one ? [one] : [];
    } else {
      nodes = Array.from(document.querySelectorAll(SEL));
    }
    nodes = nodes.filter(el => (spec.visible_only === false ? true : vis(el)) && matches(el, spec));
    if (spec.text && !spec.selector && !spec.testid && !spec.id) {
      nodes.sort((a, b) => txt(a).length - txt(b).length);
    }
    const index = Math.max(0, Number(spec.index || 0));
    return nodes[index] || null;
  };
  return { all, find, info, vis, txt, name, sel, role, matches };
})();
"""

PAGE_STATE_JS = (
    DOM_HELPERS
    + r"""
(() => {
  const api = window.MargueriteAppControl;
  let elements = [];
  let routes = [];
  let source = 'dom';
  try {
    if (api && typeof api.inventory === 'function') {
      elements = api.inventory();
      routes = (typeof api.routes === 'function') ? api.routes() : [];
      source = 'app-control';
    } else {
      elements = __mdcx.all();
    }
  } catch (error) {
    return { ok: false, error: String(error), url: location.href };
  }
  const alerts = Array.from(document.querySelectorAll('[role="alert"]'))
    .map(el => (el.textContent || '').replace(/\s+/g, ' ').trim()).filter(Boolean).slice(0, 10);
  return {
    ok: true,
    source,
    timestamp: new Date().toISOString(),
    page: {
      url: location.href,
      path: location.pathname + location.search + location.hash,
      title: document.title,
      lang: document.documentElement.lang || '',
      heading: (document.querySelector('h1,h2')?.textContent || '').replace(/\s+/g, ' ').trim(),
      readyState: document.readyState,
      alerts,
      errors: (window.__mdcErrors || []).slice(-20),
      appControl: !!api
    },
    routes,
    elements,
    text: ((document.body && document.body.innerText) || '').replace(/\n{3,}/g, '\n\n').slice(0, 4000)
  };
})()
"""
)


def action_expression(spec: Dict[str, Any], op: Dict[str, Any]) -> str:
    return (
        DOM_HELPERS
        + "\n(() => { const spec = "
        + json.dumps(spec, ensure_ascii=False)
        + "; const op = "
        + json.dumps(op, ensure_ascii=False)
        + ";"
        + r"""
  const el = __mdcx.find(spec);
  if (!el) return { ok: false, code: 'ELEMENT_NOT_FOUND', error: '找不到目标元素' };
  const before = __mdcx.info(el);
  try { el.scrollIntoView({ block: 'center', inline: 'center' }); } catch (e) {}
  const rect = el.getBoundingClientRect();
  const cx = Math.round(rect.x + rect.width / 2);
  const cy = Math.round(rect.y + rect.height / 2);
  const fire = (type, init = {}) => {
    const Ctor = type.startsWith('pointer') && window.PointerEvent ? PointerEvent : MouseEvent;
    el.dispatchEvent(new Ctor(type, Object.assign({ bubbles: true, cancelable: true, composed: true, clientX: cx, clientY: cy, button: 0 }, init)));
  };
  if (op.action === 'click') {
    if (el.disabled === true || el.getAttribute('aria-disabled') === 'true') return { ok: false, code: 'DISABLED', error: '元素已禁用', element: before };
    fire('pointerdown'); fire('mousedown'); fire('mouseup');
    if (typeof el.click === 'function') el.click(); else fire('click');
  } else if (op.action === 'input' || op.action === 'fill') {
    el.focus?.();
    const tag = el.tagName.toLowerCase();
    if (tag === 'input' || tag === 'textarea' || tag === 'select') {
      const proto = tag === 'textarea' ? HTMLTextAreaElement.prototype : tag === 'select' ? HTMLSelectElement.prototype : HTMLInputElement.prototype;
      const setter = Object.getOwnPropertyDescriptor(proto, 'value')?.set;
      if (setter) setter.call(el, op.value === null || op.value === undefined ? '' : String(op.value));
      else el.value = op.value;
    } else if (el.isContentEditable) {
      el.textContent = op.value === null || op.value === undefined ? '' : String(op.value);
    } else {
      return { ok: false, code: 'NOT_EDITABLE', error: '元素不可填写', element: before };
    }
    el.dispatchEvent(new Event('input', { bubbles: true, composed: true }));
    el.dispatchEvent(new Event('change', { bubbles: true, composed: true }));
  } else if (op.action === 'toggle') {
    if ('checked' in el && op.value !== null && op.value !== undefined) {
      const want = op.value === true || op.value === 'true' || op.value === 1 || op.value === '1';
      if (!!el.checked !== want) { if (typeof el.click === 'function') el.click(); else fire('click'); }
    } else if (typeof el.click === 'function') el.click(); else fire('click');
  } else if (op.action === 'select') {
    const setter = Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype, 'value')?.set;
    if (setter) setter.call(el, String(op.value ?? '')); else el.value = op.value;
    el.dispatchEvent(new Event('input', { bubbles: true, composed: true }));
    el.dispatchEvent(new Event('change', { bubbles: true, composed: true }));
  } else if (op.action === 'press') {
    el.focus?.();
    const init = { key: String(op.key || 'Enter'), bubbles: true, cancelable: true, composed: true,
      ctrlKey: (op.modifiers || []).includes('ctrl'), shiftKey: (op.modifiers || []).includes('shift'),
      altKey: (op.modifiers || []).includes('alt'), metaKey: (op.modifiers || []).includes('meta') };
    el.dispatchEvent(new KeyboardEvent('keydown', init));
    el.dispatchEvent(new KeyboardEvent('keyup', init));
  } else if (op.action === 'hover') {
    fire('pointerover'); fire('mouseover'); fire('mouseenter');
  } else if (op.action === 'scroll') {
    el.scrollIntoView({ block: 'center', inline: 'center' });
  } else {
    return { ok: false, code: 'UNKNOWN_ACTION', error: '不支持的动作：' + op.action, element: before };
  }
  return { ok: true, element: before, after: __mdcx.info(el) };
})()
"""
    )


def drag_points_expression(source: Dict[str, Any], target: Dict[str, Any]) -> str:
    return (
        DOM_HELPERS
        + "\n(() => { const s = __mdcx.find("
        + json.dumps(source, ensure_ascii=False)
        + "); const t = __mdcx.find("
        + json.dumps(target, ensure_ascii=False)
        + ");"
        + r"""
  if (!s || !t) return { ok: false, code: 'ELEMENT_NOT_FOUND', error: !s ? '找不到拖拽源' : '找不到拖拽目标' };
  const a = s.getBoundingClientRect(), b = t.getBoundingClientRect();
  return { ok: true, from: { x: a.x + a.width / 2, y: a.y + a.height / 2 }, to: { x: b.x + b.width / 2, y: b.y + b.height / 2 } };
})()
"""
    )


def wait_expression(
    target: Any,
    text: Optional[str],
    url_contains: Optional[str],
    value_equals: Any,
) -> str:
    return (
        DOM_HELPERS
        + "\n(() => {"
        + f"const target = {json.dumps(target)};"
        + f"const text = {json.dumps(text)};"
        + f"const urlContains = {json.dumps(url_contains)};"
        + f"const valueEquals = {json.dumps(value_equals)};"
        + r"""
  const el = target ? __mdcx.find(target) : null;
  if (target && !el) return { ok: false, reason: 'element-not-found' };
  if (target && valueEquals !== null && valueEquals !== undefined) {
    const v = ('value' in el) ? String(el.value ?? '') : __mdcx.txt(el);
    if (v !== String(valueEquals)) return { ok: false, reason: 'value-mismatch', actual: v };
  }
  if (text && !((document.body && document.body.innerText) || '').includes(String(text))) {
    return { ok: false, reason: 'text-not-found' };
  }
  if (urlContains && !location.href.includes(String(urlContains))) return { ok: false, reason: 'url-mismatch', url: location.href };
  return { ok: true, url: location.href, name: el ? __mdcx.name(el) : null };
})()
"""
    )


NAV_LINKS_JS = (
    DOM_HELPERS
    + r"""
(() => Array.from(document.querySelectorAll('a[href]'))
  .filter(a => a.origin === location.origin)
  .map(a => ({ name: (a.textContent || '').replace(/\s+/g, ' ').trim().slice(0, 80), href: a.getAttribute('href'), path: a.pathname }))
  .filter(item => item.name && item.path.startsWith('/'))
  .slice(0, 100))()
"""
)
