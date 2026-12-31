# A narrower query gets its index in one migration

When a query comes to filter by fewer columns than it did, one `corvid migrate plan` drops the index it no longer needs and makes the one it does. Before, the first migration only dropped the old one, and a second plan was needed before the server would start.
