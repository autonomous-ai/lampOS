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
    # A past year ("năm 2025 mình đã kể gì?", "in 2025", "last year"): what was told then. This year or a later one is
    # a plan ("kế hoạch năm 2026"), not a time to read back.
    year = None
    if p := has("last year", "năm ngoái", "năm trước"):
        year = today.year - 1
    elif m := re.search(r"(?<!\w)(?:in|during|năm|hồi|từ) ((?:19|20)\d\d)(?!\w)", t):
        year, p = int(m.group(1)), m.group(0)
    if year and year < today.year:
        return dt.datetime(year, 1, 1, tzinfo=tz), dt.datetime(year + 1, 1, 1, tzinfo=tz), p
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


def vi_year(y: int) -> str:
    """A year in words as it is read: 2026 -> "hai nghìn không trăm hai mươi sáu", 2005 -> "hai nghìn không trăm lẻ
    năm", 2000 -> "hai nghìn"."""
    th, rest = divmod(y, 1000)
    hu, low = divmod(rest, 100)
    out = f"{_vi(th)} nghìn"
    if rest:
        out += f" {VI_ONES[hu]} trăm"
        if low:
            out += f" {'lẻ ' if low < 10 else ''}{_vi(low)}"
    return out


def vi_hour(hour: int) -> str:
    """The hour as said with its part of the day: 0 -> "mười hai", 13 -> "một", 23 -> "mười một"."""
    return _vi(hour % 12 or 12)


def vi_clock(t: dt.datetime) -> str:
    """Hours and minutes in words, without the part of the day: "một giờ lẻ một phút", "mười hai giờ hai mươi phút"."""
    minutes = f" lẻ {_vi(t.minute)} phút" if 0 < t.minute < 10 else f" {_vi(t.minute)} phút" if t.minute else ""
    return f"{vi_hour(t.hour)} giờ{minutes}"


def vi_part(hour: int) -> str:
    return ("đêm" if hour < 5 or hour >= 22 else "sáng" if hour < 11 else "trưa" if hour < 13 else "chiều"
            if hour < 18 else "tối")


def spoken_time(t: dt.datetime, lang: str = "en") -> str:
    """The clock time in words, ready to be said as it is ("twelve fifty-nine AM", "không giờ năm mươi chín phút
    đêm"), so the model copies the time instead of working it out: from "12:59 AM" it said "one fifty-nine", and
    from "0 giờ 59 phút" "mười một giờ năm mươi chín phút tối hôm qua"."""
    if lang == "vi":
        # As people say it, 12-hour with the part of the day: "mười hai giờ mười ba phút đêm" for 00:13 ("không giờ"
        # was rewritten as "mười ba giờ" or "chín giờ" on 3 of 5), "mười một giờ đêm" for 23:00.
        # Minutes 1-9 with "lẻ", as people say them: at 01:01 "một giờ một phút" came back as "một giờ lẻ phút" (the
        # model put the "lẻ" in and lost the number) on 3 of 10.
        return f"{vi_clock(t)} {vi_part(t.hour)}"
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
    rf"|\bngày\s+(?:mùng\s+)?(\d{{1,2}})\b(?!\s*(?:tháng|/))"
    # An ISO date as the memory stores it ("Team meeting 2026-12-08 at 10 AM"): told without a mark, the
    # model worked the day out itself.
    # A "2026-12-07:" prefix is the day it was stored (the server's UTC day), left as it is.
    rf"|\b(\d{{4}})-(\d{{2}})-(\d{{2}})\b(?![-\d:])",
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


def _far(days: int, lang: str = "en") -> str:
    if lang == "vi":
        named = {0: "hôm nay", 1: "ngày mai", -1: "hôm qua"}
        return named.get(days) or (f"{days} ngày nữa" if days > 0 else f"{-days} ngày trước")
    named = {0: "today", 1: "tomorrow", -1: "yesterday"}
    return named.get(days) or (f"in {days} days" if days > 0 else f"{-days} days ago")


def days_in(text: str, today: dt.date) -> list[int]:
    """How far from today each date written in the text is (0 = today)."""
    found = []
    _DAY_MENTION.sub(lambda m: found.append(_when(m, today)) or m.group(0), text)
    return [(w - today).days for w in found if w]


# A day mark already in stored text, from the day it was written ("launch on 2026-12-04 (today)"): stale now, so it
# goes before the marks of today are added.
_OLD_MARK = re.compile(
    r"\s*\((?:today|tomorrow|yesterday|in \d+ days|\d+ days ago|hôm nay|ngày mai|hôm qua|\d+ ngày nữa|\d+ ngày trước"
    r"|(?:mon|tue|wed|thu|fri|sat|sun) \d{1,2} [a-z]{3}, [^()]*|(?:thứ \w+|chủ nhật) \d{1,2}/\d{1,2}, [^()]*)\)",
    re.IGNORECASE)


def unmark(text: str) -> str:
    """Old marks out, nested ones too ("Dec 8 (today (Mon 7 Dec, yesterday, not today))" -> "Dec 8")."""
    for _ in range(3):
        text, n = _OLD_MARK.subn("", text)
        if not n:
            break
    return text


# A clock time right after a date ("2026-12-08 at 10 AM", "Dec 8, 10:00", "ngày 8/12 lúc 10 giờ sáng") or right
# before "today" ("10 AM today").
_AFTER_TIME = re.compile(r"\s*,?\s*(?:at|lúc|from|@)?\s*(\d{1,2})(?::(\d{2}))?\s*(a\.?m\.?|p\.?m\.?|giờ|h\b)?"
                         r"(?:\s*(sáng|trưa|chiều|tối|đêm))?", re.IGNORECASE)
_TIME_TODAY = re.compile(r"\b(\d{1,2})(?::(\d{2}))?\s*(a\.?m\.?|p\.?m\.?|giờ|h\b)?(?:\s*(sáng|trưa|chiều|tối|đêm))?"
                         r"\s+(today|hôm nay)\b", re.IGNORECASE)


def _clock(m: re.Match) -> dt.time | None:
    """The time a match names, or None when it is not clearly a time (a bare number)."""
    h, mins, mark, part = m.group(1), m.group(2), (m.group(3) or "").lower().replace(".", ""), (m.group(4) or "").lower()
    if not (mins or mark or part):
        return None
    h, mins = int(h), int(mins or 0)
    if mark in ("pm",) or (part in ("chiều", "tối") and h < 12) or (part == "trưa" and h < 11):
        h += 12 if h < 12 else 0
    elif mark == "am" and h == 12:
        h = 0
    return dt.time(h, mins) if h < 24 and mins < 60 else None


def _past_word(lang: str) -> str:
    return "đã qua" if lang == "vi" else "already past"


def mark_past_today(text: str, now: dt.datetime | None, lang: str = "en") -> str:
    """'10 AM today' -> '10 AM today (already past)' once that time has gone by."""
    if now is None:
        return text

    def mark(m: re.Match) -> str:
        t = _clock(m)
        return f"{m.group(0)} ({_past_word(lang)})" if t and t < now.time() else m.group(0)
    return _TIME_TODAY.sub(mark, text)


def _past_after(text: str, m: re.Match, now: dt.datetime | None) -> bool:
    """Today's date in `m` followed by a time that has already gone by ("2026-12-08 at 10 AM" at 14:02)."""
    if now is None:
        return False
    t = _AFTER_TIME.match(text, m.end())
    c = _clock(t) if t and t.group(0).strip() else None
    return bool(c) and c < now.time()


def mark_pin_days(text: str, today: dt.date, lang: str = "en", now: dt.datetime | None = None) -> str:
    """A pin's dates with their weekday, how far, and "not today" when they are not ("before Dec 10 (Thu 10 Dec, in 2
    days, not today) launch"): with only "(in 2 days)" the opener said "today is the spring sale launch" on 3 of 20.
    A pin's dates are worth saying (a launch in two days), so the pin is marked, never hidden."""
    def mark(m: re.Match) -> str:
        when = _when(m, today)
        if when is None:
            return m.group(0)
        days = (when - today).days
        if lang == "vi":
            thu = WEEKDAYS["vi"][when.weekday()]
            label = f"{thu} {when.day}/{when.month}, {_far(days, lang)}" + ("" if days == 0 else ", không phải hôm nay")
        else:
            label = f"{when:%a} {when.day} {when:%b}, {_far(days)}" + ("" if days == 0 else ", not today")
        if days == 0 and _past_after(m.string, m, now):
            label += f", {_past_word(lang)}"      # "Team meeting 2026-12-08 (Tue 8 Dec, today, already past) at 10 AM"
        return f"{m.group(0)} ({label})"
    return mark_past_today(_DAY_MENTION.sub(mark, unmark(text)), now, lang)


def day_label(d: dt.date, today: dt.date, lang: str = "en") -> str:
    """A day with its weekday and how far it is from today, "not today" when it is not: "Mon 7 Dec, yesterday, not
    today", "thứ hai 7/12, hôm qua, không phải hôm nay"."""
    days = (d - today).days
    if lang == "vi":
        return f"{WEEKDAYS['vi'][d.weekday()]} {d.day}/{d.month}, {_far(days, lang)}" + ("" if days == 0 else ", không phải hôm nay")
    return f"{d:%a} {d.day} {d:%b}, {_far(days)}" + ("" if days == 0 else ", not today")


# Words for a day said relative to when a pin was written: "tomorrow" in a pin from yesterday is today.
_RELATIVE = re.compile(r"\b(?:(tonight|today|this (?:morning|afternoon|evening))|(tomorrow)|(yesterday|last night))\b"
                       r"|(hôm nay|tối nay|sáng nay|chiều nay|trưa nay)|(ngày mai|sáng mai|chiều mai|tối mai|trưa mai)"
                       r"|(hôm qua|tối qua|đêm qua)", re.IGNORECASE)


def mark_relative(text: str, written: dt.date, today: dt.date, lang: str = "en") -> str:
    """A pin's "tomorrow" or "hôm nay" are from the day it was written: each gets that day's label ("team meeting
    tomorrow (Tue 8 Dec, today) at ten"), so a pin from yesterday is never read as about tomorrow or today wrongly. On
    the day it was written the words are left as they are."""
    if written == today or _DAY_MENTION.search(text):
        return text           # a date written in the text is what its "today" means ("2026-12-08 ... 10 AM today")

    def mark(m: re.Match) -> str:
        before = text[:m.start()]
        if before.count("(") > before.count(")"):
            return m.group(0)  # inside a mark already there ("Dec 8 (today)" stored with its mark)
        shift = 0 if (m.group(1) or m.group(4)) else 1 if (m.group(2) or m.group(5)) else -1
        return f"{m.group(0)} ({day_label(written + dt.timedelta(days=shift), today, lang)})"
    return _RELATIVE.sub(mark, text)


def mark_days(text: str, today: dt.date, lang: str = "en", now: dt.datetime | None = None) -> str:
    """Each date in a stored fact or note followed by how far it is from today, and nothing else that looks like a
    date: "launches on December 10th (in 2 days)", "Tối 20/11 (18 ngày trước)". Told "what do I have today", the vi
    opener named the stored events' days (the 10th, 20 November) as today; a mark that repeated the day and weekday
    ("(Fri 20 Nov, 18 days ago)") put one more date beside the date line."""
    def mark(m: re.Match) -> str:
        when = _when(m, today)
        if when is None:
            return m.group(0)
        days = (when - today).days
        past = f", {_past_word(lang)}" if days == 0 and _past_after(m.string, m, now) else ""
        return f"{m.group(0)} ({_far(days, lang)}{past})"
    return mark_past_today(_DAY_MENTION.sub(mark, unmark(text)), now, lang)


def _when(m: re.Match, today: dt.date) -> dt.date | None:
    """The date a mention means, the year nearest today; None for what is not a date."""
    g = m.groups()
    if (g[0] or g[3] or "").lower() == "may" and "May" not in m.group(0):
        return None                                        # "I may 5 times": the verb, not the month
    if re.search(r"\b(mon|tue|wed|thu|fri|sat|sun)\w*,?\s*$", m.string[:m.start()], re.IGNORECASE) \
            or m.string[m.end():].lstrip().startswith("("):
        return None                                        # its weekday already given ("said on Mon 7 Dec")
    try:
        if g[0]:
            when = _nearest(today, _month(g[0]), int(g[1]))
        elif g[3]:
            when = _nearest(today, _month(g[3]), int(g[2]))
        elif g[4]:
            when = _nearest(today, int(g[5]), int(g[4]))
        elif g[6]:
            when = _nearest(today, int(g[7]), int(g[6]))   # day/month, as Vietnamese writes it
        elif g[10]:
            when = dt.date(int(g[10]), int(g[11]), int(g[12]))
        else:
            d = int(g[8] or g[9])                        # "on the 10th", "ngày 10": this month
            when = dt.date(today.year, today.month, d)
    except (ValueError, StopIteration):
        return None
    return when


def label(ts: str, tz_name: str = "UTC") -> str:
    """A stored ISO time as the person would say it: 'Sat 6 Dec, evening'."""
    try:
        t = dt.datetime.fromisoformat(ts).astimezone(ZoneInfo(tz_name))
    except Exception:  # noqa: BLE001
        return ""
    part = "night" if t.hour < 5 or t.hour >= 22 else "morning" if t.hour < 12 else "afternoon" if t.hour < 18 \
        else "evening"
    return f"{t:%a} {t.day} {t:%b}, {part}"


_EN_N = {"an": 1, "one": 1, "two": 2, "three": 3, "four": 4, "five": 5, "six": 6, "seven": 7, "eight": 8,
         "nine": 9, "ten": 10, "fifteen": 15, "twenty": 20, "twenty-five": 25, "thirty": 30, "forty": 40,
         "forty-five": 45, "fifty": 50, "sixty": 60, "ninety": 90}
_VI_N = {"một": 1, "hai": 2, "ba": 3, "bốn": 4, "năm": 5, "sáu": 6, "bảy": 7, "tám": 8, "chín": 9, "mười": 10,
         "mười lăm": 15, "hai mươi": 20, "hai lăm": 25, "hai mươi lăm": 25, "ba mươi": 30, "bốn mươi": 40,
         "bốn lăm": 45, "bốn mươi lăm": 45, "năm mươi": 50, "sáu mươi": 60, "chín mươi": 90}
_EN_LATER = re.compile(r"\bin (\d{1,3}|" + "|".join(sorted(map(re.escape, _EN_N), key=len, reverse=True))
                       + r")\s+(minutes?|mins?|hours?)\b|\bin half an hour\b", re.IGNORECASE)
_VI_LATER = re.compile(r"(?:\bsau\s+)?(\d{1,3}|" + "|".join(sorted(_VI_N, key=len, reverse=True))
                       + r")\s+(phút|tiếng|giờ)(?:\s+nữa)?|nửa tiếng", re.IGNORECASE)


def later_line(words: str, now: dt.datetime, lang: str = "en") -> str:
    """The time a span from now ("in 10 minutes", "mười phút nữa") already in words, to be copied: at 13:03 "mười
    phút nữa" was worked out as "hai giờ mười ba phút chiều" (13 read as 2). Empty when no such span is said; a vi
    "N giờ" counts only with "sau" or "nữa" (else it is a clock time)."""
    if lang == "vi":
        m = _VI_LATER.search(words or "")
        if not m or (m.group(2) == "giờ" and not re.search(r"\bsau\s*$", words[:m.start()] + m.group(0)[:4])
                     and "nữa" not in m.group(0)):
            return ""
        if m.group(0).lower() == "nửa tiếng":
            minutes = 30
        else:
            n = int(m.group(1)) if m.group(1).isdigit() else _VI_N.get(m.group(1).lower(), 0)
            minutes = n * (60 if m.group(2) in ("tiếng", "giờ") else 1)
    else:
        m = _EN_LATER.search(words or "")
        if not m:
            return ""
        if m.group(1) is None:
            minutes = 30
        else:
            n = int(m.group(1)) if m.group(1).isdigit() else _EN_N.get(m.group(1).lower(), 0)
            minutes = n * (60 if m.group(2).lower().startswith("h") else 1)
    if not 0 < minutes <= 24 * 60:
        return ""
    at = spoken_time(now + dt.timedelta(minutes=minutes), lang)
    hours, mins = divmod(minutes, 60)
    if lang == "vi":
        span = f"{_vi(hours)} tiếng" if hours and not mins and hours < 100 else \
            f"{_vi(minutes)} phút" if minutes < 100 else f"{minutes} phút"
    else:
        span = (f"{_en(hours)} hour{'s' if hours > 1 else ''}" if hours and not mins and hours < 60 else
                f"{_en(minutes)} minutes" if minutes < 60 else f"{minutes} minutes")
    return f"{span} nữa là {at}" if lang == "vi" else f"in {span} it will be {at}"
