(function () {
  var root = document.documentElement;
  if (!root.classList.contains('openwrt-luci-embed') && !root.classList.contains('u60-luci-embed')) return;

  function buildBrand() {
    var btn = document.createElement('button');
    btn.id = 'u60-embed-brand';
    btn.type = 'button';
    btn.title = '返回总览';
    btn.innerHTML =
      '<img src="./logo.webp" alt="DaedNext" width="34" height="34">' +
      '<span>' +
        '<span class="u60-eb-title">Daed<span>Next</span></span>' +
        '<span class="u60-eb-sub">NETWORK CONSOLE</span>' +
      '</span>';
    btn.addEventListener('click', function () {
      var origBtn = document.querySelector('[data-slot="sidebar-header"] button');
      if (origBtn) {
        origBtn.click();
      } else {
        location.hash = '#/';
      }
    });
    return btn;
  }

  function buildFooter() {
    var foot = document.createElement('footer');
    foot.id = 'u60-embed-footer';
    foot.innerHTML =
      '<div class="u60-ef-status">' +
        '<span class="u60-ef-dot" id="u60-ef-dot"></span>' +
        '<span id="u60-ef-st-text">—</span>' +
      '</div>' +
      '<div class="u60-ef-versions" id="u60-ef-versions"></div>';
    return foot;
  }

  function syncFooter() {
    var foot = document.getElementById('u60-embed-footer');
    if (!foot) return;
    var sbFooter = document.querySelector('[data-slot="sidebar-footer"]');
    if (!sbFooter) return;

    var statusDiv = sbFooter.querySelector('div');
    var dot = document.getElementById('u60-ef-dot');
    var stText = document.getElementById('u60-ef-st-text');
    if (statusDiv && dot && stText) {
      var txt = (statusDiv.textContent || '').trim() || '—';
      if (stText.textContent !== txt) stText.textContent = txt;
      var origDot = statusDiv.querySelector('span');
      var running = !!(origDot && origDot.className && origDot.className.indexOf('bg-sidebar-primary') !== -1);
      if (dot.classList.contains('is-running') !== running) {
        dot.classList.toggle('is-running', running);
      }
    }

    var dl = sbFooter.querySelector('dl');
    var verBox = document.getElementById('u60-ef-versions');
    if (dl && verBox) {
      var dts = dl.querySelectorAll('dt');
      var dds = dl.querySelectorAll('dd');
      var parts = [];
      for (var i = 0; i < Math.min(dts.length, dds.length); i++) {
        var k = (dts[i].textContent || '').trim();
        var v = (dds[i].textContent || '').trim();
        var full = (dds[i].getAttribute('title') || v).trim();
        if (k && v) parts.push({ k: k, v: v, full: full });
      }
      var sig = parts.map(function (p) { return p.k + '=' + p.v + '|' + p.full; }).join(';');
      if (verBox.getAttribute('data-sig') !== sig) {
        verBox.setAttribute('data-sig', sig);
        verBox.textContent = '';
        parts.forEach(function (p, idx) {
          if (idx > 0) {
            var sep = document.createElement('span');
            sep.className = 'u60-ef-sep';
            sep.textContent = '·';
            verBox.appendChild(sep);
          }
          var sp = document.createElement('span');
          sp.textContent = p.k + ' ' + p.v;
          sp.title = p.k + ' ' + p.full;
          verBox.appendChild(sp);
        });
      }
    }
  }

  function ensureEmbedUI() {
    var hdrInner = document.querySelector('header.console-header > div');
    if (hdrInner && !document.getElementById('u60-embed-brand')) {
      hdrInner.insertBefore(buildBrand(), hdrInner.firstChild);
    }
    var mainInner = document.querySelector('main#workspace-main > div');
    if (mainInner) {
      var foot = document.getElementById('u60-embed-footer');
      if (!foot) {
        foot = buildFooter();
        mainInner.appendChild(foot);
      } else if (foot.parentNode !== mainInner) {
        mainInner.appendChild(foot);
      }
      syncFooter();
    }
  }

  var scheduled = false;
  function schedule() {
    if (scheduled) return;
    scheduled = true;
    requestAnimationFrame(function () {
      scheduled = false;
      ensureEmbedUI();
    });
  }

  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', ensureEmbedUI);
  } else {
    ensureEmbedUI();
  }

  var obs = new MutationObserver(schedule);
  obs.observe(root, { childList: true, subtree: true, characterData: true });
})();
