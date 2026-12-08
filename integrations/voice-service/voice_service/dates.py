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


EN_ONES = ["zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve",
           "thirteen", "fourteen", "fifteen", "sixteen", "seventeen", "eighteen", "nineteen"]
EN_TENS = {2: "twenty", 3: "thirty", 4: "forty", 5: "fifty"}
VI_ONES = ["không", "một", "hai", "ba", "bốn", "năm", "sáu", "bảy", "tám", "chín"]


def _en(n: int) -> str:
    if n < 20:
        return EN_ONES[n]
    return EN_TENS[n // 10] + (f"-{EN_ONES[n % 10]}" if n % 10 else "")


def _vi(n: int) -> str:
    if n < 10:
        return VI_ONES[n]
    tens, one = divmod(n, 10)
    head = "mười" if tens == 1 else f"{VI_ONES[tens]} mươi"
    if one == 0:
        return head
    tail = "lăm" if one == 5 else "mốt" if one == 1 and tens > 1 else "tư" if one == 4 and tens > 1 else VI_ONES[one]
    return f"{head} {tail}"


def vi_part(hour: int) -> str:
    return ("đêm" if hour < 5 or hour >= 22 else "sáng" if hour < 11 else "trưa" if hour < 13 else "chiều"
            if hour < 18 else "tối")


def spoken_time(t: dt.datetime, lang: str = "en") -> str:
    """The clock time in words, ready to be said as it is ("twelve fifty-nine AM", "không giờ năm mươi chín phút
    đêm"), so the model copies the time instead of working it out: from "12:59 AM" it said "one fifty-nine", and
    from "0 giờ 59 phút" "mười một giờ năm mươi chín phút tối hôm qua"."""
    if lang == "vi":
        minutes = f" {_vi(t.minute)} phút" if t.minute else ""
        return f"{_vi(t.hour)} giờ{minutes} {vi_part(t.hour)}"
    hour = _en(t.hour % 12 or 12)
    minutes = " o'clock" if t.minute == 0 else f" oh {_en(t.minute)}" if t.minute < 10 else f" {_en(t.minute)}"
    return f"{hour}{minutes} {'AM' if t.hour < 12 else 'PM'}"


_MONTH_NAMES = ["january", "february", "march", "april", "may", "june", "july", "august", "september", "october",
                "november", "december"]
_MON = r"(jan(?:uary)?|feb(?:ruary)?|mar(?:ch)?|apr(?:il)?|may|jun(?:e)?|jul(?:y)?|aug(?:ust)?|sep(?:t(?:ember)?)?|oct(?:ober)?|nov(?:ember)?|dec(?:ember)?)"
_ORD = r"(\d{1,2})(?:st|nd|rd|th)?"
_DAY_MENTION = re.compile(
    rf"\b{_MON}\.?\s+{_ORD}\b(?!\s*:)|\b(?:the\s+)?{_ORD}\s+(?:of\s+)?{_MON}\b|\bngày\s+(\d{{1,2}})\s*(?:tháng|/)\s*(\d{{1,2}})\b"
    rf"|\b(\d{{1,2}})/(\d{{1,2}})\b|\b(?:on|by|until|before|after)\s+the\s+(\d{{1,2}})(?:st|nd|rd|th)\b"
    rf"|\bngày\s+(?:mùng\s+)?(\d{{1,2}})\b(?!\s*(?:tháng|/))",
    re.IGNORECASE)


def _month(name: str) -> int:
    return next(i + 1 for i, m in enumerate(_MONTH_NAMES) if m.startswith(name.lower()[:3]))


def _nearest(today: dt.date, month: int, d: int) -> dt.date | None:
    """The date with that month and day nearest to today (the year is never said)."""
    best = None
    for y in (today.year - 1, today.year, today.year + 1):
        try:
            c = dt.date(y, month, d)
        except ValueError:
            continue
        if best is None or abs((c - today).days) < abs((best - today).days):
            best = c
    return best


def _far(days: int) -> str:
    if days == 0:
        return "today"
    if days == 1:
        return "tomorrow"
    if days == -1:
        return "yesterday"
    return f"in {days} days" if days > 0 else f"{-days} days ago"


def mark_days(text: str, today: dt.date) -> str:
    """Each date in a stored fact or note followed by its weekday and how far it is from today: "launches on
    December 10th (Thu 10 Dec, in 2 days)". Told "what do I have today", the vi opener named the stored events'
    days (the 10th, 20 and 30 November) as today on up to 9 of 10."""
    def mark(m: re.Match) -> str:
        g = m.groups()
        if (g[0] or g[3] or "").lower() == "may" and "May" not in m.group(0):
            return m.group(0)                                  # "I may 5 times": the verb, not the month
        if re.search(r"\b(mon|tue|wed|thu|fri|sat|sun)\w*,?\s*$", m.string[:m.start()], re.IGNORECASE) \
                or m.string[m.end():].lstrip().startswith("("):
            return m.group(0)                                  # its weekday already given ("said on Mon 7 Dec")
        try:
            if g[0]:
                when = _nearest(today, _month(g[0]), int(g[1]))
            elif g[3]:
                when = _nearest(today, _month(g[3]), int(g[2]))
            elif g[4]:
                when = _nearest(today, int(g[5]), int(g[4]))
            elif g[6]:
                when = _nearest(today, int(g[7]), int(g[6]))   # day/month, as Vietnamese writes it
            else:
                d = int(g[8] or g[9])                        # "on the 10th", "ngày 10": this month
                when = dt.date(today.year, today.month, d)
        except (ValueError, StopIteration):
            return m.group(0)
        if when is None:
            return m.group(0)
        return f"{m.group(0)} ({when:%a} {when.day} {when:%b}, {_far((when - today).days)})"
    return _DAY_MENTION.sub(mark, text)


def label(ts: str, tz_name: str = "UTC") -> str:
    """A stored ISO time as the person would say it: 'Sat 6 Dec, evening'."""
    try:
        t = dt.datetime.fromisoformat(ts).astimezone(ZoneInfo(tz_name))
    except Exception:  # noqa: BLE001
        return ""
    part = "night" if t.hour < 5 or t.hour >= 22 else "morning" if t.hour < 12 else "afternoon" if t.hour < 18 \
        else "evening"
    return f"{t:%a} {t.day} {t:%b}, {part}"
