"""Review a company, then ask to watch it: what an AI assistant does, with no model.

It holds a grant and not the person's session, so it can do only what the
person granted. It needs the official MCP client: python -m pip install mcp
"""
import asyncio
import os
import sys

import httpx2
from mcp import ClientSession
from mcp.client.streamable_http import streamable_http_client


async def main(company: str) -> None:
    url = os.environ.get("WATCHLIST_URL", "http://127.0.0.1:8080") + "/mcp"
    grant = {"Authorization": "Bearer " + os.environ["WATCHLIST_GRANT"]}
    async with httpx2.AsyncClient(headers=grant, timeout=30) as http:
        async with streamable_http_client(url, http_client=http) as (read, write):
            async with ClientSession(read, write) as app:
                await app.initialize()
                tools = (await app.list_tools()).tools
                print("Offered:", ", ".join(sorted(tool.name for tool in tools)))

                review = await app.call_tool("review_company", {"company": company})
                print("Reviewed:", review.structured_content)

                # The words are shown to the person as the assistant's own.
                # Nothing is decided by them.
                asked = await app.call_tool(
                    "watch_company",
                    {"company": company, "alert_above": 12.0},
                    meta={"reason": f"{company} rose on each of the last five days."},
                )
                print("Asked to watch:", asked.structured_content)


asyncio.run(main(sys.argv[1]))
