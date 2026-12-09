"""Check whether declared tools reach the rendered local prompt and the returned call."""
import json
from urllib.error import HTTPError
from urllib.request import ProxyHandler, Request, build_opener


def probe(port):
    base = f"http://127.0.0.1:{int(port)}"
    client = build_opener(ProxyHandler({}))

    def post(path, data):
        request = Request(base + path, json.dumps(data).encode(), {"Content-Type": "application/json"})
        try:
            with client.open(request, timeout=90) as response:
                return response.status, json.load(response)
        except HTTPError as error:
            return error.code, json.load(error)

    tool = {"type": "function", "function": {"name": "local_clock", "description": "Read the time here.",
            "parameters": {"type": "object", "properties": {}}}}
    messages = [
        {"role": "system", "content": "You are a clock assistant. Use the available tool to read the exact time. Never guess."},
        {"role": "user", "content": "Use the clock tool. What is the exact time here?"},
    ]
    prompts = []
    for declared in (False, True):
        body = {"messages": messages}
        if declared:
            body["tools"] = [tool]
        status, response = post("/apply-template", body)
        if status != 200:
            raise ValueError(f"template inspection returned {status}")
        prompt = response["prompt"]
        prompts.append(prompt)
        yield dict(test="render", declared=declared, rendered_bytes=len(prompt.encode()),
                   names_tool="local_clock" in prompt)
    yield dict(test="compare", identical_rendering=prompts[0] == prompts[1])
    for forced in (False, True):
        body = dict(messages=messages, tools=[tool], temperature=0, max_tokens=96)
        if forced:
            body["tool_choice"] = {"type": "function", "function": {"name": "local_clock"}}
        status, response = post("/v1/chat/completions", body)
        if status != 200:
            yield dict(test="required_clock", forced=forced, http=status)
            continue
        item = response["choices"][0]
        message = item["message"]
        calls = message.get("tool_calls") or []
        yield dict(test="required_clock", forced=forced, http=status,
                   called=[c["function"]["name"] for c in calls],
                   text=bool(message.get("content")), finish=item["finish_reason"])


if __name__ == "__main__":
    import argparse
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("loopback_port", type=int)
    for row in probe(parser.parse_args().loopback_port):
        print(json.dumps(row))
