const assert = require('assert');
const { zaloBlockKind } = require('../src/privacy');
const hook = require('../src/page-hook');

const all = { seen: true, typing: true, online: true };
assert.equal(zaloBlockKind('https://tt-chat2-wpa.chat.zalo.me/api/message/seenv2?x=1', all), 'seen');
assert.equal(zaloBlockKind('https://tt-group-wpa.chat.zalo.me/api/group/typing', all), 'typing');
assert.equal(zaloBlockKind('https://tt-chat2-wpa.chat.zalo.me/api/message/sms', all), null);
assert.equal(zaloBlockKind('https://evil.com/api/message/seenv2', all), null);
assert.equal(zaloBlockKind('https://chat.zalo.me/api/message/seenv2', { seen: false }), null);

global.window = { postMessage() {} };
global.location = { origin: 'x' };
global.HTMLMediaElement = class { play() {} pause() {} };
const realInterval = global.setInterval; global.setInterval = () => 0;
hook({ platform: 'zalo', privacy: all });
const filter = window.__zm.filter;

function packet(topic, obj) {
  const t = Buffer.from(topic), body = Buffer.from(JSON.stringify(obj));
  const rest = Buffer.concat([Buffer.from([0, t.length]), t, Buffer.from([0, 1]), body]);
  const head = [0x32]; let n = rest.length;
  do { let x = n % 128; n = Math.floor(n / 128); head.push(n ? x | 128 : x); } while (n);
  return new Uint8Array(Buffer.concat([Buffer.from(head), rest]));
}
const ls = tasks => packet('/ls_req', { payload: JSON.stringify({ tasks }) });
assert.strictEqual(filter(ls([{ label: '21' }])), null);
const mixed = filter(ls([{ label: '21' }, { label: '46', payload: 'x'.repeat(200) }]));
assert.deepStrictEqual(mixed, ls([{ label: '46', payload: 'x'.repeat(200) }]));
const send = ls([{ label: '46' }]);
assert.strictEqual(filter(send), send);
assert.strictEqual(filter(packet('/ls_req', { payload: JSON.stringify({ payload: JSON.stringify({ is_typing: 1 }) }) })), null);
assert.strictEqual(filter(packet('/orca_presence', {})), null);
assert.strictEqual(filter('text'), 'text');
global.setInterval = realInterval;
console.log('OK: tất cả kiểm thử đạt');
