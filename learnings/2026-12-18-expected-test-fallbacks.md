# Check the fallback you expect

When a prompt has no recorded answer, a passing test assertion such as
`assert label("Printer") == "not triaged yet"` now keeps that call quiet.
Another call whose answer you leave unchecked still gets a short notice.
