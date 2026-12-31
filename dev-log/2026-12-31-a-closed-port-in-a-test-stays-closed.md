# A closed port in a test stays closed

`an_mcp_servers_address_is_shown_without_its_secrets` failed once on 31 December, in the CI run of a pull request that does not touch it (#1764): "reading response failed" where nothing should have answered. The test asked the system for a free port and gave it back, and a stand-in server of a test beside it was given that port.

Three test files now share `tests/support/closed_port.rs`, which takes a port and does not listen on it: every connection is refused, and no other test can be given it. A test holds that.

Three helpers in `corvid-cli/tests` also give a port back, for a server the test then starts there. They are left: the server itself has to take the port, and one that cannot says so.
