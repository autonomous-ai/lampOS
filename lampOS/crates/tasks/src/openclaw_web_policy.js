// lampOS's web policy for OpenClaw on the lamp, written by lamp-tasks
// (openclaw_config.rs) and loaded only while `web_search` goes through
// lamp-cloud. On lamp-ee17 (29 Nov) OpenClaw answered a news question with
// about 30 `exec` steps (curl of a news RSS feed, a Python scraper) and no
// `web_search` call while `web_search` was there and working. An `exec`
// command that reaches a search engine, a news site or a feed is blocked,
// with a reason that sends the model to `web_search` and `web_fetch`.
// lampOS writes this file; changes to it are written over.

// A search engine's or news site's host, only where a host stands: after
// `http(s)://`, `//` or `@` (then followed by a port, a path, a query, a
// quote, a space or the end), or bare at the start of a word when a path or
// a query follows (`curl wttr.in/Hanoi`). So `python3 weather.py`,
// `cnn.onnx` and `go get google.golang.org/grpc` are not lookups.
const NAMES =
  "google|bing|duckduckgo|yahoo|yandex|baidu|ecosia|startpage|qwant|brave|searx[a-z]*|news\\.ycombinator|bbc|cnn|reuters|apnews|nytimes|theguardian|bloomberg|cnbc|foxnews|nbcnews|washingtonpost|wsj|vnexpress|tuoitre|thanhnien|coinmarketcap|coingecko|weather|wttr|accuweather";
const HOST = `(?:[a-z0-9-]+\\.)*(?:${NAMES})\\.[a-z]{2,}(?:\\.[a-z]{2})?`;
const HOSTS = new RegExp(
  `(?:(?:https?:)?\\/\\/|@)${HOST}(?=[:/?#\\s'"\\\\)]|$)|(?:^|[\\s'"=(])${HOST}(?=[/?]|:\\d)`,
  "i",
);
// A search page or a feed, only inside a URL to a host (`//host/...`), so
// `cat data/feed.json` and `ls /feeds` are not lookups.
const PATHS =
  /\/\/(?:[^\s'"/?#]*\.)?rss\.|\/\/[^\s'"/?#]+[^\s'"]*?(?:\/(?:search|html)\/?\?(?:[^\s'"]*&)?q=|\/(?:rss|feeds?|atom)\b|[?&]format=(?:rss|atom)\b)/i;

export const REASON =
  "Blocked by the lamp: look things up with web_search, then web_fetch to read a page it found; never search or read news through exec.";

// Whether an `exec` call's command looks something up on the web.
export function webLookup(command) {
  return typeof command === "string" && (HOSTS.test(command) || PATHS.test(command));
}

export default {
  id: "lamp-web-policy",
  name: "Lamp web policy",
  description: "Web lookups go to web_search and web_fetch, never exec.",
  register(api) {
    api.on("before_tool_call", (event) => {
      if (event.toolName === "exec" && webLookup(event.params?.command)) {
        return { block: true, blockReason: REASON };
      }
    });
  },
};
