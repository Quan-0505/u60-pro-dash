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

function buildDaedUrl() {
	var host = window.location.hostname || '192.168.0.1';
	if (host.indexOf(':') !== -1 && host.charAt(0) !== '[')
		host = '[' + host + ']';
	return window.location.protocol + '//' + host + ':2023/';
}

function isServiceRunning(listData) {
	return !!(listData && listData.daed && listData.daed.running);
}

var BASE_BTN = 'display:inline-flex;align-items:center;justify-content:center;gap:4px;height:28px;padding:0 12px;font-size:12px;font-weight:500;line-height:1;border-radius:var(--r, 6px);cursor:pointer;text-decoration:none;white-space:nowrap;box-sizing:border-box;transition:opacity .15s ease, filter .15s ease;';
var NEUTRAL_BTN = BASE_BTN + 'background:var(--s3, #eef0f3);border:1px solid var(--line-2, #c1c7ce);color:var(--text, #14171a);';
var ACCENT_BTN = BASE_BTN + 'background:var(--accent-soft, rgba(122,163,0,.13));border:1px solid var(--accent-line, #8db20f);color:var(--accent-text, #4b6600);';

return view.extend({
	load: function() {
		return L.resolveDefault(callServiceList('daed'), {});
	},

	render: function(listData) {
		var running = isServiceRunning(listData);
		var url = buildDaedUrl();

		var dot = E('span', {
			'style': 'display:inline-block;width:8px;height:8px;border-radius:50%;flex-shrink:0;'
		});

		var badge = E('span', {
			'style': 'display:inline-flex;align-items:center;gap:6px;padding:3px 9px;border-radius:999px;font-size:12px;font-weight:500;'
		}, [ dot ]);

		var badgeLabel = E('span', {}, []);
		badge.appendChild(badgeLabel);

		var metaText = E('span', {
			'style': 'font-size:12px;color:var(--text-3, #5f666f);font-family:var(--mono, monospace);'
		}, [ ':2023' ]);

		var actionBtn = E('button', {
			'type': 'button'
		}, []);

		var refreshBtn = E('button', {
			'type': 'button',
			'style': ACCENT_BTN
		}, [ '刷新' ]);

		var openLink = E('a', {
			'href': url,
			'target': '_blank',
			'rel': 'noopener noreferrer',
			'style': NEUTRAL_BTN
		}, [ '独立打开 ↗' ]);

		var iframe = E('iframe', {
			'src': running ? url : 'about:blank',
			'title': 'Rust DAED 控制台',
			'allow': 'clipboard-read; clipboard-write',
			'style': 'width:100%;height:100%;border:0;display:block;background:transparent;'
		});

		var emptyStartBtn = E('button', {
			'type': 'button',
			'style': ACCENT_BTN + 'height:32px;padding:0 16px;font-size:13px;'
		}, [ '启动服务' ]);

		var emptyState = E('div', {
			'style': 'width:100%;height:100%;display:none;flex-direction:column;align-items:center;justify-content:center;gap:10px;padding:24px;box-sizing:border-box;text-align:center;color:var(--text-2, #4a515a);'
		}, [
			E('div', { 'style': 'font-size:14px;font-weight:600;color:var(--text, #14171a);' }, [ 'Rust DAED 服务未运行' ]),
			E('div', { 'style': 'font-size:12px;color:var(--text-3, #5f666f);' }, [ '启动服务后将在此内嵌加载 :2023 管理界面。' ]),
			emptyStartBtn
		]);

		var frameWrap = E('div', {
			'style': 'width:100%;height:calc(100vh - 156px);min-height:560px;border:1px solid var(--line, #d6dade);border-radius:var(--r-lg, 8px);overflow:hidden;background:var(--s2, #ffffff);box-sizing:border-box;'
		}, [ iframe, emptyState ]);

		function syncUI(nextRunning, reloadFrame) {
			running = nextRunning;
			if (running) {
				dot.style.background = 'var(--ok, #0b7f6c)';
				badge.style.background = 'var(--ok-soft, rgba(11,127,108,.11))';
				badge.style.color = 'var(--ok-text, #0a7262)';
				badgeLabel.textContent = '运行中';
				metaText.style.display = '';
				actionBtn.textContent = '重载配置';
				actionBtn.style.cssText = NEUTRAL_BTN;
				iframe.style.display = 'block';
				emptyState.style.display = 'none';
				if (reloadFrame || iframe.getAttribute('src') === 'about:blank')
					iframe.setAttribute('src', url);
			} else {
				dot.style.background = 'var(--text-3, #8a9099)';
				badge.style.background = 'var(--s3, #eef0f3)';
				badge.style.color = 'var(--text-2, #4a515a)';
				badgeLabel.textContent = '未运行';
				metaText.style.display = 'none';
				actionBtn.textContent = '启动服务';
				actionBtn.style.cssText = ACCENT_BTN;
				iframe.style.display = 'none';
				emptyState.style.display = 'flex';
			}
		}

		function refreshState(reloadFrame) {
			return L.resolveDefault(callServiceList('daed'), {}).then(function(res) {
				syncUI(isServiceRunning(res), reloadFrame);
			});
		}

		function triggerAction(btn) {
			var action = running ? 'reload' : 'start';
			actionBtn.disabled = true;
			emptyStartBtn.disabled = true;
			refreshBtn.disabled = true;
			callServiceInit('daed', action).then(function() {
				ui.addNotification(null, E('p', {}, [
					action === 'reload' ? '已触发 Rust DAED 配置重载。' : '正在启动 Rust DAED 服务。'
				]), 'info');
			}).catch(function(err) {
				ui.addNotification(null, E('p', {}, [
					'操作失败：' + (err && err.message ? err.message : String(err))
				]), 'danger');
			}).finally(function() {
				window.setTimeout(function() {
					actionBtn.disabled = false;
					emptyStartBtn.disabled = false;
					refreshBtn.disabled = false;
					refreshState(true);
				}, 1500);
			});
		}

		actionBtn.addEventListener('click', function() { triggerAction(actionBtn); });
		emptyStartBtn.addEventListener('click', function() { triggerAction(emptyStartBtn); });
		refreshBtn.addEventListener('click', function() { refreshState(true); });

		syncUI(running, false);

		var toolbar = E('div', {
			'style': 'display:flex;align-items:center;justify-content:space-between;flex-wrap:wrap;gap:10px;padding:10px 16px;margin-bottom:12px;border:1px solid var(--line, #d6dade);border-radius:var(--r-lg, 8px);background:var(--s2, #ffffff);box-sizing:border-box;'
		}, [
			E('div', { 'style': 'display:flex;align-items:center;flex-wrap:wrap;gap:10px;' }, [
				E('span', { 'style': 'font-size:14px;font-weight:600;color:var(--text, #14171a);' }, [ 'Rust DAED' ]),
				badge,
				metaText
			]),
			E('div', { 'style': 'display:flex;align-items:center;flex-wrap:wrap;gap:8px;' }, [
				actionBtn,
				refreshBtn,
				openLink
			])
		]);

		function fitHeight() {
			var top = frameWrap.getBoundingClientRect().top;
			if (!top || top < 0)
				top = 136;
			var h = Math.max(560, Math.floor(window.innerHeight - top - 16));
			frameWrap.style.height = h + 'px';
		}

		window.addEventListener('resize', fitHeight);
		window.requestAnimationFrame(function() {
			fitHeight();
			window.setTimeout(fitHeight, 120);
		});

		return E('div', { 'class': 'cbi-map', 'style': 'margin:0;padding:0;' }, [
			toolbar,
			frameWrap
		]);
	},

	handleSaveApply: null,
	handleSave: null,
	handleReset: null
});
