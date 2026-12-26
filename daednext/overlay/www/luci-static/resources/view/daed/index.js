'use strict';
'require view';
'require rpc';
'require uci';
'require ui';

var callServiceList = rpc.declare({
	object: 'rc',
	method: 'list',
	params: [ 'name' ],
	expect: { '': {} }
});

var callServiceInit = rpc.declare({
	object: 'rc',
	method: 'init',
	params: [ 'name', 'action' ],
	expect: { result: false }
});

var PANELS = {
	'overview': '总览',
	'log': '日志',
	'config': '配置',
	'dns': 'DNS',
	'routing': '路由',
	'group': '群组',
	'node': '节点',
	'subscription': '订阅'
};

function detectCurrentPanel() {
	var path = (window.location && window.location.pathname) || '';
	var m = path.match(/\/admin\/(?:status|services)\/daed\/([a-z]+)/i);
	var key = m ? m[1].toLowerCase() : 'overview';
	return PANELS[key] ? key : 'overview';
}

function resolvePort() {
	var listen = '';
	try {
		listen = (uci && typeof uci.get === 'function') ? (uci.get('daed', 'main', 'listen') || '') : '';
	} catch (e) {
		listen = '';
	}
	var match = String(listen).match(/:(\d+)$/);
	var port = match ? Number(match[1]) : 2023;
	if (!port || port < 1 || port > 65535)
		port = 2023;
	return port;
}

function buildDaedUrl(panelKey, port, embed) {
	var host = (window.location && window.location.hostname) || '192.168.0.1';
	if (host.indexOf(':') !== -1 && host.charAt(0) !== '[')
		host = '[' + host + ']';
	var hash = (panelKey && panelKey !== 'overview' && PANELS[panelKey])
		? ('#/?panel=' + encodeURIComponent(panelKey))
		: '#/';
	var query = embed ? '?embed=1' : '';
	return 'http://' + host + ':' + port + '/' + query + hash;
}

function isServiceRunning(listData) {
	return !!(listData && listData.daed && listData.daed.running);
}

var ACCENT_BTN = 'display:inline-flex;align-items:center;justify-content:center;gap:4px;height:32px;padding:0 16px;font-size:13px;font-weight:500;line-height:1;border-radius:var(--r, 6px);cursor:pointer;text-decoration:none;background:var(--accent-soft, rgba(122,163,0,.13));border:1px solid var(--accent-line, #8db20f);color:var(--accent-text, #4b6600);box-sizing:border-box;';

return view.extend({
	load: function() {
		return Promise.all([
			L.resolveDefault(callServiceList('daed'), {}),
			L.resolveDefault(uci.load('daed'), null)
		]).then(function(results) {
			return results[0] || {};
		});
	},

	render: function(listData) {
		var running = isServiceRunning(listData);
		var panelKey = detectCurrentPanel();
		var panelTitle = PANELS[panelKey] || '总览';
		var port = resolvePort();
		var embedUrl = buildDaedUrl(panelKey, port, true);
		var standaloneUrl = buildDaedUrl(panelKey, port, false);

		if (window.location && window.location.protocol === 'https:') {
			var openLink = E('a', {
				'href': standaloneUrl,
				'target': '_blank',
				'rel': 'noopener noreferrer',
				'style': ACCENT_BTN
			}, [ '在新标签页打开 DaedNext' ]);

			return E('div', { 'class': 'cbi-map', 'style': 'margin:0;padding:0;' }, [
				E('div', {
					'style': 'width:100%;min-height:280px;border:1px solid var(--line, #d6dade);border-radius:var(--r-lg, 8px);background:var(--s2, #ffffff);display:flex;flex-direction:column;align-items:center;justify-content:center;gap:12px;padding:32px 24px;box-sizing:border-box;text-align:center;'
				}, [
					E('div', { 'style': 'font-size:15px;font-weight:600;color:var(--text, #14171a);' }, [ 'Rust DAED · ' + panelTitle ]),
					E('div', { 'style': 'font-size:13px;color:var(--text-3, #5f666f);max-width:460px;line-height:1.6;' }, [
						'当前 LuCI 使用 HTTPS，浏览器会阻止内嵌 HTTP 控制台（:' + port + '）。请点击下方按钮在新标签页打开。'
					]),
					openLink
				])
			]);
		}

		var iframe = E('iframe', {
			'src': running ? embedUrl : 'about:blank',
			'title': 'Rust DAED · ' + panelTitle,
			'allow': 'clipboard-read; clipboard-write',
			'style': 'width:100%;height:100%;border:0;display:block;background:transparent;'
		});

		var emptyStartBtn = E('button', {
			'type': 'button',
			'style': ACCENT_BTN
		}, [ '启动服务' ]);

		var emptyState = E('div', {
			'style': 'width:100%;height:100%;display:none;flex-direction:column;align-items:center;justify-content:center;gap:10px;padding:24px;box-sizing:border-box;text-align:center;color:var(--text-2, #4a515a);'
		}, [
			E('div', { 'style': 'font-size:14px;font-weight:600;color:var(--text, #14171a);' }, [ 'Rust DAED 服务未运行' ]),
			E('div', { 'style': 'font-size:12px;color:var(--text-3, #5f666f);' }, [ '启动服务后将在此内嵌加载 :' + port + ' 管理界面。' ]),
			emptyStartBtn
		]);

		var frameWrap = E('div', {
			'style': 'width:100%;height:calc(100vh - 116px);min-height:580px;border:1px solid var(--line, #d6dade);border-radius:var(--r-lg, 8px);overflow:hidden;background:var(--s2, #ffffff);box-sizing:border-box;'
		}, [ iframe, emptyState ]);

		function syncUI(nextRunning, reloadFrame) {
			running = nextRunning;
			if (running) {
				iframe.style.display = 'block';
				emptyState.style.display = 'none';
				if (reloadFrame || iframe.getAttribute('src') === 'about:blank')
					iframe.setAttribute('src', embedUrl);
			} else {
				iframe.style.display = 'none';
				emptyState.style.display = 'flex';
			}
		}

		emptyStartBtn.addEventListener('click', function() {
			emptyStartBtn.disabled = true;
			callServiceInit('daed', 'start').then(function() {
				ui.addNotification(null, E('p', {}, [ '正在启动 Rust DAED 服务。' ]), 'info');
			}).catch(function(err) {
				ui.addNotification(null, E('p', {}, [
					'启动失败：' + (err && err.message ? err.message : String(err))
				]), 'danger');
			}).finally(function() {
				window.setTimeout(function() {
					emptyStartBtn.disabled = false;
					L.resolveDefault(callServiceList('daed'), {}).then(function(res) {
						syncUI(isServiceRunning(res), true);
					});
				}, 1500);
			});
		});

		syncUI(running, false);

		function fitHeight() {
			var top = frameWrap.getBoundingClientRect().top;
			if (!top || top < 0)
				top = 104;
			var h = Math.max(580, Math.floor(window.innerHeight - top - 16));
			frameWrap.style.height = h + 'px';
		}

		window.addEventListener('resize', fitHeight);
		window.requestAnimationFrame(function() {
			fitHeight();
			window.setTimeout(fitHeight, 120);
		});

		return E('div', { 'class': 'cbi-map', 'style': 'margin:0;padding:0;' }, [
			frameWrap
		]);
	},

	handleSaveApply: null,
	handleSave: null,
	handleReset: null
});
