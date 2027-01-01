"""Run with Python Playwright and Chrome after pnpm build. All requests are intercepted."""

import unittest
from pathlib import Path
from urllib.parse import urlsplit

from playwright.sync_api import expect, sync_playwright

WEB = Path(__file__).resolve().parents[2] / "src/tingo/web"
PREVIEW = {"ok": False, "wecom": {"text": "x" * 4001, "limit": 4000, "summary": "#47", "destination": "test"}}
SUCCESS = {"ok": True, "message": "Sent to WeCom"}


class PushUI(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        pw = sync_playwright().start()
        cls.addClassCleanup(pw.stop)
        cls.browser = pw.chromium.launch(channel="chrome", args=["--host-resolver-rules=MAP * ~NOTFOUND"])
        cls.addClassCleanup(cls.browser.close)
        expect.set_options(timeout=1800)

    def setUp(self):
        self.page = self.browser.new_page(locale="en", reduced_motion="reduce", service_workers="block")
        self.addCleanup(self.page.close)
        self.page.set_default_timeout(2200)
        self.errors, self.calls = [], []
        self.page.on("pageerror", lambda e: self.errors.append(str(e)))
        self.page.route("**/*", self.route)
        self.q = self.page.locator
        self.page.goto("https://tingo.invalid/#/m/Alpha")
        self.q("#aPush").wait_for()

    def tearDown(self):
        self.assertFalse(self.errors)

    def route(self, route):
        url = urlsplit(route.request.url)
        if url.hostname != "tingo.invalid":
            return route.abort()
        path = url.path
        if path == "/" or path.startswith("/assets/"):
            return route.fulfill(path=WEB / (path[1:] or "index.html"))
        if "/push" in path:
            self.calls.append(route)
            return
        data = {
            "/api/config": {"ui_language": "en"},
            "/api/jobs": {"jobs": []},
            "/api/job": {"state": "idle"},
            "/api/meetings": [],
            "/api/env": {"version": "test"},
        }
        if path.endswith("/minutes/history"):
            return route.fulfill(json={"versions": [{"id": "42", "text": "Past", "saved_at": 1735732800000}]})
        if path.startswith("/api/meetings/"):
            name = path.split("/")[-1]
            data[path] = {
                "id": name,
                "title": name,
                "date": "2026-01-01",
                "time": "12:00",
                "speaker_list": [],
                "turns": [],
                "minutes": "Sample",
                "has_transcript": True,
                "tags": [],
            }
        route.fulfill(json=data.get(path, {}))

    def submit(self, selector="#aPush"):
        with self.page.expect_request("**/push**"):
            self.q(selector).click()
        return self.calls[-1]

    def editor(self):
        self.submit().fulfill(json=PREVIEW)
        self.q("#pushText").fill("my edit")

    def test_pending_origin(self):
        first = self.submit()
        self.page.evaluate("location.hash = '#/m/Beta'")
        expect(self.q(".detail-head h1")).to_contain_text("Beta")
        expect(self.q("#aPush")).to_be_disabled()
        expect(self.q("#pushStatus")).to_contain_text("Alpha")
        self.q("#aHistory").click()
        self.q("#historyPush").click()
        expect(self.q("#toast.show")).to_contain_text("Alpha")
        expect(self.q("#historyMessage")).not_to_contain_text("Processing")
        first.fulfill(json=SUCCESS)
        expect(self.q("#toast.show")).to_contain_text("Alpha")
        expect(self.q("#toast.show")).to_contain_text("Sent to WeCom")
        expect(self.q("#aPush")).to_be_enabled()
        self.assertEqual(len(self.calls), 1)

    def test_history_origin_after_navigation(self):
        self.q("#aHistory").click()
        first = self.submit("#historyPush")
        self.assertIn("version=42", first.request.url)
        expect(self.q("#historyMessage")).to_contain_text("2025")
        self.page.evaluate("location.hash = '#/m/Beta'")
        expect(self.q(".detail-head h1")).to_contain_text("Beta")
        first.fulfill(status=409, json={"detail": "Bot changed"})
        for part in ("Alpha", "2025", "Bot changed"):
            expect(self.q("#toast.show.error")).to_contain_text(part)

    def test_invalid_initial_response(self):
        self.submit().fulfill(body="invalid")
        expect(self.q("#toast.show.error")).to_contain_text("may already")
        self.q("#aPush").click()
        expect(self.q("#pushRetry")).to_contain_text("checked")
        self.assertEqual(len(self.calls), 1)
        self.submit("#pushRetry").fulfill(json={"ok": False, "wecom": {"text": "bad"}})
        expect(self.q("#toast.show.error")).to_contain_text("may already")
        expect(self.q("#modal")).to_be_hidden()
        expect(self.q("#pushText")).to_be_hidden()

    def test_invalid_edit_responses(self):
        self.editor()
        for reply in (
            {"body": "invalid"},
            {"json": {"ok": False, "message": "refused"}},
            {"json": {"ok": True, "message": " "}},
            {"json": PREVIEW},
        ):
            self.submit("#pushSend").fulfill(**reply)
            expect(self.q("#pushError")).to_contain_text("may already")
            expect(self.q("#pushText")).to_have_value("my edit")
            expect(self.page.get_by_role("dialog")).to_have_accessible_name("WeCom message")
            expect(self.q("#pushSend")).to_be_disabled()
            self.q("#pushChecked").check()
        last = self.submit("#pushSend")
        self.assertTrue(last.request.url.endswith("/push/edit"))
        last.fulfill(json=SUCCESS)
        expect(self.q("#modal")).to_be_hidden()

    def test_dismissed_editor(self):
        self.editor()
        pending = self.submit("#pushSend")
        self.page.keyboard.press("Escape")
        expect(self.q("#modal")).to_be_hidden()
        pending.fulfill(status=502, json={"detail": "Push failed"})
        expect(self.q("#toast.show.error")).to_contain_text("Alpha")
        expect(self.q("#toast.show.error")).to_contain_text("may already")
        self.q("#aPush").click()
        expect(self.q("#pushText")).to_have_value("my edit")
        expect(self.q("#pushError")).to_contain_text("may already")
        expect(self.q("#pushSend")).to_be_disabled()
        self.assertEqual(len(self.calls), 2)
        self.q("#pushChecked").check()
        retry = self.submit("#pushSend")
        self.assertTrue(retry.request.url.endswith("/push/edit"))
        self.assertEqual(retry.request.post_data_json, pending.request.post_data_json)
        retry.fulfill(status=409, json={"detail": "Bot changed"})
        expect(self.q("#pushText")).to_have_value("my edit")
        expect(self.q("#pushError")).to_contain_text("Bot changed")
        self.assertEqual(len(self.calls), 3)
        self.q("#pushDiscard").click()
        expect(self.q("#modal")).to_be_hidden()
        self.assertEqual(len(self.calls), 3)
        # Discarding an edited draft is not proof the unknown send failed.
        self.q("#aPush").click()
        expect(self.q("#pushRetry")).to_be_visible()
        self.assertEqual(len(self.calls), 3)

    def test_original_retry_conflict_retains_confirmation(self):
        self.submit().abort()
        expect(self.q("#toast.show.error")).to_contain_text("may already")
        self.q("#aPush").click()
        retry = self.submit("#pushRetry")
        retry.fulfill(status=409, json={"detail": "Bot changed"})
        expect(self.q("#toast.show.error")).to_contain_text("Bot changed")
        expect(self.q("#modal")).to_be_hidden()
        self.q("#aPush").click()
        expect(self.q("#pushRetry")).to_be_visible()
        self.assertEqual(len(self.calls), 2)
        self.submit("#pushRetry").fulfill(json=SUCCESS)
        expect(self.q("#modal")).to_be_hidden()
        # A positively acknowledged send clears the retry gate.
        self.submit().fulfill(json=SUCCESS)
        expect(self.q("#toast.show")).to_contain_text("Sent to WeCom")

    def test_edited_retry_conflict_retains_latest_text(self):
        self.editor()
        self.submit("#pushSend").abort()
        expect(self.q("#pushError")).to_contain_text("may already")
        latest = "updated edit 字😀"
        self.q("#pushText").fill(latest)
        self.q("#pushChecked").check()
        retry = self.submit("#pushSend")
        self.assertEqual(retry.request.post_data_json, {"text": latest, "destination": "test"})
        retry.fulfill(status=409, json={"detail": "Bot changed"})
        expect(self.q("#pushError")).to_contain_text("Bot changed")
        expect(self.q("#pushSend")).to_be_disabled()
        self.q("#pushCancel").click()
        self.q("#aPush").click()
        expect(self.q("#pushText")).to_have_value(latest)
        expect(self.q("#pushSend")).to_be_disabled()
        self.assertEqual(len(self.calls), 3)
        self.q("#pushChecked").check()
        next_retry = self.submit("#pushSend")
        self.assertEqual(next_retry.request.post_data_json, retry.request.post_data_json)
        next_retry.fulfill(json=SUCCESS)
        expect(self.q("#modal")).to_be_hidden()

    def test_history_edit_conflict_retains_version_and_latest_text(self):
        self.q("#aHistory").click()
        self.submit("#historyPush").fulfill(json=PREVIEW)
        self.q("#pushText").fill("historical edit")
        send = self.submit("#pushSend")
        self.assertIn("version=42", send.request.url)
        send.abort()
        expect(self.q("#pushError")).to_contain_text("may already")
        latest = "historical updated 字😀"
        self.q("#pushText").fill(latest)
        self.q("#pushChecked").check()
        retry = self.submit("#pushSend")
        self.assertIn("version=42", retry.request.url)
        self.assertEqual(retry.request.post_data_json, {"text": latest, "destination": "test"})
        retry.fulfill(status=409, json={"detail": "Bot changed"})
        expect(self.q("#pushError")).to_contain_text("Bot changed")
        self.q("#pushCancel").click()
        self.q("#historyPush").click()
        expect(self.q("#pushText")).to_have_value(latest)
        expect(self.q("#pushSend")).to_be_disabled()
        self.assertEqual(len(self.calls), 3)
        self.q("#pushChecked").check()
        next_retry = self.submit("#pushSend")
        self.assertIn("version=42", next_retry.request.url)
        self.assertEqual(next_retry.request.post_data_json, retry.request.post_data_json)
        next_retry.fulfill(json=SUCCESS)
        expect(self.q("#modal")).to_be_hidden()

    def test_first_edit_conflict_retains_draft(self):
        self.editor()
        retry = self.submit("#pushSend")
        retry.fulfill(status=409, json={"detail": "Bot changed"})
        expect(self.q("#pushError")).to_contain_text("Bot changed")
        expect(self.q("#pushSend")).to_be_disabled()
        self.q("#pushCancel").click()
        self.q("#aPush").click()
        expect(self.q("#pushText")).to_have_value("my edit")
        expect(self.q("#pushError")).to_contain_text("Bot changed")
        expect(self.q("#pushSend")).to_be_disabled()
        expect(self.q("#pushCopy")).to_be_visible()
        self.assertEqual(len(self.calls), 2)
        self.q("#pushChecked").check()
        next_retry = self.submit("#pushSend")
        self.assertEqual(next_retry.request.post_data_json, retry.request.post_data_json)
        next_retry.fulfill(json=SUCCESS)
        expect(self.q("#modal")).to_be_hidden()

    def test_history_editor_cannot_send_on_different_meeting(self):
        self.q("#aHistory").click()
        self.submit("#historyPush").fulfill(json=PREVIEW)
        self.q("#pushText").fill("Alpha edit")
        # Hash changes before asynchronous route rendering, so exercise that race.
        self.page.evaluate("() => { location.hash = '#/m/Beta'; document.querySelector('#pushSend').click() }")
        expect(self.q(".detail-head h1")).to_contain_text("Beta")
        expect(self.q("#modal")).to_be_hidden()
        self.assertEqual(len(self.calls), 1)
        expect(self.q("#historyPush")).to_be_hidden()

    def test_stale_history_or_current_share_does_not_dispatch(self):
        self.q("#aHistory").click()
        self.q("#historyPush").wait_for()
        self.page.evaluate("() => { location.hash = '#/m/Beta'; document.querySelector('#historyPush').click() }")
        expect(self.q(".detail-head h1")).to_contain_text("Beta")
        expect(self.q("#modal")).to_be_hidden()
        self.assertEqual(len(self.calls), 0)
        self.page.evaluate("() => { location.hash = '#/m/Alpha'; document.querySelector('#aPush').click() }")
        expect(self.q(".detail-head h1")).to_contain_text("Alpha")
        self.assertEqual(len(self.calls), 0)

    def test_history_editor_cancel_cannot_open_other_meeting_history(self):
        self.q("#aHistory").click()
        self.submit("#historyPush").fulfill(json=PREVIEW)
        self.q("#pushText").fill("Alpha edit")
        self.page.evaluate("() => { location.hash = '#/m/Beta'; document.querySelector('#pushCancel').click() }")
        expect(self.q(".detail-head h1")).to_contain_text("Beta")
        expect(self.q("#modal")).to_be_hidden()
        self.assertEqual(len(self.calls), 1)
        expect(self.q("#historyPush")).to_be_hidden()

    def test_original_retry_preview_retains_confirmation(self):
        self.submit().abort()
        expect(self.q("#toast.show.error")).to_contain_text("may already")
        self.q("#aPush").click()
        self.submit("#pushRetry").fulfill(json=PREVIEW)
        self.q("#pushText").fill("short edit")
        expect(self.q("#pushSend")).to_be_disabled()
        expect(self.q("#pushChecked")).to_be_visible()
        self.assertEqual(len(self.calls), 2)
        self.q("#pushChecked").check()
        self.submit("#pushSend").fulfill(json=SUCCESS)
        expect(self.q("#modal")).to_be_hidden()

    def test_reconnect_without_resend(self):
        self.page.evaluate("""() => {
            document.documentElement.classList.add('ios')
            window.restarts = 0
            window.__TAURI_INTERNALS__ = {invoke: async cmd => {
                if (cmd === 'backend_restart') window.restarts++
                return location.origin + '/new'
            }}
        }""")
        self.submit().abort()
        expect(self.q("#toast.show.error")).to_contain_text("may already")
        self.assertEqual(self.page.evaluate("window.restarts"), 1)
        self.assertEqual(len(self.calls), 1)
        self.q("#aPush").click()
        retry = self.submit("#pushRetry")
        self.assertIn("/new/api/", retry.request.url)
        retry.fulfill(json=SUCCESS)
        expect(self.q("#toast.show")).to_contain_text("Sent to WeCom")


if __name__ == "__main__":
    unittest.main()
