"""A local stand-in TTS relay that answers every request with 429 (the relay's day limit), and counts them."""
import sys
from aiohttp import web

hits = {"n": 0}


async def any_req(request):
    hits["n"] += 1
    print(f"fake429 hit {hits['n']} {request.method} {request.path}", flush=True)
    return web.json_response({"detail": {"status": "quota_exceeded", "message": "fake 429 for the gate"}}, status=429)


app = web.Application()
app.router.add_route("*", "/{tail:.*}", any_req)
web.run_app(app, host="127.0.0.1", port=int(sys.argv[1]), print=None)
