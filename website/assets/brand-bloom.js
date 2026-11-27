/* 页脚品牌雏菊：仅在页脚进入视口时逐瓣绽放；减少动效时直接显示静态花。 */
(function () {
  'use strict';

  var PETAL = 'M0 0C-10-28-13-64-9-94c2-12 12-18 9-30-2-9-7-14-9-22 7 4 12 1 16-7 3 8 8 11 16 7-2 8-7 13-9 22-3 12 7 18 9 30 4 30 1 66-9 94Z';
  var OUTER = 12;
  var MID = 8;
  var INNER = 6;

  function petals(count, offset, className) {
    var out = '';
    for (var i = 0; i < count; i += 1) {
      out += '<path class="brand-bloom__petal ' + className + '" style="--a:' + (offset + i * (360 / count)) + ';--i:' + i + '" d="' + PETAL + '"/>';
    }
    return out;
  }

  function flower() {
    return '<svg class="brand-bloom__svg" viewBox="0 0 240 240" aria-hidden="true" focusable="false">'
      + '<g transform="translate(120 120)">'
      + '<g class="brand-bloom__ring brand-bloom__ring--outer">' + petals(OUTER, 0, 'is-outer') + '</g>'
      + '<g class="brand-bloom__ring brand-bloom__ring--mid" transform="scale(.72) rotate(15)">' + petals(MID, 0, 'is-mid') + '</g>'
      + '<g class="brand-bloom__ring brand-bloom__ring--inner" transform="scale(.46) rotate(30)">' + petals(INNER, 0, 'is-inner') + '</g>'
      + '<circle class="brand-bloom__core" r="13"/>'
      + '<circle class="brand-bloom__core brand-bloom__core--inner" r="6"/>'
      + '</g></svg>';
  }

  function mount() {
    var footer = document.querySelector('.foot, .eco-foot');
    if (!footer || footer.querySelector('[data-brand-bloom]')) return;
    var host = document.createElement('div');
    host.className = footer.classList.contains('eco-foot') ? 'eco-foot__daisy' : 'foot__daisy';
    host.setAttribute('data-brand-bloom', '');
    host.setAttribute('aria-hidden', 'true');
    host.innerHTML = flower();
    footer.appendChild(host);

    function bloom() { host.classList.add('is-bloom'); }
    if (!('IntersectionObserver' in window)) { bloom(); return; }
    var io = new IntersectionObserver(function (entries) {
      entries.forEach(function (entry) {
        if (entry.isIntersecting) { bloom(); io.unobserve(entry.target); }
      });
    }, { threshold: 0.08 });
    io.observe(footer);
  }

  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', mount);
  else mount();
}());
