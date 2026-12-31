# A request dropped as its transaction starts loses nothing

On PostgreSQL, a request whose caller leaves at any moment of an `atomic:` block, its first included, takes no other request's writes with it.
