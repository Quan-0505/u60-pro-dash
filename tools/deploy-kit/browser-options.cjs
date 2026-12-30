'use strict';
const { chromium } = require('playwright');
const launch = chromium.launch.bind(chromium);
chromium.launch = (options = {}) => launch({
  ...options,
  channel: process.env.U60_TEST_BROWSER_CHANNEL || 'chromium',
  chromiumSandbox: true,
});
