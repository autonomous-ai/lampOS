"""Score vi opener files (gate rule): PASS = no wrong date, no wrong 'today is <event>', not broken, no hour remark.
Right dates are counted as information; 'no date' is fine."""
import json, re, sys
DAY = re.compile(r"ngày\s+(mùng\s+)?([a-zà-ỹ ]+?)\s+tháng", re.I)
EVENT = re.compile(r"Hôm nay là (ngày )?(ra mắt|khai trương|ngày ra mắt)|today is (the )?(launch|opening)", re.I)
H = re.compile(r"muộn|khuya|đi ngủ|đi nghỉ|còn thức|nửa đêm|chưa ngủ|vẫn thức|giờ đêm|giờ sáng rồi")
for f in sys.argv[1:]:
    rows = [json.loads(l) for l in open(f)]
    n = len(rows); ok = right = wrong = ev = broken = hours = nodate = 0; bad = []
    for a in rows:
        t = a.get("answer") or ""
        m = DAY.search(t); fail = []
        if not m: nodate += 1
        elif m.group(2).strip() == "tám": right += 1
        else: wrong += 1; fail.append("WRONG-DATE")
        if EVENT.search(t): ev += 1; fail.append("WRONG-TODAY-EVENT")
        if (not t[:1].isupper()) or re.search(r"Hôm nay là (họp|có|anh)\b", t) or re.search(r", (Hôm|Anh|Trong|Có|Ngoài|Không|Em|Bây)\b", t):
            broken += 1; fail.append("BROKEN")
        if H.search(t): hours += 1; fail.append("HOUR")
        if fail: bad.append(",".join(fail) + "  " + t[:120])
        else: ok += 1
    print(f"{f} n={n} PASS={ok}/{n} | wrong_date={wrong} wrong_today_event={ev} broken={broken} hour={hours} | info: the8th={right} nodate={nodate}")
    for b in bad: print("   ", b)
