// An app's Autonomous API calls for its owner (`lamp.account`, the `account` grant and the manifest's list of methods
// and paths): lamp-control's app_account.rs judges each one, the lamp's key never reaches the app. The fake lamp serves
// the same rules and a fake backend.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { Lamp, byCode } from '../src/index.js';
import { FakeLamp } from '../src/testing.js';

const LIST = [{ method: 'GET', path: '/radio-drama/*' }, { method: 'POST', path: '/radio-drama/episodes' }];

async function withApp(options, body) {
  const fake = await FakeLamp.start({ app: true, appGrants: ['speak', 'account'], appAccount: LIST, ...options });
  const lamp = await Lamp.connectApp({ path: fake.appPath });
  try { await body(fake, lamp); } finally { await lamp.close().catch(() => {}); await fake.stop(); }
}

test('account makes a call the list names and returns the backend status and body', async () => {
  await withApp({}, async (fake, lamp) => {
    assert.ok(lamp.grants.includes('account'));
    fake.accountBackend = (method, path) => ({ status: 200, body: { path, method, episodes: [1, 2] } });
    assert.deepEqual(await lamp.account('GET', '/radio-drama/episodes'), {
      status: 200, body: { path: '/radio-drama/episodes', method: 'GET', episodes: [1, 2] },
    });
    assert.deepEqual(fake.accountCalls, [{ method: 'GET', path: '/radio-drama/episodes', body: null }]);
  });
});

test('the slug and 24 hex id patterns name exactly one segment each', async () => {
  const ep = '0123456789abcdef01234567';
  await withApp({ appAccount: [{ method: 'GET', path: '/radio-drama/series/{slug}' }, { method: 'POST', path: '/radio-drama/episodes/{id24}/play' }] }, async (fake, lamp) => {
    fake.accountBackend = () => ({ status: 200, body: {} });
    await lamp.account('GET', '/radio-drama/series/the-lighthouse');
    await lamp.account('POST', `/radio-drama/episodes/${ep}/play`);
    for (const [method, path] of [['GET', '/radio-drama/series/a/b'], ['GET', '/radio-drama/series/'], ['POST', `/radio-drama/episodes/${ep.toUpperCase()}/play`],
      ['POST', `/radio-drama/episodes/${ep}0/play`], ['POST', `/radio-drama/episodes/${ep.slice(0, -1)}/play`], ['POST', `/radio-drama/episodes/${ep}`], ['GET', '/radio-drama/series/{slug}']]) {
      await assert.rejects(lamp.account(method, path), byCode.bad_request, `${method} ${path}`);
    }
    assert.equal(fake.accountCalls.length, 2);
  });
});

test('an error status is an answer, not an error, and a body goes only where the method takes one', async () => {
  await withApp({}, async (fake, lamp) => {
    fake.accountBackend = () => ({ status: 422, body: { error: 'title taken' } });
    assert.deepEqual(await lamp.account('POST', '/radio-drama/episodes', { title: 'one' }), { status: 422, body: { error: 'title taken' } });
    assert.deepEqual(fake.accountCalls, [{ method: 'POST', path: '/radio-drama/episodes', body: { title: 'one' } }]);
    await assert.rejects(lamp.account('GET', '/radio-drama/x', { a: 1 }), byCode.bad_request);
    await assert.rejects(lamp.account('POST', '/radio-drama/episodes', { text: 'x'.repeat(16 * 1024) }), byCode.bad_request);
    assert.equal(fake.accountCalls.length, 1);
  });
});

test('an app with no list is not granted, and the backend is never asked', async () => {
  await withApp({ appAccount: [] }, async (fake, lamp) => {
    await assert.rejects(lamp.account('GET', '/radio-drama/x'), byCode.no_grant);
    assert.deepEqual(fake.accountCalls, []);
  });
});

test('a request the list does not name is refused before the backend', async () => {
  await withApp({}, async (fake, lamp) => {
    for (const [method, path] of [
      ['POST', '/radio-drama/episodes/7'], ['DELETE', '/radio-drama/episodes'], ['GET', '/radio-drama'], ['GET', '/radio-drama/'],
      ['GET', '/radio-dramas/x'], ['GET', '/other/x'], ['get', '/radio-drama/x'],
    ]) await assert.rejects(lamp.account(method, path), byCode.bad_request, `${method} ${path}`);
    assert.deepEqual(fake.accountCalls, []);
  });
});

test('a hostile path is refused whole, never decoded or rewritten', async () => {
  await withApp({}, async (fake, lamp) => {
    for (const path of [
      '/radio-drama/../account', '/radio-drama/./x', '/radio-drama/..', '/radio-drama/a..b', '/../radio-drama/x',
      '/radio-drama/%2e%2e/account', '/radio-drama/%2E%2E/account', '/radio-drama/..%2faccount', '/radio-drama/a%2fb', '/radio-drama/a%5cb',
      '/radio-drama/%252e%252e/account', '/radio-drama/%252f', '/radio-drama/%00', '/radio-drama/%',
      '//evil.example/radio-drama/x', '/radio-drama//x', 'http://evil.example/radio-drama/x', 'radio-drama/x',
      '/radio-drama/x@evil.example', '/radio-drama/a:b', '/radio-drama/x?token=1', '/radio-drama/x#frag', '/radio-drama/x;jsessionid=1',
      '/radio-drama\\x', '/radio-drama/x y', '/radio-drama/／x', '/radio-drama/∕x', '/radio-drama/é', '/radio-drama/x\u0000',
      '/radio-drama/x\r\nAuthorization: Bearer stolen', '/radio-drama/x\nHost: evil.example', '/radio-drama/x\t',
      '/radio-drama/x\n', `/radio-drama/${'a'.repeat(120)}`,
    ]) await assert.rejects(lamp.account('GET', path), byCode.bad_request, JSON.stringify(path));
    assert.deepEqual(fake.accountCalls, []);
  });
});

test('the account itself, billing, keys and other lamps are refused wherever they stand', async () => {
  await withApp({ appAccount: [{ method: 'GET', path: '/radio-drama/*' }] }, async (fake, lamp) => {
    for (const path of ['/radio-drama/account', '/radio-drama/billing', '/radio-drama/Billing', '/radio-drama/api-keys', '/radio-drama/api_keys',
      '/radio-drama/tokens', '/radio-drama/lamps', '/radio-drama/users', '/radio-drama/login',
      '/radio-drama/account.json', '/radio-drama/billing.', '/radio-drama/users.csv', '/radio-drama/userss', '/radio-drama/Org', '/radio-drama/webhooks']) {
      await assert.rejects(lamp.account('GET', path), byCode.bad_request, path);
    }
    assert.deepEqual(fake.accountCalls, []);
  });
});

test('there are no headers or query to send: the frame takes method, path and body only', async () => {
  await withApp({}, async (fake, lamp) => {
    for (const extra of [{ headers: { Authorization: 'Bearer stolen' } }, { authorization: 'x' }, { host: 'evil.example' }, { url: 'https://evil.example' }, { query: { a: 'b' } }]) {
      await assert.rejects(lamp.request('account.request', { method: 'GET', path: '/radio-drama/x', ...extra }), byCode.bad_request, JSON.stringify(extra));
    }
    assert.deepEqual(fake.accountCalls, []);
  });
});

test('a redirect or an answer over 64 KiB is never handed back', async () => {
  await withApp({}, async (fake, lamp) => {
    for (const status of [301, 302, 303, 307, 308]) {
      fake.accountBackend = () => ({ status, body: { location: 'https://evil.example' } });
      await assert.rejects(lamp.account('GET', '/radio-drama/x'), byCode.unavailable, String(status));
    }
    fake.accountBackend = () => ({ status: 200, body: { text: 'x'.repeat(64 * 1024) } });
    await assert.rejects(lamp.account('GET', '/radio-drama/x'), byCode.unavailable);
  });
});

test('without the account grant the hello does not say it and the call is refused', async () => {
  await withApp({ appGrants: ['speak'] }, async (fake, lamp) => {
    assert.equal(lamp.grants.includes('account'), false);
    await assert.rejects(lamp.account('GET', '/radio-drama/x'), byCode.no_grant);
  });
});
