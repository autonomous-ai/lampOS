"""An app's Autonomous API calls for its owner (`lamp.account`, the `account` grant and the manifest's list of methods
and paths): lamp-control's app_account.rs judges each one, the lamp's key never reaches the app. The fake lamp serves
the same rules and a fake backend."""

from __future__ import annotations

import asyncio

import pytest

from lampos import Lamp
from lampos.errors import BY_CODE
from lampos.testing import FakeLamp

LIST = [{"method": "GET", "path": "/radio-drama/*"}, {"method": "POST", "path": "/radio-drama/episodes"}]


def run(coroutine):
    return asyncio.run(asyncio.wait_for(coroutine, 30))


def with_app(body, **options):
    async def go():
        options.setdefault("app_grants", ("speak", "account"))
        options.setdefault("app_account", LIST)
        async with FakeLamp(app=True, **options) as fake:
            async with await Lamp.connect_app(path=fake.app_path) as lamp:
                await body(fake, lamp)

    run(go())


def test_account_makes_a_call_the_list_names_and_returns_the_backend_status_and_body():
    async def body(fake, lamp):
        assert "account" in lamp.grants
        fake.account_backend = lambda method, path, _body: {"status": 200, "body": {"method": method, "path": path, "episodes": [1, 2]}}
        assert await lamp.account("GET", "/radio-drama/episodes") == {
            "status": 200,
            "body": {"method": "GET", "path": "/radio-drama/episodes", "episodes": [1, 2]},
        }
        assert fake.account_calls == [{"method": "GET", "path": "/radio-drama/episodes", "body": None}]

    with_app(body)


def test_the_slug_and_24_hex_id_patterns_name_exactly_one_segment_each():
    ep = "0123456789abcdef01234567"
    fixed = [
        {"method": "GET", "path": "/radio-drama/series/{slug}"},
        {"method": "POST", "path": "/radio-drama/episodes/{id24}/play"},
    ]

    async def body(fake, lamp):
        fake.account_backend = lambda *_: {"status": 200, "body": {}}
        await lamp.account("GET", "/radio-drama/series/the-lighthouse")
        await lamp.account("POST", f"/radio-drama/episodes/{ep}/play")
        for method, path in [
            ("GET", "/radio-drama/series/a/b"), ("GET", "/radio-drama/series/"), ("POST", f"/radio-drama/episodes/{ep.upper()}/play"),
            ("POST", f"/radio-drama/episodes/{ep}0/play"), ("POST", f"/radio-drama/episodes/{ep[:-1]}/play"),
            ("POST", f"/radio-drama/episodes/{ep}"), ("GET", "/radio-drama/series/{slug}"),
        ]:
            with pytest.raises(BY_CODE["bad_request"]):
                await lamp.account(method, path)
        assert len(fake.account_calls) == 2

    with_app(body, app_account=fixed)


def test_an_error_status_is_an_answer_and_a_body_goes_only_where_the_method_takes_one():
    async def body(fake, lamp):
        fake.account_backend = lambda *_: {"status": 422, "body": {"error": "title taken"}}
        assert await lamp.account("POST", "/radio-drama/episodes", {"title": "one"}) == {
            "status": 422,
            "body": {"error": "title taken"},
        }
        assert fake.account_calls == [{"method": "POST", "path": "/radio-drama/episodes", "body": {"title": "one"}}]
        with pytest.raises(BY_CODE["bad_request"]):
            await lamp.account("GET", "/radio-drama/x", {"a": 1})
        with pytest.raises(BY_CODE["bad_request"]):
            await lamp.account("POST", "/radio-drama/episodes", {"text": "x" * (16 * 1024)})
        assert len(fake.account_calls) == 1

    with_app(body)


def test_an_app_with_no_list_is_not_granted_and_the_backend_is_never_asked():
    async def body(fake, lamp):
        with pytest.raises(BY_CODE["no_grant"]):
            await lamp.account("GET", "/radio-drama/x")
        assert fake.account_calls == []

    with_app(body, app_account=[])


@pytest.mark.parametrize(
    ("method", "path"),
    [
        ("POST", "/radio-drama/episodes/7"),
        ("DELETE", "/radio-drama/episodes"),
        ("GET", "/radio-drama"),
        ("GET", "/radio-drama/"),
        ("GET", "/radio-dramas/x"),
        ("GET", "/other/x"),
        ("get", "/radio-drama/x"),
    ],
)
def test_a_request_the_list_does_not_name_is_refused_before_the_backend(method, path):
    async def body(fake, lamp):
        with pytest.raises(BY_CODE["bad_request"]):
            await lamp.account(method, path)
        assert fake.account_calls == []

    with_app(body)


HOSTILE = [
    "/radio-drama/../account", "/radio-drama/./x", "/radio-drama/..", "/radio-drama/a..b", "/../radio-drama/x",
    "/radio-drama/%2e%2e/account", "/radio-drama/%2E%2E/account", "/radio-drama/..%2faccount", "/radio-drama/a%2fb",
    "/radio-drama/a%5cb", "/radio-drama/%252e%252e/account", "/radio-drama/%252f", "/radio-drama/%00", "/radio-drama/%",
    "//evil.example/radio-drama/x", "/radio-drama//x", "http://evil.example/radio-drama/x", "radio-drama/x",
    "/radio-drama/x@evil.example", "/radio-drama/a:b", "/radio-drama/x?token=1", "/radio-drama/x#frag",
    "/radio-drama/x;jsessionid=1", "/radio-drama\\x", "/radio-drama/x y", "/radio-drama/／x", "/radio-drama/∕x",
    "/radio-drama/é", "/radio-drama/x\u0000", "/radio-drama/x\r\nAuthorization: Bearer stolen",
    "/radio-drama/x\nHost: evil.example", "/radio-drama/x\t", "/radio-drama/x\n", "/radio-drama/" + "a" * 120,
]


@pytest.mark.parametrize("path", HOSTILE)
def test_a_hostile_path_is_refused_whole_never_decoded_or_rewritten(path):
    async def body(fake, lamp):
        with pytest.raises(BY_CODE["bad_request"]):
            await lamp.account("GET", path)
        assert fake.account_calls == []

    with_app(body)


@pytest.mark.parametrize(
    "path",
    [
        "/radio-drama/account", "/radio-drama/billing", "/radio-drama/Billing", "/radio-drama/api-keys",
        "/radio-drama/api_keys", "/radio-drama/tokens", "/radio-drama/lamps", "/radio-drama/users", "/radio-drama/login",
        "/radio-drama/account.json", "/radio-drama/billing.", "/radio-drama/users.csv", "/radio-drama/userss", "/radio-drama/Org", "/radio-drama/webhooks",
    ],
)
def test_the_account_itself_billing_keys_and_other_lamps_are_refused_wherever_they_stand(path):
    async def body(fake, lamp):
        with pytest.raises(BY_CODE["bad_request"]):
            await lamp.account("GET", path)
        assert fake.account_calls == []

    with_app(body, app_account=[{"method": "GET", "path": "/radio-drama/*"}])


@pytest.mark.parametrize(
    "extra",
    [{"headers": {"Authorization": "Bearer stolen"}}, {"authorization": "x"}, {"host": "evil.example"}, {"url": "https://evil.example"}, {"query": {"a": "b"}}],
)
def test_there_are_no_headers_or_query_to_send_the_frame_takes_method_path_and_body_only(extra):
    async def body(fake, lamp):
        with pytest.raises(BY_CODE["bad_request"]):
            await lamp.request("account.request", method="GET", path="/radio-drama/x", **extra)
        assert fake.account_calls == []

    with_app(body)


def test_a_redirect_or_an_answer_over_64_kib_is_never_handed_back():
    async def body(fake, lamp):
        for status in (301, 302, 303, 307, 308):
            fake.account_backend = lambda *_, status=status: {"status": status, "body": {"location": "https://evil.example"}}
            with pytest.raises(BY_CODE["unavailable"]):
                await lamp.account("GET", "/radio-drama/x")
        fake.account_backend = lambda *_: {"status": 200, "body": {"text": "x" * (48 * 1024)}}
        with pytest.raises(BY_CODE["unavailable"]):
            await lamp.account("GET", "/radio-drama/x")

    with_app(body)


def test_without_the_account_grant_the_hello_does_not_say_it_and_the_call_is_refused():
    async def body(fake, lamp):
        assert "account" not in lamp.grants
        with pytest.raises(BY_CODE["no_grant"]):
            await lamp.account("GET", "/radio-drama/x")

    with_app(body, app_grants=("speak",))
