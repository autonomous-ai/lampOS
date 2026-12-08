"""Unit tests for the search layer: news-type queries, Serper 'out', the SL_SEARCH switch, the force rule.

    python -m pytest -q test_server.py

No network: Serper and SearXNG are replaced by stubs.
"""

from __future__ import annotations

import asyncio
import os
import time

import httpx
import pytest

import server


# --- news-type queries ------------------------------------------------------------------------

NEWS = ["latest news Hanoi", "Formula 1 news today", "AI news this week", "tin tức hôm nay",
        "bản tin thời sự tối nay", "breaking news Vietnam", "top headlines today", "tin mới về bão"]
NOT_NEWS = ["weather Hanoi today", "weather news Hanoi", "giá vàng SJC hôm nay", "tin tức giá vàng hôm nay",
            "sunset time Hanoi", "USD exchange rate news", "2026 Formula 1 world champion", "thời tiết Hà Nội",
            "stock market today", "who won the 2026 Ballon d'Or",
            "giờ mặt trời lặn hôm nay", "Man United score news", "newsletter tips"]


@pytest.mark.parametrize("q", NEWS)
def test_news_type(q: str) -> None:
    assert server.is_news_query(q)


@pytest.mark.parametrize("q", NOT_NEWS)
def test_not_news_type(q: str) -> None:
    assert not server.is_news_query(q)


def test_news_word_alone_is_news() -> None:
    # "news anchor height" does say news: the rule is narrow on facts, not on every use of the word.
    assert server.is_news_query("news anchor height")


def test_news_endpoint_url() -> None:
    assert server.serper_endpoint("news").endswith("/news")
    assert server.serper_endpoint("").endswith("/")
    assert "search" not in server.serper_endpoint("")


# --- Serper refusals that mean 'out' ---------------------------------------------------------

@pytest.mark.parametrize("status,body,out", [
    (402, b'{"message":"Payment required"}', True),
    (403, b'{"message":"Unauthorized."}', True),
    (401, b"", True),
    (429, b'{"message":"Not enough credits"}', True),
    (429, b'{"message":"Too many requests, slow down"}', False),  # a rate spike, not quota
    (400, b'{"message":"Not enough credits","statusCode":400}', True),
    (200, b'{"message":"Your credits are exhausted"}', True),
    (200, b'{"organic":[{"title":"credit cards"}]}', False),
    (500, b"Internal error", False),
    (400, b'{"message":"Query is required"}', False),
])
def test_out_reason(status: int, body: bytes, out: bool) -> None:
    assert (server.serper_out_reason(status, body) is not None) is out


# --- Router: Serper out, SearXNG alone, no search, probe ------------------------------------

class Stubs:
    def __init__(self, monkeypatch: pytest.MonkeyPatch, serper: str = "ok", searxng: str = "ok") -> None:
        self.serper, self.searxng = serper, searxng
        self.serper_calls = self.searxng_calls = 0
        monkeypatch.setattr(server, "search_serper", self.fake_serper)
        monkeypatch.setattr(server, "search_searxng", self.fake_searxng)
        monkeypatch.setattr(server.KEYS, "get", lambda: self.key)
        self.key = "k1"

    async def fake_serper(self, http, query, key, num=10):
        self.serper_calls += 1
        if self.serper == "out":
            raise server.SerperOut("http 402 (payment)")
        if self.serper == "down":
            raise httpx.ConnectError("down")
        return [{"title": "s", "url": "https://s.example/1", "snippet": "x"}]

    async def fake_searxng(self, http, query, timeout=None):
        self.searxng_calls += 1
        if self.searxng == "down":
            raise httpx.ConnectError("down")
        return [{"title": "x", "url": "https://x.example/1", "snippet": "y"}]


def run(coro):
    return asyncio.run(coro)


def test_out_sends_all_to_searxng(monkeypatch: pytest.MonkeyPatch) -> None:
    st = Stubs(monkeypatch, serper="out")
    r = server.Router()
    provider, items = run(r.find(None, "q1", True))
    assert provider == "searxng(serper out)" and items
    assert st.serper_calls == 1  # refused once, not hedged
    provider, _ = run(r.find(None, "q2", True))
    assert provider == "searxng(serper out)" and st.serper_calls == 1  # no more Serper calls
    assert r.state()["serper"]["out"] and r.state()["serper"]["reason"] == "http 402 (payment)"


def test_out_and_searxng_down_is_unavailable(monkeypatch: pytest.MonkeyPatch) -> None:
    Stubs(monkeypatch, serper="out", searxng="down")
    r = server.Router()
    with pytest.raises(server.SearchUnavailable):
        run(r.find(None, "q1", True))
    # later searches (second of a turn) too
    with pytest.raises(server.SearchUnavailable):
        run(r.find(None, "q2", False))


def test_second_search_refused_on_rerun(monkeypatch: pytest.MonkeyPatch) -> None:
    Stubs(monkeypatch, serper="out", searxng="down")
    r = server.Router()
    with pytest.raises(server.SearchUnavailable):
        run(r.find(None, "q1", False))  # SearXNG fails, the Serper re-run is refused
    assert r.state()["serper"]["out"]


def test_ordinary_serper_failure_is_not_out(monkeypatch: pytest.MonkeyPatch) -> None:
    Stubs(monkeypatch, serper="down")
    r = server.Router()
    with pytest.raises(httpx.HTTPError):
        run(r.find(None, "q1", True))
    assert not r.state()["serper"]["out"]


def test_probe_brings_serper_back(monkeypatch: pytest.MonkeyPatch) -> None:
    st = Stubs(monkeypatch, serper="out")
    r = server.Router()
    run(r.find(None, "q1", True))
    run(r.probe(None))  # not due yet: no call
    assert st.serper_calls == 1
    r.next_probe = time.monotonic() - 1
    run(r.probe(None))  # due, still out
    assert st.serper_calls == 2 and r.state()["serper"]["out"]
    st.serper = "ok"
    r.next_probe = time.monotonic() - 1
    run(r.probe(None))
    assert not r.state()["serper"]["out"]
    provider, _ = run(r.find(None, "q3", True))
    assert provider == "serper"


def test_new_key_clears_out(monkeypatch: pytest.MonkeyPatch) -> None:
    st = Stubs(monkeypatch, serper="out")
    r = server.Router()
    run(r.find(None, "q1", True))
    st.serper, st.key = "ok", "k2"
    provider, _ = run(r.find(None, "q2", True))
    assert provider == "serper"


def test_unavailable_note() -> None:
    texts = server.merge(server.Turn(), [server.Fetched("q", failed=True, unavailable=True)])
    assert "can't search the web right now" in texts[0]
    texts = server.merge(server.Turn(), [server.Fetched("q", failed=True)])
    assert "search failed" in texts[0]


# --- SL_SEARCH switch ------------------------------------------------------------------------

def test_switch_file(tmp_path, monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.delenv("SL_SEARCH", raising=False)
    path = tmp_path / "switch"
    sw = server.SwitchFile(str(path))
    assert sw.search_on()  # no file: on
    path.write_text("SL_SEARCH=off\n")
    assert not sw.search_on()
    time.sleep(0.01)
    path.write_text("SL_SEARCH=on  \n")
    os.utime(path, (time.time() + 1, time.time() + 1))
    assert sw.search_on()
    monkeypatch.setenv("SL_SEARCH", "off")
    path.unlink()
    assert not sw.search_on()  # no file: the environment's value


def test_without_search_strips_flag_and_tool() -> None:
    tool = {"type": "function", "function": {"name": "web_search", "parameters": {}}}
    timer = {"type": "function", "function": {"name": "set_timer", "parameters": {}}}
    out = server.without_search({"model": "m", "web_search": True, "tools": [tool, timer],
                                 "tool_choice": {"type": "function", "function": {"name": "web_search"}}})
    assert "web_search" not in out and out["tools"] == [timer] and "tool_choice" not in out
    out = server.without_search({"model": "m", "tools": [tool], "tool_choice": "auto"})
    assert "tools" not in out and "tool_choice" not in out
    out = server.without_search({"model": "m", "web_search": {"note": True}})
    assert out == {"model": "m"}


# --- the force rule needs a caller that asked for search --------------------------------------

def test_no_flag_no_tool_is_not_a_search_turn() -> None:
    body = {"messages": [{"role": "user", "content": "Who won the 2026 Ballon d'Or?"}]}
    assert not server.wants_search(body)
    assert not server.wants_search({**body, "web_search": False})
    assert not server.wants_search({**body, "tools": [{"type": "function", "function": {"name": "set_timer"}}]})
    assert server.wants_search({**body, "web_search": True})


# --- petrol: today's announced change wins; weather snapshots are not live --------------------

import datetime as dt  # noqa: E402

TODAY = dt.date(2026, 12, 8)


@pytest.mark.parametrize("text,when,ok", [
    ("Giá xăng giảm từ 15h hôm nay, E5 RON 92 còn 17.430 đồng", TODAY, True),
    ("Giá xăng dầu đồng loạt giảm từ 15h chiều nay", None, False),  # undated: a table site's old line
    ("Xăng giảm giá từ 15h ngày 8/12", TODAY, True),
    ("Xăng giảm giá từ 15h ngày 1/12", TODAY, False),  # last week's change
    ("Petrol prices fall from 3 pm today", TODAY, True),
    ("Giá xăng giảm từ 15h hôm nay", dt.date(2026, 12, 1), False),  # an old article
    ("Bảng giá xăng E5 RON 92: 17.840 đồng/lít", TODAY, False),  # a price table, no change
])
def test_change_today(text: str, when, ok: bool) -> None:
    assert server.announces_change_today(text, when, TODAY) is ok


def _turn_with(monkeypatch, query: str, items: list[dict]) -> str:
    monkeypatch.setattr(server, "local_today", lambda: TODAY)
    turn = server.Turn()
    return server.merge(turn, [server.Fetched(query, "serper", items)])[0], turn


def _at(monkeypatch, hh: int, mm: int = 0) -> None:
    import datetime as _d
    monkeypatch.setattr(server, "local_now", lambda: _d.datetime(2026, 12, 8, hh, mm))


def test_petrol_change_wins_and_tables_are_labelled(monkeypatch) -> None:
    _at(monkeypatch, 16)
    items = [
        {"title": "Giá xăng hôm nay 8/12: E5 RON 92 17.840 đồng", "url": "https://webgia.example/xang", "snippet": "E5 RON 92 17.840 đồng/lít, RON 95 18.900", "date": ""},
        {"title": "Giá xăng giảm từ 15h hôm nay", "url": "https://vnexpress.net/gia-xang-giam", "snippet": "Từ 15h hôm nay, E5 RON 92 giảm còn 17.430 đồng/lít.", "date": "2 hours ago"},
        {"title": "Petrolimex", "url": "https://petrolimex.example/", "snippet": "Giá bán lẻ xăng dầu: RON 95-III 18.900 đồng", "date": ""},
        {"title": "Topi", "url": "https://topi.example/", "snippet": "E10 RON 95-III 18.580 đ", "date": ""},
    ]
    text, turn = _turn_with(monkeypatch, "giá xăng hôm nay", items)
    lines = text.splitlines()
    assert "17.430" in lines[0] and "today's price change" in lines[0]
    assert text.count("BEFORE today's change") == 2
    assert sum(c["why"] == "before_change" for c in turn.cut) == 1


def test_petrol_without_change_keeps_figures(monkeypatch) -> None:
    items = [{"title": "Giá xăng hôm nay", "url": "https://webgia.example/xang", "snippet": "E5 RON 92 17.840 đồng/lít", "date": ""}]
    text, _ = _turn_with(monkeypatch, "giá xăng hôm nay", items)
    assert "17.840" in text


def test_yandex_snapshot_dropped_when_others(monkeypatch) -> None:
    items = [
        {"title": "Hanoi weather now", "url": "https://yandex.com/weather/hanoi", "snippet": "At 7 PM +20°", "date": ""},
        {"title": "Hanoi weather today", "url": "https://www.accuweather.com/en/vn/hanoi/353412/current-weather/353412", "snippet": "24°C cloudy", "date": ""},
        {"title": "Hanoi weather", "url": "https://www.timeanddate.com/weather/vietnam/hanoi", "snippet": "Now 23 °C", "date": ""},
    ]
    text, turn = _turn_with(monkeypatch, "weather Hanoi today", items)
    assert "yandex" not in text.lower() and any(c["why"] == "snapshot" for c in turn.cut)


def test_yandex_snapshot_labelled_when_alone(monkeypatch) -> None:
    items = [{"title": "Hanoi weather now", "url": "https://yandex.com/weather/hanoi", "snippet": "At 7 PM +20°", "date": ""}]
    text, _ = _turn_with(monkeypatch, "weather Hanoi today", items)
    assert "not live" in text and "live: today" not in text


# --- petrol local in English, zones, climate pages, MSN cards, 9999, empty answers ---

def test_petrol_english_prefers_local(monkeypatch) -> None:
    items = [
        {"title": "Vietnam gasoline prices", "url": "https://www.globalpetrolprices.com/Vietnam/gasoline_prices/", "snippet": "VND 20,250.00 per liter or USD 0.78 per liter", "date": ""},
        {"title": "Gasoline in Vietnam", "url": "https://dailyfuels.com/vietnam/", "snippet": "₫20,338/L ($0.780 per litre)", "date": ""},
        {"title": "Retail fuel prices today 8/12", "url": "https://news.laodong.vn/thi-truong/gia-xang-dau-ban-le-hom-nay-812-1813394.ldo", "snippet": "E10 RON 95-III by PVOIL at 18,580 VND/liter. E5 RON 92-II 17,840", "date": "2026-12-08"},
        {"title": "Fuel prices Dec 8", "url": "https://www.vietnam.vn/en/gia-xang", "snippet": "Zone 1 is 18580 VND/liter; Zone 2 is 18950", "date": "2026-12-08"},
    ]
    text, turn = _turn_with(monkeypatch, "petrol price today Vietnam", items)
    assert "laodong" in text and "globalpetrolprices" not in text and "dailyfuels" not in text.lower()
    assert "Zone" not in text and any(c["why"] == "zone" for c in turn.cut)


def test_zone_kept_when_asked(monkeypatch) -> None:
    items = [{"title": "Fuel prices Dec 8", "url": "https://www.vietnam.vn/en/gia-xang", "snippet": "Zone 2 is 18,950 VND/liter", "date": "2026-12-08"}]
    text, _ = _turn_with(monkeypatch, "petrol price zone 2 Vietnam today", items)
    assert "Zone 2" in text


def test_climate_page_dropped_for_today(monkeypatch) -> None:
    items = [
        {"title": "Hanoi December weather", "url": "https://www.accuweather.com/en/vn/hanoi/353412/december-weather/353412", "snippet": "Avg high 64 to 87 F", "date": ""},
        {"title": "Hà Nội climate", "url": "https://vi.climate-data.org/chau-a/viet-nam/hanoi/ha-noi-1193/", "snippet": "trung bình 23.2°C", "date": "2026-12-08"},
        {"title": "Hanoi weather today", "url": "https://www.accuweather.com/en/vn/hanoi/353412/weather-forecast/353412", "snippet": "82°F mostly cloudy, rain 0%", "date": ""},
    ]
    text, turn = _turn_with(monkeypatch, "will it rain in Hanoi today", items)
    assert "December weather" not in text and "climate" not in text and "Hanoi weather today" in text
    assert sum(c["why"] == "climate" for c in turn.cut) == 2


def test_msn_cards_and_repeats_dropped(monkeypatch) -> None:
    items = [
        {"title": "Hanoi activity", "url": "https://www.msn.com/en-xl/weather/activity/in-Hanoi,Vietnam", "snippet": "Next ideal time 7 AM. TEMPERATURE0°~18°", "date": ""},
        {"title": "Hanoi forecast", "url": "https://www.msn.com/en-ie/weather/forecast/in-Hanoi,Vietnam", "snippet": "Mostly cloudy Now. Rain starting in about an hour.", "date": ""},
        {"title": "Hanoi forecast", "url": "https://www.msn.com/en-sg/weather/forecast/in-Hanoi", "snippet": "Current weather 27°C mostly cloudy", "date": ""},
        {"title": "Hanoi forecast us", "url": "https://www.msn.com/en-us/weather/forecast/in-Hanoi,VN", "snippet": "Sunny 79°F", "date": ""},
        {"title": "Hanoi weather", "url": "https://www.accuweather.com/en/vn/hanoi/353412/current-weather/353412", "snippet": "28°C mostly cloudy", "date": ""},
    ]
    text, turn = _turn_with(monkeypatch, "weather in Hanoi right now", items)
    assert "activity" not in text and "about an hour" not in text
    assert text.count("msn.com") <= 1
    assert text.index("accuweather") < text.index("msn.com")
    assert not server.is_live_weather("https://www.msn.com/en-xl/weather/activity/in-Hanoi,Vietnam")


def test_spoken_purity() -> None:
    assert "bốn số chín" in server.spoken_purity("Giá nhẫn tròn 9999 hôm nay")
    assert server.spoken_purity("17.840 đồng") == "17.840 đồng"
    assert server.spoken_purity("19999 đồng") == "19999 đồng"


def test_no_answer_text_never_empty() -> None:
    vi = {"messages": [{"role": "user", "content": "giá xăng hôm nay bao nhiêu?"}]}
    en = {"messages": [{"role": "user", "content": "petrol price today?"}]}
    assert server.no_answer_text(vi).startswith("Xin lỗi") and server.no_answer_text(en).startswith("Sorry")


def test_petrol_change_rules_later_search_too(monkeypatch) -> None:
    _at(monkeypatch, 16)
    monkeypatch.setattr(server, "local_today", lambda: TODAY)
    turn = server.Turn()
    first = [{"title": "Giá xăng giảm từ 15h hôm nay", "url": "https://vnexpress.net/gia-xang-giam", "snippet": "Từ 15h hôm nay giá xăng giảm 480-1.070 đồng một lít", "date": "2 hours ago"}]
    second = [{"title": "PVOIL price list", "url": "https://www.pvoil.com.vn/tin-gia-xang-dau", "snippet": "Xăng E10 RON 95-III 18.580 đ", "date": ""}]
    server.merge(turn, [server.Fetched("giá xăng hôm nay", "serper", first)])
    text = server.merge(turn, [server.Fetched("giá xăng E10 hôm nay", "serper", second)])[0]
    assert "18.580" in text and "BEFORE today's change" in text


def test_weather_in_month_is_climate() -> None:
    assert server.is_climate_page("https://www.vietnamtravel.example/hanoi-weather-in-december/", "Hanoi weather")


def test_now_prefers_current_conditions(monkeypatch) -> None:
    items = [
        {"title": "Hanoi weather", "url": "https://www.wunderground.com/weather/vn/hanoi", "snippet": "Cloudy skies early, then partly cloudy. High 88F. Low 72F. Humidity 93%.", "date": ""},
        {"title": "Hanoi current weather", "url": "https://www.accuweather.com/en/vn/hanoi/353412/current-weather/353412", "snippet": "Now 82°F mostly cloudy, RealFeel 95°", "date": ""},
    ]
    text, _ = _turn_with(monkeypatch, "weather in Hanoi right now", items)
    assert text.index("accuweather") < text.index("wunderground")
    text, _ = _turn_with(monkeypatch, "weather in Hanoi today", items)  # "today": no reordering rule
    assert "wunderground" in text
    monkeypatch.setattr(server, "local_today", lambda: TODAY)
    turn = server.Turn(user_text="Thời tiết Hà Nội bây giờ thế nào?")  # Qwen searched "hôm nay"
    text = server.merge(turn, [server.Fetched("thời tiết Hà Nội hôm nay", "serper", items)])[0]
    assert text.index("accuweather") < text.index("wunderground")


# --- fewer second searches ---------------------------------------------------------------

def test_weather_key() -> None:
    assert server.weather_key("thời tiết Hà Nội hôm nay") == server.weather_key("weather in Hanoi right now")
    assert server.weather_key("weather Hanoi tomorrow") != server.weather_key("weather Hanoi today")
    assert server.weather_key("weather today") is None  # no city
    assert server.weather_key("giá vàng Hà Nội") is None  # not weather


def test_second_weather_search_reuses_pages(monkeypatch) -> None:
    calls = []

    async def fake_find(self, http, q, first):
        calls.append(q)
        return "serper", [{"title": "Hanoi now", "url": "https://www.accuweather.com/x", "snippet": "28°C", "date": ""}]

    monkeypatch.setattr(server.Router, "find", fake_find)
    import dataclasses
    monkeypatch.setattr(server, "SETTINGS", dataclasses.replace(server.SETTINGS, mode="split"))
    server.TOPIC_CACHE.clear()
    a = asyncio.run(server.fetch(None, "thời tiết Hà Nội hôm nay", True))
    b = asyncio.run(server.fetch(None, "Hanoi weather now", True))
    assert len(calls) == 1 and b.provider == "cache:weather" and b.items == a.items


def test_closing_line_says_answer_now() -> None:
    assert "answer now" in server.closing_line("weather in Hanoi right now")
    assert "trả lời ngay" in server.closing_line("giá xăng hôm nay")
    assert "answer now" not in server.closing_line("who won the 2026 Ballon d'Or")


def test_second_search_skips_recently_bad_searxng(monkeypatch) -> None:
    st = Stubs(monkeypatch, searxng="down")
    r = server.Router()
    provider, _ = run(r.find(None, "q1", False))  # SearXNG fails once, re-run on Serper
    assert provider == "searxng>serper" and st.searxng_calls == 1
    provider, _ = run(r.find(None, "q2", False))  # within 5 min: straight to Serper
    assert provider == "serper(searxng bad)" and st.searxng_calls == 1


# --- recorded Serper (replay / record, budget) -----------------------------------------------

import dataclasses as _dc  # noqa: E402
import json as _json  # noqa: E402


class _NoNetwork(httpx.AsyncBaseTransport):
    calls = 0

    async def handle_async_request(self, request: httpx.Request) -> httpx.Response:
        _NoNetwork.calls += 1
        raise AssertionError(f"network call in replay mode: {request.url}")


def _replay(monkeypatch, tmp_path, rows: list[dict], mode: str = "replay", budget: int = 0):
    f = tmp_path / "rec.jsonl"
    f.write_text("".join(_json.dumps(r) + "\n" for r in rows))
    st = _dc.replace(server.SETTINGS, serper_mode=mode, serper_file=str(f), serper_budget=budget, mode="split")
    monkeypatch.setattr(server, "SETTINGS", st)
    monkeypatch.setattr(server, "RECORDED", server.Recorded(str(f)))
    monkeypatch.setattr(server, "ROUTER", server.Router())
    monkeypatch.setattr(server, "SERPER_HTTP", None)
    _NoNetwork.calls = 0
    return httpx.AsyncClient(transport=_NoNetwork()), f


ORGANIC = {"organic": [{"title": "Ballon d'Or 2026", "link": "https://example.com/a", "snippet": "Kane won"}]}


def test_replay_hit_sends_nothing(monkeypatch, tmp_path) -> None:
    http, _ = _replay(monkeypatch, tmp_path, [{"ep": "search", "q": "2026 Ballon d'Or winner", "num": 10,
                                                "status": 200, "body": ORGANIC}])
    items = asyncio.run(server.search_serper(http, "  2026 ballon d'or   WINNER ", server.serper_key()))
    assert items[0]["snippet"] == "Kane won" and _NoNetwork.calls == 0
    assert server.RECORDED.state()["hits"] == 1 and server.RECORDED.billed == 0


def test_replay_miss_is_unavailable_not_out(monkeypatch, tmp_path) -> None:
    http, _ = _replay(monkeypatch, tmp_path, [])
    got = asyncio.run(server.fetch(http, "who won the 2027 Ballon d'Or"))
    assert got.unavailable and _NoNetwork.calls == 0
    assert server.ROUTER.out_reason is None  # a miss never marks Serper out


def test_replay_no_hedge(monkeypatch, tmp_path) -> None:
    http, _ = _replay(monkeypatch, tmp_path, [{"ep": "search", "q": "x", "num": 10, "status": 200, "body": ORGANIC}])
    monkeypatch.setattr(server, "SETTINGS", _dc.replace(server.SETTINGS, serper_hedge=0.0001))
    asyncio.run(server.ROUTER.serper(http, "x", "replay"))
    assert server.ROUTER.counts["hedged"] == 0


def test_record_saves_and_budget_stops(monkeypatch, tmp_path) -> None:
    async def handler(request: httpx.Request) -> httpx.Response:
        return httpx.Response(200, json=ORGANIC)

    _, f = _replay(monkeypatch, tmp_path, [], mode="record", budget=1)
    http = httpx.AsyncClient(transport=httpx.MockTransport(handler))
    asyncio.run(server.search_serper(http, "q one", "k"))
    with pytest.raises(server.SerperOut):
        asyncio.run(server.search_serper(http, "q two", "k"))
    rows = [_json.loads(x) for x in f.read_text().splitlines()]
    assert [r["q"] for r in rows] == ["q one"] and server.RECORDED.billed == 1
    assert server.RECORDED.state()["budget_left"] == 0
    # the recording replays
    monkeypatch.setattr(server, "SETTINGS", _dc.replace(server.SETTINGS, serper_mode="replay"))
    assert asyncio.run(server.search_serper(httpx.AsyncClient(transport=_NoNetwork()), "q one", "replay"))


def test_record_with_no_budget_makes_no_calls(monkeypatch, tmp_path) -> None:
    _replay(monkeypatch, tmp_path, [], mode="record", budget=0)
    with pytest.raises(server.SerperOut):
        asyncio.run(server.search_serper(httpx.AsyncClient(transport=_NoNetwork()), "q", "k"))
    assert _NoNetwork.calls == 0


def test_real_mode_has_no_budget_by_default() -> None:
    assert server.SETTINGS.serper_mode == "real" and server.RECORDED.budget_left() is None


def test_replay_close_query_matches(monkeypatch, tmp_path) -> None:
    http, _ = _replay(monkeypatch, tmp_path, [{"ep": "search", "q": "2026 Ballon d'Or winner", "num": 10,
                                                "status": 200, "body": ORGANIC}])
    assert asyncio.run(server.search_serper(http, "Ballon d'Or 2026 winner announced", "replay"))
    assert server.RECORDED.near == 1
    with pytest.raises(server.NoRecording):
        asyncio.run(server.search_serper(http, "2026 World Series winner", "replay"))


def test_change_hour() -> None:
    assert server.change_hour("Từ 15h hôm nay, E5 giảm") == 15
    assert server.change_hour("từ 3 giờ chiều nay") == 15
    assert server.change_hour("from 3 PM today") == 15
    assert server.change_hour("áp dụng từ 9h sáng") == 9
    assert server.change_hour("giá xăng hôm nay") is None


def test_petrol_change_not_yet_in_force(monkeypatch) -> None:
    _at(monkeypatch, 13, 52)
    items = [
        {"title": "Giá xăng giảm từ 15h hôm nay", "url": "https://vnexpress.net/gia-xang-giam",
         "snippet": "Từ 15h hôm nay, E5 RON 92 giảm còn 17.430 đồng/lít.", "date": "2 hours ago"},
        {"title": "Petrolimex", "url": "https://petrolimex.example/", "snippet": "RON 95-III 18.900 đồng", "date": ""},
    ]
    text, _ = _turn_with(monkeypatch, "giá xăng hôm nay", items)
    assert "has NOT happened yet" in text and "it is now 13:52" in text
    assert "the price now, until today's change at 15:00" in text and "BEFORE" not in text


def test_petrol_change_in_force_after_hour(monkeypatch) -> None:
    _at(monkeypatch, 15, 30)
    items = [{"title": "Giá xăng giảm từ 15h hôm nay", "url": "https://vnexpress.net/gia-xang-giam",
              "snippet": "Từ 15h hôm nay, E5 RON 92 giảm còn 17.430 đồng/lít.", "date": "2 hours ago"},
             {"title": "Petrolimex", "url": "https://petrolimex.example/", "snippet": "RON 95-III 18.900 đồng", "date": ""}]
    text, _ = _turn_with(monkeypatch, "giá xăng hôm nay", items)
    assert "in force since 15:00" in text and "no longer current" in text


# --- finish=length: words kept, only a truly empty turn gets the no-answer line ---------------

_SEEN: list[dict] = []


def _upstream(rounds: list):
    """A fake model: each request gets the next round (tool call, or content + finish)."""
    it = iter(rounds)
    _SEEN.clear()

    def handler(request: httpx.Request) -> httpx.Response:
        body = _json.loads(request.content)
        _SEEN.append(body)
        r = next(it)
        if callable(r):
            r = r(body)
        msg = {"role": "assistant", "content": r.get("content"), "reasoning_content": r.get("reasoning")}
        if r.get("search"):
            msg["tool_calls"] = [{"id": "c1", "type": "function",
                                  "function": {"name": "web_search", "arguments": _json.dumps({"query": r["search"]})}}]
        if not body.get("stream"):
            return httpx.Response(200, json={"id": "x", "model": "m", "choices": [
                {"index": 0, "message": msg, "finish_reason": r["finish"]}]})
        chunks = []
        if r.get("reasoning"):
            chunks.append({"choices": [{"index": 0, "delta": {"reasoning_content": r["reasoning"]}, "finish_reason": None}]})
        if r.get("content"):
            chunks.append({"choices": [{"index": 0, "delta": {"content": r["content"]}, "finish_reason": None}]})
        if r.get("search"):
            chunks.append({"choices": [{"index": 0, "delta": {"tool_calls": [
                {"index": 0, "id": "c1", "type": "function",
                 "function": {"name": "web_search", "arguments": _json.dumps({"query": r["search"]})}}]},
                "finish_reason": None}]})
        chunks.append({"choices": [{"index": 0, "delta": {}, "finish_reason": r["finish"]}]})
        text = "".join("data: " + _json.dumps({"id": "x", "model": "m", **c}) + "\n\n" for c in chunks) + "data: [DONE]\n\n"
        return httpx.Response(200, content=text.encode(), headers={"content-type": "text/event-stream"})

    return httpx.AsyncClient(transport=httpx.MockTransport(handler), base_url="http://up")


async def _fake_fetch(http, query, first=True):
    return server.Fetched(query, "serper", [{"title": "Giá xăng", "url": "https://vnexpress.net/x",
                                             "snippet": "E5 RON 92 17.840 đồng", "date": "1 hour ago"}], 1.0)


def _req(stream: bool) -> dict:
    return {"model": "m", "web_search": True, "stream": stream, "max_tokens": 600,
            "messages": [{"role": "user", "content": "Giá xăng hôm nay bao nhiêu?"}]}


def _stream_text(monkeypatch, rounds) -> tuple[str, str | None]:
    monkeypatch.setattr(server, "fetch", _fake_fetch)

    async def run():
        out, fin = [], None
        async for b in server.stream_search(_upstream(rounds), _req(True), {}):
            for line in b.decode().splitlines():
                if line.startswith("data: {"):
                    for c in _json.loads(line[6:]).get("choices", []):
                        out.append((c.get("delta") or {}).get("content") or "")
                        fin = c.get("finish_reason") or fin
        return "".join(out), fin
    return asyncio.run(run())


def _plain_text(monkeypatch, rounds) -> tuple[str, str | None]:
    monkeypatch.setattr(server, "fetch", _fake_fetch)
    r = asyncio.run(server.complete_search(_upstream(rounds), _req(False), {}))
    d = _json.loads(r.body)
    return d["choices"][0]["message"]["content"], d["choices"][0]["finish_reason"]


WORDS_CUT = [{"search": "giá xăng hôm nay", "finish": "tool_calls"},
             {"content": "Giá xăng E5 RON 92 hiện là 17.840 đồng/lít, từ 15h", "reasoning": "...", "finish": "length"}]
ALL_THINKING = [{"search": "giá xăng hôm nay", "finish": "tool_calls"},
                {"reasoning": "x" * 500, "finish": "length"}, {"reasoning": "x" * 500, "finish": "length"}]


def test_length_with_words_kept_stream(monkeypatch) -> None:
    text, fin = _stream_text(monkeypatch, WORDS_CUT)
    assert "17.840" in text and "chưa tổng hợp" not in text and fin == "length"


def test_length_with_words_kept_plain(monkeypatch) -> None:
    text, fin = _plain_text(monkeypatch, WORDS_CUT)
    assert "17.840" in text and "chưa tổng hợp" not in text and fin == "length"


def test_length_with_no_words_gets_line_stream(monkeypatch) -> None:
    text, _ = _stream_text(monkeypatch, ALL_THINKING)
    assert text == server.no_answer_text(_req(True))


def test_length_with_no_words_gets_line_plain(monkeypatch) -> None:
    text, _ = _plain_text(monkeypatch, ALL_THINKING)
    assert text == server.no_answer_text(_req(False))


def _thinks_unless_told(body: dict) -> dict:
    """Words only when thinking is off, as Qwen does at a low cap."""
    if (body.get("chat_template_kwargs") or {}).get("enable_thinking") is False:
        return {"content": "Giá xăng E5 RON 92 hiện là 17.840 đồng/lít.", "finish": "stop"}
    return {"reasoning": "x" * 500, "finish": "length"}


NO_THINK_RETRY = [{"search": "giá xăng hôm nay", "finish": "tool_calls"}, _thinks_unless_told, _thinks_unless_told]


@pytest.mark.parametrize("stream", [True, False])
def test_empty_retry_asks_for_no_thinking(monkeypatch, stream: bool) -> None:
    text, _ = (_stream_text if stream else _plain_text)(monkeypatch, NO_THINK_RETRY)
    assert "17.840" in text and "chưa tổng hợp" not in text
    assert "chat_template_kwargs" not in _SEEN[0] and "chat_template_kwargs" not in _SEEN[1]
    assert _SEEN[2]["chat_template_kwargs"] == {"enable_thinking": False} and "tools" not in _SEEN[2]


def test_replay_news_falls_back_to_search_recording(monkeypatch, tmp_path) -> None:
    http, _ = _replay(monkeypatch, tmp_path, [{"ep": "search", "q": "tin tức hôm nay Việt Nam", "num": 10,
                                                "status": 200, "body": ORGANIC}])
    items = asyncio.run(server.search_serper(http, "tin tức hôm nay Việt Nam", "replay"))
    assert items and _NoNetwork.calls == 0 and server.RECORDED.misses == 0 and server.RECORDED.hits == 1


def _text_call(body: dict) -> dict:
    """The model writes its search call as text until it is told to answer."""
    if body["messages"][-1] == server.ANSWER_NOW:
        return {"content": "Giá xăng E5 RON 92 hiện là 17.840 đồng/lít.", "finish": "stop"}
    return {"content": '<tool_call>{"name": "web_search", "arguments": {"query": "giá xăng"}}</tool_call>', "finish": "stop"}


TEXT_CALLS = [{"search": "giá xăng hôm nay", "finish": "tool_calls"}, {"search": "giá xăng E5", "finish": "tool_calls"},
              _text_call, _text_call]


@pytest.mark.parametrize("stream", [True, False])
def test_text_call_retry_is_told_to_answer(monkeypatch, stream: bool) -> None:
    text, _ = (_stream_text if stream else _plain_text)(monkeypatch, TEXT_CALLS)
    assert "17.840" in text and "chưa tổng hợp" not in text
    assert _SEEN[-1]["messages"][-1] == server.ANSWER_NOW and "tools" not in _SEEN[-1]


@pytest.mark.parametrize("stream", [True, False])
def test_caller_thinking_setting_reaches_every_round(monkeypatch, stream: bool) -> None:
    """Voice sends enable_thinking=false: every round the layer makes must carry it."""
    monkeypatch.setattr(server, "fetch", _fake_fetch)
    body = {**_req(stream), "chat_template_kwargs": {"enable_thinking": False}, "max_tokens": 400}
    http = _upstream(TEXT_CALLS)
    if stream:
        async def run():
            async for _ in server.stream_search(http, body, {}):
                pass
        asyncio.run(run())
    else:
        asyncio.run(server.complete_search(http, body, {}))
    assert len(_SEEN) == 4
    assert all(b.get("chat_template_kwargs") == {"enable_thinking": False} and b.get("max_tokens") == 400 for b in _SEEN)
