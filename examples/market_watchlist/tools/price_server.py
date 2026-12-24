"""A small price tool that speaks the Model Context Protocol.

It stands in for a tool someone else runs. The prices are made up and never
change, so the example gives the same answers with no key and no network.
It needs nothing but Python.
"""
import json
import sys

PRICES = {
    "Acme": [118.0, 121.5, 119.0, 124.0, 131.5],
    "Globex": [42.0, 41.5, 43.0, 42.5, 42.0],
    "Initech": [9.0, 9.5, 10.0, 10.5, 11.0],
}

TOOL = {
    "name": "closing_prices",
    "description": "A company's recent closing prices, oldest first, as `{\"prices\": [...]}`.",
    "inputSchema": {
        "type": "object",
        "properties": {
            "company": {"type": "string"},
            "days": {"type": "integer"},
        },
        "required": ["company", "days"],
    },
}


def call(arguments):
    company, days = arguments["company"], arguments["days"]
    if company not in PRICES:
        known = ", ".join(PRICES)
        return {"content": [{"type": "text", "text": f"No prices for {company}. Known: {known}."}], "isError": True}
    recent = PRICES[company][-days:] if days > 0 else []
    return {"content": [{"type": "text", "text": json.dumps({"prices": recent})}]}


def answer(request):
    method = request["method"]
    if method == "initialize":
        return {
            "protocolVersion": request["params"]["protocolVersion"],
            "capabilities": {"tools": {}},
            "serverInfo": {"name": "prices", "version": "1.0.0"},
        }
    if method == "tools/list":
        return {"tools": [TOOL]}
    if method == "tools/call":
        return call(request["params"]["arguments"])
    return None


for line in sys.stdin:
    request = json.loads(line)
    if "id" not in request:
        continue
    result = answer(request)
    reply = {"jsonrpc": "2.0", "id": request["id"]}
    if result is None:
        reply["error"] = {"code": -32601, "message": f"unknown method {request['method']}"}
    else:
        reply["result"] = result
    print(json.dumps(reply), flush=True)
