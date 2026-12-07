"""Relative dates in what the person says ("yesterday", "last night", "last week", "on Monday", "hôm qua"), turned
into a time range in the person's timezone, so memory can be read by date as well as by meaning."""
import datetime as dt
import re
from zoneinfo import ZoneInfo

WEEKDAYS = {
    "en": ["monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday"],
    "vi": ["thứ hai", "thứ ba", "thứ tư", "thứ năm", "thứ sáu", "thứ bảy", "chủ nhật"],
}
MONTHS = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"]


def _day(d: dt.date, tz) -> tuple[dt.datetime, dt.datetime]:
    start = dt.datetime.combine(d, dt.time(), tz)
    return start, start + dt.timedelta(days=1)


def _span(d0: dt.date, d1: dt.date, tz) -> tuple[dt.datetime, dt.datetime]:
    """d0 to d1, both days included."""
    return _day(d0, tz)[0], _day(d1, tz)[1]


def resolve(text: str, now: dt.datetime, tz_name: str = "UTC") -> tuple[dt.datetime, dt.datetime, str] | None:
    """The time range a phrase in `text` refers to (start, end, the phrase), or None. `now` is aware."""
    try:
        tz = ZoneInfo(tz_name)
    except Exception:  # noqa: BLE001
        tz = dt.timezone.utc
    now = now.astimezone(tz)
    today = now.date()
    t = " ".join(text.lower().split())

    def has(*pats):
        for p in pats:
            m = re.search(rf"(?<!\w){p}(?!\w)", t)
            if m:
                return m.group(0)
        return None

    # Evenings and nights run 18:00 to 04:00 the next morning.
    if p := has("last night", "yesterday (?:night|evening)", "tối qua", "đêm qua", "tối hôm qua", "đêm hôm qua"):
        y = today - dt.timedelta(days=1)
        s = dt.datetime.combine(y, dt.time(18), tz)
        return s, s + dt.timedelta(hours=10), p
    if p := has("this morning", "sáng nay"):
        return dt.datetime.combine(today, dt.time(4), tz), dt.datetime.combine(today, dt.time(12), tz), p
    if p := has("tonight", "this evening", "tối nay"):
        return dt.datetime.combine(today, dt.time(18), tz), now, p
    if p := has("the day before yesterday", "hôm kia"):
        return (*_day(today - dt.timedelta(days=2), tz), p)
    if p := has("yesterday", "hôm qua"):
        return (*_day(today - dt.timedelta(days=1), tz), p)
    if p := has("today", "hôm nay"):
        return _day(today, tz)[0], now, p
    if p := has(r"(\d+|two|three|four|five|six) days ago", r"(\d+) ngày trước"):
        words = {"two": 2, "three": 3, "four": 4, "five": 5, "six": 6}
        n = re.search(r"\d+|two|three|four|five|six", p).group(0)
        n = int(words.get(n, n))
        return (*_day(today - dt.timedelta(days=n), tz), p)
    monday = today - dt.timedelta(days=today.weekday())
    if p := has("last weekend", "cuối tuần trước", "cuối tuần rồi", "cuối tuần qua"):
        sat = monday - dt.timedelta(days=2)
        return (*_span(sat, sat + dt.timedelta(days=1), tz), p)
    if p := has("this weekend", "cuối tuần này"):
        sat = monday + dt.timedelta(days=5)
        return (*_span(sat, sat + dt.timedelta(days=1), tz), p)
    if p := has("last week", "the past week", "past few days", "tuần trước", "tuần rồi", "tuần qua", "mấy hôm trước",
                "mấy ngày trước"):
        if p in ("the past week", "past few days", "mấy hôm trước", "mấy ngày trước"):
            return _day(today - dt.timedelta(days=7), tz)[0], now, p
        return (*_span(monday - dt.timedelta(days=7), monday - dt.timedelta(days=1), tz), p)
    if p := has("this week", "tuần này"):
        return _day(monday, tz)[0], now, p
    if p := has("last month", "tháng trước"):
        first = today.replace(day=1)
        prev = (first - dt.timedelta(days=1)).replace(day=1)
        return (*_span(prev, first - dt.timedelta(days=1), tz), p)
    for lang in ("en", "vi"):
        for i, name in enumerate(WEEKDAYS[lang]):
            if p := has(("(?:on |last )?" if lang == "en" else "") + name):
                back = (today.weekday() - i) % 7 or 7          # the most recent past one
                return (*_day(today - dt.timedelta(days=back), tz), p)
    # "on the 5th", "5 Dec", "Dec 5", "ngày 5"
    m = re.search(r"(?<!\w)(?:on )?(?:the )?(\d{1,2})(?:st|nd|rd|th)?(?: of)? (" + "|".join(MONTHS) + r")\w*", t) \
        or re.search(r"(?<!\w)(" + "|".join(MONTHS) + r")\w* (\d{1,2})(?:st|nd|rd|th)?(?!\w)", t)
    if m:
        a, b = m.groups()
        day, mon = (int(a), b) if a.isdigit() else (int(b), a)
        try:
            d = dt.date(today.year, MONTHS.index(mon[:3]) + 1, day)
        except ValueError:
            return None
        if d > today:
            d = d.replace(year=d.year - 1)
        return (*_day(d, tz), m.group(0))
    m = re.search(r"(?<!\w)(?:on the |the )(\d{1,2})(?:st|nd|rd|th)(?!\w)|(?<!\w)ngày (\d{1,2})(?!\w)", t)
    if m:
        day = int(m.group(1) or m.group(2))
        d = today.replace(day=1)
        try:
            d = today.replace(day=day)
        except ValueError:
            return None
        if d > today:
            prev = (today.replace(day=1) - dt.timedelta(days=1))
            try:
                d = prev.replace(day=day)
            except ValueError:
                return None
        return (*_day(d, tz), m.group(0))
    return None


def day(text: str) -> str:
    """A stored date or time ("2026-12-07", "2026-12-07T19:05:00+07:00") as its day with the weekday already worked
    out ("Mon 7 Dec"), so the model never computes a weekday itself; anything else is returned as it is."""
    try:
        d = dt.date.fromisoformat(text[:10])
    except (TypeError, ValueError):
        return text
    return f"{d:%a} {d.day} {d:%b}"


def label(ts: str, tz_name: str = "UTC") -> str:
    """A stored ISO time as the person would say it: 'Sat 6 Dec, evening'."""
    try:
        t = dt.datetime.fromisoformat(ts).astimezone(ZoneInfo(tz_name))
    except Exception:  # noqa: BLE001
        return ""
    part = "night" if t.hour < 5 or t.hour >= 22 else "morning" if t.hour < 12 else "afternoon" if t.hour < 18 \
        else "evening"
    return f"{t:%a} {t.day} {t:%b}, {part}"
