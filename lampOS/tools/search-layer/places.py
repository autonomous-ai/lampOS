"""Places for the wrong-place check: countries with their names, and cities with their country.
Names are matched as whole words after accents are stripped ("Hà Nội" is "ha noi"). Names that are
also common words ("Nice", "Reading", "Split") are left out on purpose."""

from __future__ import annotations

import re
import unicodedata
from urllib.parse import unquote, urlsplit

# country: other names (the key is also a name)
COUNTRIES = {
    "vietnam": ["viet nam", "vn", "vm"], "japan": ["nhat ban"], "china": ["trung quoc", "prc"],
    "south korea": ["korea", "han quoc", "republic of korea"], "north korea": ["dprk", "trieu tien"],
    "taiwan": ["dai loan"], "thailand": ["thai lan"], "laos": [], "cambodia": ["campuchia"],
    "malaysia": [], "singapore": [], "indonesia": [], "philippines": ["philippine"], "myanmar": ["burma"],
    "india": ["an do"], "pakistan": [], "bangladesh": [], "sri lanka": [], "nepal": [], "mongolia": [],
    "australia": [], "new zealand": [], "papua new guinea": ["png"], "fiji": [],
    "united states": ["usa", "united states of america", "america"],
    "canada": [], "mexico": [], "brazil": [], "argentina": [], "chile": [], "peru": [], "colombia": [],
    "venezuela": [], "ecuador": [], "bolivia": [], "uruguay": [], "paraguay": [], "cuba": [],
    "united kingdom": ["uk", "england", "scotland", "wales", "britain", "great britain"],
    "ireland": [], "france": ["phap"], "germany": ["deutschland"], "spain": ["tay ban nha"],
    "portugal": [], "italy": [], "netherlands": ["holland"], "belgium": [], "switzerland": [],
    "austria": [], "poland": [], "czech republic": ["czechia"], "slovakia": [], "hungary": [],
    "romania": [], "bulgaria": [], "greece": [], "turkey": ["turkiye"], "russia": [],
    "ukraine": [], "belarus": [], "sweden": [], "norway": [], "denmark": [], "finland": [],
    "iceland": [], "estonia": [], "latvia": [], "lithuania": [], "croatia": [], "serbia": [],
    "slovenia": [], "israel": [], "egypt": [], "saudi arabia": [], "united arab emirates": ["uae"],
    "qatar": [], "kuwait": [], "iran": [], "iraq": [], "jordan": [], "lebanon": [], "syria": [],
    "south africa": [], "nigeria": [], "kenya": [], "ethiopia": [], "morocco": [], "algeria": [],
    "tunisia": [], "ghana": [], "tanzania": [], "uganda": [], "kazakhstan": [], "uzbekistan": [],
}
# Short codes are too common in text: only in a URL's path or query, never its domain. Vietnamese
# one-syllable country names (Mỹ, Ý, Úc, Anh, Đức, Nga) are left out: "my", "anh" are everyday
# words once accents are stripped. "us" is left out: "/en-us/" is a locale, not a place.
URL_ONLY = {"vn", "vm", "uk", "png"}

CITIES = {
    "vietnam": ["hanoi", "ha noi", "ho chi minh city", "ho chi minh", "hcmc", "hcm", "tp hcm", "tphcm", "saigon",
                "sai gon", "da nang", "hai phong", "can tho", "hue", "nha trang", "da lat", "dalat", "vung tau",
                "quy nhon", "ha long", "bien hoa", "buon ma thuot"],
    "japan": ["tokyo", "osaka", "kyoto", "yokohama", "nagoya", "sapporo", "fukuoka", "kobe", "hiroshima"],
    "china": ["beijing", "shanghai", "guangzhou", "shenzhen", "chengdu", "wuhan", "hangzhou", "xian",
              "chongqing", "nanjing", "hong kong", "macau"],
    "south korea": ["seoul", "busan", "incheon", "daegu"], "taiwan": ["taipei", "kaohsiung", "taichung"],
    "thailand": ["bangkok", "chiang mai", "phuket", "pattaya"], "laos": ["vientiane", "luang prabang"],
    "cambodia": ["phnom penh", "siem reap"], "malaysia": ["kuala lumpur", "penang", "johor bahru"],
    "indonesia": ["jakarta", "bali", "surabaya", "bandung"], "philippines": ["manila", "cebu", "davao", "quezon city"],
    "myanmar": ["yangon", "mandalay"], "india": ["delhi", "new delhi", "mumbai", "bangalore", "bengaluru",
                                              "chennai", "kolkata", "hyderabad", "pune"],
    "pakistan": ["karachi", "lahore", "islamabad"], "bangladesh": ["dhaka"],
    "australia": ["sydney", "melbourne", "brisbane", "perth", "adelaide", "canberra"],
    "new zealand": ["auckland", "wellington", "christchurch"],
    "united states": ["new york", "los angeles", "chicago", "houston", "phoenix", "philadelphia",
                      "san antonio", "san diego", "dallas", "san francisco", "seattle", "boston", "miami",
                      "denver", "austin", "atlanta", "washington dc", "las vegas", "portland", "detroit",
                      "honolulu", "texas", "california", "florida", "oregon", "nevada", "arizona", "ohio",
                      "illinois", "michigan", "hawaii", "alaska", "colorado"],
    "canada": ["toronto", "vancouver", "montreal", "ottawa", "calgary"], "mexico": ["mexico city", "cancun", "guadalajara"],
    "brazil": ["sao paulo", "rio de janeiro", "brasilia"], "argentina": ["buenos aires"], "peru": ["lima"],
    "chile": ["santiago"], "colombia": ["bogota", "medellin"], "ecuador": ["quito"],
    "united kingdom": ["london", "manchester", "birmingham", "edinburgh", "glasgow", "liverpool"],
    "ireland": ["dublin"], "france": ["paris", "lyon", "marseille", "toulouse", "bordeaux"],
    "germany": ["berlin", "munich", "hamburg", "frankfurt", "cologne"], "spain": ["madrid", "barcelona", "seville", "valencia"],
    "portugal": ["lisbon", "porto"], "italy": ["rome", "milan", "naples", "venice", "florence", "turin"],
    "netherlands": ["amsterdam", "rotterdam"], "belgium": ["brussels"], "switzerland": ["zurich", "geneva", "bern"],
    "austria": ["vienna"], "poland": ["warsaw", "krakow"], "czech republic": ["prague"], "hungary": ["budapest"],
    "greece": ["athens"], "turkey": ["istanbul", "ankara"], "russia": ["moscow", "saint petersburg"],
    "ukraine": ["kyiv", "kiev"], "sweden": ["stockholm"], "norway": ["oslo"], "denmark": ["copenhagen"],
    "finland": ["helsinki"], "egypt": ["cairo"], "united arab emirates": ["dubai", "abu dhabi"],
    "israel": ["tel aviv", "jerusalem"], "kenya": ["nairobi"], "south africa": ["johannesburg", "cape town"],
    "nigeria": ["lagos"], "saudi arabia": ["riyadh", "jeddah"],
}


def norm(text: str) -> str:
    """Lower case, accents stripped (đ is d), anything else a space: ' ha noi viet nam '."""
    text = unicodedata.normalize("NFKD", (text or "").replace("đ", "d").replace("Đ", "D"))
    text = "".join(c for c in text if not unicodedata.combining(c)).lower()
    return " " + " ".join(re.findall(r"[a-z0-9]+", text)) + " "


_NAMES: list[tuple[str, str, str | None]] = []  # (name, country, city or None)
for _country, _others in COUNTRIES.items():
    for _name in [_country, *_others]:
        _NAMES.append((_name, _country, None))
for _country, _cities in CITIES.items():
    for _name in _cities:
        _NAMES.append((_name, _country, _name))
_CANON = {}  # city alias -> one name per city ("ha noi" and "hanoi" are the same city)
for _country, _cities in CITIES.items():
    for _name in _cities:
        _CANON.setdefault(_name, _name)
for _a, _b in (("ha noi", "hanoi"), ("ho chi minh", "ho chi minh city"), ("hcmc", "ho chi minh city"),
               ("tp hcm", "ho chi minh city"), ("hcm", "ho chi minh city"), ("tphcm", "ho chi minh city"), ("saigon", "ho chi minh city"),
               ("sai gon", "ho chi minh city"), ("dalat", "da lat"), ("new delhi", "delhi"),
               ("bengaluru", "bangalore"), ("kiev", "kyiv")):
    _CANON[_a] = _b


def places(text: str, url: str = "") -> tuple[set[str], set[str]]:
    """The (cities, countries) a text and URL name. A city also counts for its country only when
    the caller asks for it (see matches)."""
    parts = urlsplit(url or "")
    body, link = norm(text), norm(unquote(f"{parts.path} {parts.query}"))
    cities: set[str] = set()
    countries: set[str] = set()
    for name, country, city in _NAMES:
        needle = f" {name} "
        hit = needle in link or (name not in URL_ONLY and needle in body)
        if not hit:
            continue
        if city:
            cities.add(_CANON.get(city, city))
        else:
            countries.add(country)
    return cities, countries


def city_country(city: str) -> str | None:
    for country, cities in CITIES.items():
        if city in cities:
            return country
    return None


def matches(asked: tuple[set[str], set[str]], found: tuple[set[str], set[str]]) -> bool | None:
    """True: the result is about an asked place. False: it names only other places. None: it
    names no place at all (kept, no score)."""
    a_cities, a_countries = asked
    f_cities, f_countries = found
    if not f_cities and not f_countries:
        return None
    for city in a_cities & f_cities:
        if not f_countries or city_country(city) in f_countries:
            return True  # the asked city, in the asked city's country (not Hanoi, Papua New Guinea)
    for city in a_cities - f_cities:
        if f_cities:
            continue  # names another city of its own: a different place
        if city_country(city) in f_countries:
            return True  # names the asked city's country and no other city
    f_all = f_countries | {c for c in (city_country(x) for x in f_cities) if c}
    if a_countries & f_all:
        return True
    return False
