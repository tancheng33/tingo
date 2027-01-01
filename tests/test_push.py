import base64
import hashlib
import hmac
import urllib.parse

import pytest

from tingo.push import build_request, detect, send, tables_to_lists

WECOM = "https://qyapi.weixin.qq.com/cgi-bin/webhook/send?key=fake"

MINUTES = """# 周会

## 待办
| 事项 | 负责人 | 截止时间 | 出处 |
|---|---|---|---|
| 修复支付模块 | 小王 | 11月15日 | [00:29] |
| 出迁移方案 | 小张 |  | [00:40] |

## 风险
- 无
"""


def test_detect():
    assert detect("https://open.feishu.cn/open-apis/bot/v2/hook/abc") == "feishu"
    assert detect("https://open.larksuite.com/open-apis/bot/v2/hook/abc") == "feishu"
    assert detect("https://oapi.dingtalk.com/robot/send?access_token=x") == "dingtalk"
    assert detect("https://qyapi.weixin.qq.com/cgi-bin/webhook/send?key=x") == "wecom"
    with pytest.raises(ValueError):
        detect("https://example.com/hook")


def test_tables_to_lists():
    out = tables_to_lists(MINUTES)
    assert "|" not in out
    assert "- 修复支付模块（负责人：小王，截止时间：11月15日，出处：[00:29]）" in out
    assert "- 出迁移方案（负责人：小张，出处：[00:40]）" in out
    assert "## 风险\n- 无" in out


def test_feishu_card_and_sign():
    _, body = build_request("https://open.feishu.cn/open-apis/bot/v2/hook/abc", MINUTES, secret="s3", now=1700000000)
    assert body["card"]["header"]["title"]["content"] == "周会"
    assert body["card"]["body"]["elements"][0]["content"] == MINUTES
    expected = base64.b64encode(hmac.new(b"1700000000\ns3", b"", hashlib.sha256).digest()).decode()
    assert (body["timestamp"], body["sign"]) == ("1700000000", expected)


def test_dingtalk_markdown_and_sign():
    hook = "https://oapi.dingtalk.com/robot/send?access_token=x"
    url, body = build_request(hook, MINUTES, secret="s3", now=1700000000.5)
    q = urllib.parse.parse_qs(urllib.parse.urlparse(url).query)
    assert q["timestamp"] == ["1700000000500"]
    expected = base64.b64encode(hmac.new(b"s3", b"1700000000500\ns3", hashlib.sha256).digest()).decode()
    assert q["sign"] == [expected]
    assert body["markdown"]["title"] == "周会"
    assert "|" not in body["markdown"]["text"]


def test_wecom_byte_limit_before_post(monkeypatch):
    import httpx

    sent = []

    def post(url, *, json, timeout, follow_redirects=False):
        sent.append(json["markdown"]["content"])
        return httpx.Response(200, json={"errcode": 0}, request=httpx.Request("POST", url))

    monkeypatch.setattr(httpx, "post", post)
    exact = "字" * 1332 + "😀"
    send(WECOM, exact)
    assert sent == [exact]
    with pytest.raises(ValueError, match="4001.*4000"):
        send(WECOM, exact + "1")
    assert sent == [exact]
    assert build_request(WECOM, MINUTES)[1]["markdown"]["content"] == tables_to_lists(MINUTES)


def test_fishbone_becomes_list():
    from tingo.push import fishbone_to_text

    md = '## 原因分析\n```fishbone\n{"problem": "为什么慢？", "branches": [{"title": "页面大", "detail": "6 秒", "refs": ["01:06"]}, {"title": "猜的", "refs": []}]}\n```\n'
    out = fishbone_to_text(md)
    assert "**为什么慢？**\n- 页面大：6 秒（01:06）\n- 猜的（无原文依据）" in out
    assert "```" not in out


EN_MINUTES = """# Weekly sync

## Summary
Fine.

## Action Items
| Item | Owner | Due | Source |
|---|---|---|---|
| Fix payments | Lin | Nov 13 | [00:29] |
| Draft plan | Chen |  | [00:40] |

## Root Cause Analysis
```fishbone
{"problem": "Why slow?", "branches": [{"title": "Big page", "detail": "6 s", "refs": ["01:06", "01:10"]}, {"title": "Guess", "refs": []}]}
```
"""


def test_english_minutes_follow_doc_language():
    from tingo.push import fishbone_to_text

    out = fishbone_to_text(EN_MINUTES)
    assert "**Why slow?**\n- Big page: 6 s (01:06, 01:10)\n- Guess (no evidence)" in out
    lists = tables_to_lists(EN_MINUTES)
    assert "- Fix payments (Owner: Lin, Due: Nov 13, Source: [00:29])" in lists
    assert "- Draft plan (Owner: Chen, Source: [00:40])" in lists
    _, body = build_request("https://oapi.dingtalk.com/robot/send?access_token=x", EN_MINUTES)
    assert body["markdown"]["title"] == "Weekly sync" and "(no evidence)" in body["markdown"]["text"]
    _, body = build_request("https://open.feishu.cn/open-apis/bot/v2/hook/abc", "## Summary\nx")
    assert body["card"]["header"]["title"]["content"] == "Meeting Minutes"


def test_english_wecom_overflow():
    from tingo import i18n

    i18n.set_lang("en")
    with pytest.raises(ValueError, match="4000 bytes"):
        build_request(WECOM, "## Summary\n" + "word " * 2000)


def test_detect_error_follows_ui_language():
    from tingo import i18n

    i18n.set_lang("en")
    with pytest.raises(ValueError, match="Unrecognized webhook platform: example.com"):
        detect("https://example.com/hook")


def test_cli_refuses_long_wecom(tmp_path, monkeypatch):
    from typer.testing import CliRunner

    from tingo import cli, config

    path = tmp_path / "minutes.md"
    path.write_text("字" * 2000)
    monkeypatch.setattr(config, "load", lambda: config.Config(webhook=WECOM))
    monkeypatch.setattr("httpx.post", lambda *a, **kw: pytest.fail("unexpected post"))
    result = CliRunner().invoke(cli.app, ["push", str(path)])
    assert result.exit_code == 1
    assert "6000" in result.output and "4000" in result.output and "fake" not in result.output


@pytest.mark.parametrize("line", ["", "## 待办", "```fishbone", "| Action |", "字" * 1400])
def test_no_usable_summary(line):
    from tingo.push import wecom_summary

    assert not wecom_summary("## Summary\n\n" + line + "\n```terms\n{}\n```")
    assert wecom_summary("## Summary\n\nShip 2.10") == "Ship 2.10"


@pytest.mark.parametrize("status,reply", [(403, {}), (200, {}), (200, {"errcode": 40001})])
def test_wecom_failure_hides_webhook(monkeypatch, status, reply):
    import httpx

    def failed(url, **kwargs):
        return httpx.Response(status, json={**reply, "errmsg": url}, request=httpx.Request("POST", url))

    monkeypatch.setattr(httpx, "post", failed)
    with pytest.raises(RuntimeError) as error:
        send(WECOM, "测试")
    assert "fake" not in str(error.value)


@pytest.mark.parametrize("code", [False, 0.0, "0", None])
def test_wecom_requires_integer_zero(monkeypatch, code):
    import httpx

    def reply(url, **kwargs):
        return httpx.Response(200, json={"errcode": code}, request=httpx.Request("POST", url))

    monkeypatch.setattr(httpx, "post", reply)
    with pytest.raises(RuntimeError):
        send(WECOM, "test")


def test_push_acknowledgements(monkeypatch):
    import httpx

    def reply(url, **kwargs):
        assert kwargs.get("follow_redirects", False) is False
        return httpx.Response(status, json=data, request=httpx.Request("POST", url))

    monkeypatch.setattr(httpx, "post", reply)
    for url, key in [
        (WECOM, "errcode"),
        ("https://open.feishu.cn/test", "code"),
        ("https://open.feishu.cn/test", "StatusCode"),
        ("https://oapi.dingtalk.com/test", "errcode"),
    ]:
        status, data = 307, {key: 0}
        with pytest.raises(RuntimeError):
            send(url, "test")
        status = 200
        send(url, "test")
        data = {"error": "denied"}
        with pytest.raises(RuntimeError):
            send(url, "test")


def test_push_crlf_and_issue_number():
    from tingo.push import wecom_summary

    md = "# Test\n```terms\n{}\n```\n## Summary\n#47 is fixed"
    assert build_request(WECOM, md.replace("\n", "\r\n")) == build_request(WECOM, md)
    assert wecom_summary(md) == "#47 is fixed"


def test_wecom_summary_retains_complete_multiline_section():
    from tingo.push import wecom_summary

    assert wecom_summary("## Summary\nFirst line.\nSecond line.\n\n## Actions\nDo it") == "First line.\nSecond line."
    assert wecom_summary("## Summary\nFirst\n\nSecond\n## Actions") == "First\n\nSecond"
    assert not wecom_summary("## Summary\nFirst\n" + "字" * 1400)
    assert not wecom_summary("## Summary\nFirst\n| A |")
