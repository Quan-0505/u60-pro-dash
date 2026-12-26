'use strict';
'require view';
'require rpc';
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
	var m = path.match(/\/admin\/status\/daed\/([a-z]+)/i);
	var key = m ? m[1].toLowerCase() : 'overview';
	return PANELS[key] ? key : 'overview';
}

function buildDaedUrl(panelKey) {
	var host = window.location.hostname || '192.168.0.1';
	if (host.indexOf(':') !== -1 && host.charAt(0) !== '[')
		host = '[' + host + ']';
	var hash = (panelKey && panelKey !== 'overview' && PANELS[panelKey])
		? ('#/?panel=' + encodeURIComponent(panelKey))
		: '#/';
	return window.location.protocol + '//' + host + ':2023/?embed=1' + hash;
}

function isServiceRunning(listData) {
	return !!(listData && listData.daed && listData.daed.running);
}

var ACCENT_BTN = 'display:inline-flex;align-items:center;justify-content:center;gap:4px;height:32px;padding:0 16px;font-size:13px;font-weight:500;line-height:1;border-radius:var(--r, 6px);cursor:pointer;background:var(--accent-soft, rgba(122,163,0,.13));border:1px solid var(--accent-line, #8db20f);color:var(--accent-text, #4b6600);box-sizing:border-box;';

return view.extend({
	load: function() {
		return L.resolveDefault(callServiceList('daed'), {});
	},

	render: function(listData) {
		var running = isServiceRunning(listData);
		var panelKey = detectCurrentPanel();
		var panelTitle = PANELS[panelKey] || '总览';
		var url = buildDaedUrl(panelKey);

		var iframe = E('iframe', {
			'src': running ? url : 'about:blank',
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
			E('div', { 'style': 'font-size:12px;color:var(--text-3, #5f666f);' }, [ '启动服务后将在此内嵌加载 :2023 管理界面。' ]),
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
					iframe.setAttribute('src', url);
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
