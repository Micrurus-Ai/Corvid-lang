"""Acceptance of ordinary typed actions over the already-mounted live subscription."""
from contextlib import ExitStack

from playwright.sync_api import expect
from serve_test_session import seed_session, set_role


def exercise_actions(browser, prepare_browser, url, auth, secret, root):
    posts = []

    def open_board(stack, name, edit):
        headers = seed_session(auth, name, "public", secret)
        set_role(auth, name, "board_member", True)
        if edit:
            set_role(auth, name, "board_editor", True)
        context = browser.new_context()
        stack.callback(context.close)
        page = context.new_page()
        prepare_browser(page, context, url, headers, root)
        page.on("request", lambda req: posts.append(req.url) if req.method == "POST" and "/actions/" in req.url else None)
        page.goto(url + "/boards/42")
        page.wait_for_function("sockets.some(s => s.protocol === 'corvid.live.v2' && s.received?.some(f => f.type === 'snapshot'))")
        page.evaluate("""async () => {
            const { Api } = await import('/test/api.js');
            const { CorvidClient } = await import('/test/index.js');
            window.api = new Api(new CorvidClient({ baseUrl: location.origin }));
        }""")
        return page

    with ExitStack() as stack:
        editor = open_board(stack, "live-editor", True)
        reader = open_board(stack, "live-reader", False)
        titles = reader.locator("corvid-live li [data-record-text]")
        form = editor.locator("form[data-corvid-action=rename_card]")
        form.locator('[name=title]').fill("Form edit")
        form.get_by_role("button", name="Rename card").click()
        expect(form.get_by_role("status")).to_have_text("Action completed.")
        expect(titles).to_have_text(["Form edit"])
        assert editor.evaluate("sockets.length === 1 && sockets[0].frames.filter(f => f.type === 'call').length === 1")
        check = editor.locator("form[data-corvid-action=check_edit]")
        check.get_by_role("button", name="Check edit").click()
        expect(check.get_by_role("status")).to_have_text("Read the current card before editing.")
        change = {"board": 42, "card": 1, "title": "Generated edit"}
        assert editor.evaluate("c => api.rename_card(c)", change) == change["title"]
        expect(titles).to_have_text(["Generated edit"])
        attempt = "async c => { try { await api.rename_card(c); return 0; } catch (e) { return e.status; } }"
        assert reader.evaluate(attempt, change) == 403
        assert editor.evaluate(attempt, {**change, "card": 0}) == 400
        # The wire's CSRF value is an input, never the session's trusted token.
        bad_csrf = editor.evaluate("""async change => {
            const socket = sockets[0], send = socket.send.bind(socket);
            socket.send = raw => {
                const f = JSON.parse(raw);
                if (f.type === "call") f.csrf = "incorrect";
                send(JSON.stringify(f));
            };
            try { await api.rename_card(change); return 0; }
            catch (e) { return e.status; }
            finally { socket.send = send; }
        }""", change)
        assert bad_csrf == 403
        approval = editor.evaluate("() => api.request_review(1)")
        assert approval["kind"] == "approval_pending" and approval["approvalId"] and approval["poll"]
        editor.evaluate("window.dropNextReply = true")
        result = editor.evaluate("""async change => {
            try { await api.rename_card(change); return "unexpected"; }
            catch (e) { return e.name; }
        }""", {**change, "title": "Lost receipt"})
        assert result == "ActionOutcomeUnknown", result
        expect(titles).to_have_text(["Lost receipt"])
        editor.wait_for_function("sockets.length === 2 && sockets[1].received?.some(f => f.type === 'snapshot')")
        assert editor.evaluate("sockets[1].frames.every(f => f.type !== 'call')")
        # A handcrafted v1 call and a duplicate v2 identifier must never run.
        async_trial = """async proto => {
            const { csrfToken } = await import('/test/csrf.js');
            const ws = new WebSocket(location.origin.replace(/^http/, "ws") + "/.well-known/corvid/live", proto);
            const input = title => ({json: {board: 42, card: 1, title}});
            return new Promise((resolve, reject) => {
                const timer = setTimeout(() => { ws.close(); reject(new Error("Expected protocol close")); }, 5000);
                const send = title => ws.send(JSON.stringify({type:"call",call:1,action:"rename_card",input:input(title),csrf:csrfToken()}));
                ws.addEventListener("open", () => send(proto === "corvid.live.v1" ? "v1 write" : "First call"));
                ws.addEventListener("message", event => {
                    if (JSON.parse(event.data).type === "action_result") send("duplicate write");
                });
                ws.addEventListener("close", event => {clearTimeout(timer); resolve(event.code);});
            });
        }"""
        assert editor.evaluate(async_trial, "corvid.live.v1") == 1002
        expect(titles).to_have_text(["Lost receipt"])
        assert editor.evaluate(async_trial, "corvid.live.v2") == 1002
        expect(titles).to_have_text(["First call"])
        assert posts == [], posts
    print("Two sessions verified Corvid and TypeScript actions, validation, permissions, CSRF, approval and lost replies.")
