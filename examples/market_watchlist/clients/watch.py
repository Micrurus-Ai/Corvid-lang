"""Review a company, then watch it if it is steady. A script a person runs."""
import os
import sys

from models import CorvidClient, Ok, WatchRequest

client = CorvidClient(
    os.environ.get("WATCHLIST_URL", "http://127.0.0.1:8080"),
    session=os.environ["WATCHLIST_SESSION"],
    csrf=os.environ["WATCHLIST_CSRF"],
)
company = sys.argv[1]

review = client.review_company(company)
if not isinstance(review, Ok):
    sys.exit(review.error)
print(f"{company}: average {review.value.average}, swing {review.value.swing}")

request = WatchRequest(company=company, alert_above=review.value.average)
watched = client.watch_company(request)
if not isinstance(watched, Ok):
    sys.exit(watched.error)
print(f"Watching {watched.value.company} above {request.alert_above}")
