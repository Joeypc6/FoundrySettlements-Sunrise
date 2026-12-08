import io
import os
import sys
import unittest
from contextlib import redirect_stdout
from datetime import datetime, timedelta, timezone
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))
import claim


class FakeAPI:
    def __init__(self) -> None:
        self.issues: dict[int, dict] = {}
        self.timelines: dict[int, list[dict]] = {}
        self.closing_prs: dict[int, list[dict]] = {}
        self.comments: list[tuple[int, str]] = []
        self.reactions: list[tuple[int, str]] = []
        self.drop_assignees: set[str] = set()

    def add_issue(
        self,
        number: int,
        *,
        state: str = "open",
        locked: bool = False,
        assignees: list[str] | None = None,
        labels: list[str] | None = None,
        is_pr: bool = False,
    ) -> dict:
        issue = {
            "number": number,
            "state": state,
            "locked": locked,
            "assignees": [{"login": u} for u in (assignees or [])],
            "labels": [{"name": lbl} for lbl in (labels or [])],
        }
        if is_pr:
            issue["pull_request"] = {"url": f"https://example.invalid/pulls/{number}"}
        self.issues[number] = issue
        return issue

    def get_issue(self, number: int) -> dict:
        return self.issues[number]

    def list_open_issues(self, assignee: str) -> list[dict]:
        out = []
        for issue in self.issues.values():
            if issue["state"] != "open" or "pull_request" in issue:
                continue
            logins = [a["login"].lower() for a in issue["assignees"]]
            if assignee == "*" and logins:
                out.append(issue)
            elif assignee.lower() in logins:
                out.append(issue)
        return out

    def get_timeline(self, number: int) -> list[dict]:
        return list(self.timelines.get(number, []))

    def get_closing_prs(self, number: int) -> list[dict]:
        return list(self.closing_prs.get(number, []))

    def add_assignees(self, number: int, logins: list[str]) -> dict:
        issue = self.issues[number]
        existing = {a["login"].lower() for a in issue["assignees"]}
        for login in logins:
            if login.lower() in self.drop_assignees:
                continue
            if login.lower() not in existing:
                issue["assignees"].append({"login": login})
                existing.add(login.lower())
        return issue

    def remove_assignees(self, number: int, logins: list[str]) -> dict:
        issue = self.issues[number]
        drop = {u.lower() for u in logins}
        issue["assignees"] = [a for a in issue["assignees"] if a["login"].lower() not in drop]
        return issue

    def add_label(self, number: int, label: str) -> None:
        issue = self.issues[number]
        if not any(lbl["name"].lower() == label.lower() for lbl in issue["labels"]):
            issue["labels"].append({"name": label})

    def remove_label(self, number: int, label: str) -> None:
        issue = self.issues[number]
        issue["labels"] = [lbl for lbl in issue["labels"] if lbl["name"].lower() != label.lower()]

    def post_comment(self, number: int, body: str) -> None:
        self.comments.append((number, body))

    def add_reaction(self, comment_id: int, content: str) -> None:
        self.reactions.append((comment_id, content))


class ParseCommandTests(unittest.TestCase):
    def test_claim_variants(self) -> None:
        for body in [
            "/claim",
            "/claim.",
            "/claim!",
            "/CLAIM taking this slice",
            "Hello!\n/claim please",
            "🤖 Agent: /claim",
            "🤖 Agent: /claim working on it",
        ]:
            self.assertEqual(claim.parse_command(body), ("claim", None), body)

    def test_unclaim_variants(self) -> None:
        self.assertEqual(claim.parse_command("/unclaim"), ("unclaim", None))
        self.assertEqual(claim.parse_command("/unclaim!"), ("unclaim", None))
        self.assertEqual(claim.parse_command("🤖 Agent: /unclaim."), ("unclaim", None))
        self.assertEqual(claim.parse_command("/unclaim @octo-cat"), ("unclaim", "octo-cat"))
        self.assertEqual(claim.parse_command("/unclaim @octocat."), ("unclaim", "octocat"))
        self.assertEqual(claim.parse_command("🤖 Agent: /unclaim @alice!"), ("unclaim", "alice"))

    def test_non_commands_ignored(self) -> None:
        for body in [
            "just talking about /claim here",
            "/claimed",
            "/unclaimed",
            "/unclaim @alice extra words",
            "/unclaim because busy",
            "> /claim",
            "```\n/claim\n```",
            "",
        ]:
            self.assertIsNone(claim.parse_command(body), body)

    def test_sanitize_removes_markdown_and_mentions(self) -> None:
        self.assertEqual(claim.sanitize("@alice `code` **bold**\n[x](y)"), "alice code bold xy")


class HandleCommentTests(unittest.TestCase):
    def test_claim_success_swaps_labels_and_reacts(self) -> None:
        api = FakeAPI()
        api.add_issue(10, labels=["help needed", "villages"])
        res = claim.handle_comment(
            api, issue_number=10, comment_id=501, body="/claim", author="alice", author_association="NONE"
        )
        self.assertEqual(res, "claimed")
        self.assertEqual([a["login"] for a in api.issues[10]["assignees"]], ["alice"])
        self.assertEqual({l["name"] for l in api.issues[10]["labels"]}, {"active", "villages"})
        self.assertEqual(api.reactions, [(501, "+1")])
        self.assertEqual(api.comments, [])

    def test_refuse_pr_closed_locked(self) -> None:
        api = FakeAPI()
        api.add_issue(1, is_pr=True)
        api.add_issue(2, state="closed")
        api.add_issue(3, locked=True)
        self.assertEqual(
            claim.handle_comment(api, issue_number=1, comment_id=1, body="/claim", author="alice", author_association="NONE"),
            "refused:pr",
        )
        self.assertIn("claim the issue it fixes", api.comments[-1][1])
        self.assertEqual(
            claim.handle_comment(api, issue_number=2, comment_id=2, body="/claim", author="alice", author_association="NONE"),
            "refused:closed",
        )
        self.assertEqual(
            claim.handle_comment(api, issue_number=3, comment_id=3, body="/claim", author="alice", author_association="NONE"),
            "refused:locked",
        )

    def test_refuse_assigned_and_sanitizes_login(self) -> None:
        api = FakeAPI()
        api.add_issue(4, assignees=["@bob_*"])
        res = claim.handle_comment(api, issue_number=4, comment_id=4, body="/claim", author="alice", author_association="NONE")
        self.assertEqual(res, "refused:assigned")
        self.assertNotIn("@", api.comments[-1][1])
        self.assertNotIn("*", api.comments[-1][1])
        self.assertIn("bob", api.comments[-1][1])

    def test_refuse_blocked_labels(self) -> None:
        for lbl in ["tracker", "Proposal", "not claimable"]:
            api = FakeAPI()
            api.add_issue(5, labels=[lbl])
            res = claim.handle_comment(api, issue_number=5, comment_id=5, body="/claim", author="alice", author_association="NONE")
            self.assertEqual(res, "refused:label")

    def test_refuse_open_pr_by_other_graphql_and_timeline(self) -> None:
        api = FakeAPI()
        api.add_issue(6)
        api.closing_prs[6] = [{"number": 99, "author": "bob"}]
        res = claim.handle_comment(api, issue_number=6, comment_id=6, body="/claim", author="alice", author_association="NONE")
        self.assertEqual(res, "refused:open_pr")
        self.assertIn("#99", api.comments[-1][1])

        api2 = FakeAPI()
        api2.add_issue(7)
        api2.timelines[7] = [
            {"event": "cross-referenced", "source": {"issue": {"number": 88, "state": "open", "pull_request": {}, "user": {"login": "bob"}}}}
        ]
        res2 = claim.handle_comment(api2, issue_number=7, comment_id=7, body="/claim", author="alice", author_association="NONE")
        self.assertEqual(res2, "refused:open_pr")

        # Author's own open PR does not block claiming.
        api3 = FakeAPI()
        api3.add_issue(8)
        api3.closing_prs[8] = [{"number": 77, "author": "alice"}]
        res3 = claim.handle_comment(api3, issue_number=8, comment_id=8, body="/claim", author="alice", author_association="NONE")
        self.assertEqual(res3, "claimed")

    def test_claim_limit_and_exemptions(self) -> None:
        api = FakeAPI()
        for n in range(1, 11):
            api.add_issue(n, assignees=["alice"], labels=["active"])
        api.add_issue(11, labels=["help needed"])

        res = claim.handle_comment(api, issue_number=11, comment_id=11, body="/claim", author="alice", author_association="NONE")
        self.assertEqual(res, "refused:limit")
        self.assertIn("10", api.comments[-1][1])

        # Exempt via CLAIM_LIMIT_EXEMPT (case-insensitive).
        res_exempt = claim.handle_comment(
            api, issue_number=11, comment_id=12, body="/claim", author="alice", author_association="NONE", exempt_raw="Bob, ALICE"
        )
        self.assertEqual(res_exempt, "claimed")

        # Exempt via COLLABORATOR.
        api.add_issue(12, labels=["help needed"])
        res_collab = claim.handle_comment(
            api, issue_number=12, comment_id=13, body="/claim", author="alice", author_association="COLLABORATOR"
        )
        self.assertEqual(res_collab, "claimed")

        # Having an open PR on one of the 10 reduces unlinked count to 9 -> allowed.
        api2 = FakeAPI()
        for n in range(1, 11):
            api2.add_issue(n, assignees=["carol"], labels=["active"])
        api2.closing_prs[1] = [{"number": 200, "author": "carol"}]
        api2.add_issue(11, labels=["help needed"])
        res_ok = claim.handle_comment(api2, issue_number=11, comment_id=14, body="/claim", author="carol", author_association="NONE")
        self.assertEqual(res_ok, "claimed")

    def test_silently_dropped_assignee(self) -> None:
        api = FakeAPI()
        api.add_issue(20, labels=["help needed"])
        api.drop_assignees.add("alice")
        res = claim.handle_comment(api, issue_number=20, comment_id=20, body="/claim", author="alice", author_association="NONE")
        self.assertEqual(res, "refused:unassignable")
        self.assertEqual(api.reactions, [])
        self.assertEqual({l["name"] for l in api.issues[20]["labels"]}, {"help needed"})
        self.assertIn("dropped", api.comments[-1][1])

    def test_unclaim_self_and_collaborator_other(self) -> None:
        api = FakeAPI()
        api.add_issue(30, assignees=["alice"], labels=["active"])
        res = claim.handle_comment(api, issue_number=30, comment_id=30, body="/unclaim", author="alice", author_association="NONE")
        self.assertEqual(res, "unclaimed")
        self.assertEqual(api.issues[30]["assignees"], [])
        self.assertEqual({l["name"] for l in api.issues[30]["labels"]}, {"help needed"})
        self.assertEqual(api.reactions, [(30, "+1")])

        api.add_issue(31, assignees=["alice"], labels=["active"])
        denied = claim.handle_comment(
            api, issue_number=31, comment_id=31, body="/unclaim @alice", author="bob", author_association="CONTRIBUTOR"
        )
        self.assertEqual(denied, "refused:unauthorized")
        self.assertEqual([a["login"] for a in api.issues[31]["assignees"]], ["alice"])

        allowed = claim.handle_comment(
            api, issue_number=31, comment_id=32, body="/unclaim @alice", author="owner1", author_association="OWNER"
        )
        self.assertEqual(allowed, "unclaimed")
        self.assertEqual(api.issues[31]["assignees"], [])


class ReleaseStaleTests(unittest.TestCase):
    def test_release_bot_claims_only_and_respect_pr_and_age(self) -> None:
        now = datetime(2026, 12, 7, 12, 0, tzinfo=timezone.utc)
        old = (now - timedelta(days=6)).isoformat().replace("+00:00", "Z")
        fresh = (now - timedelta(days=2)).isoformat().replace("+00:00", "Z")

        api = FakeAPI()
        api.add_issue(101, assignees=["alice"], labels=["active"])
        api.timelines[101] = [{"event": "assigned", "assignee": {"login": "alice"}, "actor": {"login": "github-actions[bot]"}, "created_at": old}]

        # Hand-assigned > 5 days ago: must never be released.
        api.add_issue(102, assignees=["bob"], labels=["active"])
        api.timelines[102] = [{"event": "assigned", "assignee": {"login": "bob"}, "actor": {"login": "Joeypc6"}, "created_at": old}]

        # Bot-assigned <= 5 days ago: keep.
        api.add_issue(103, assignees=["carol"], labels=["active"])
        api.timelines[103] = [{"event": "assigned", "assignee": {"login": "carol"}, "actor": {"login": "github-actions[bot]"}, "created_at": fresh}]

        # Bot-assigned > 5 days ago, but has linked open PR: keep.
        api.add_issue(104, assignees=["dave"], labels=["active"])
        api.timelines[104] = [{"event": "assigned", "assignee": {"login": "dave"}, "actor": {"login": "github-actions[bot]"}, "created_at": old}]
        api.closing_prs[104] = [{"number": 55, "author": "dave"}]

        # Dry run first: no mutations.
        buf = io.StringIO()
        with redirect_stdout(buf):
            dry = claim.release_stale(api, now=now, dry_run=True)
        self.assertEqual(dry, [(101, "alice")])
        self.assertEqual([a["login"] for a in api.issues[101]["assignees"]], ["alice"])
        self.assertEqual(api.comments, [])

        # Real run: releases only #101.
        released = claim.release_stale(api, now=now, dry_run=False)
        self.assertEqual(released, [(101, "alice")])
        self.assertEqual(api.issues[101]["assignees"], [])
        self.assertEqual({l["name"] for l in api.issues[101]["labels"]}, {"help needed"})
        self.assertEqual(len(api.comments), 1)
        self.assertEqual([a["login"] for a in api.issues[102]["assignees"]], ["bob"])
        self.assertEqual([a["login"] for a in api.issues[103]["assignees"]], ["carol"])
        self.assertEqual([a["login"] for a in api.issues[104]["assignees"]], ["dave"])

    def test_cli_detect_mode(self) -> None:
        buf = io.StringIO()
        with mock.patch.dict(os.environ, {"COMMENT_BODY": "/claim", "GITHUB_OUTPUT": ""}, clear=False):
            with redirect_stdout(buf):
                rc = claim.main(["detect"])
        self.assertEqual(rc, 0)
        self.assertEqual(buf.getvalue().strip(), "command=true")


if __name__ == "__main__":
    unittest.main()



class StatusSyncTests(unittest.TestCase):
    def test_swap_labels_sets_issue_status(self):
        calls = []

        class Api:
            def add_label(self, n, l): pass
            def remove_label(self, n, l): pass
            def set_status(self, n, name): calls.append((n, name))

        claim.swap_labels(Api(), 7, [{"name": "help needed"}], claimed=True)
        claim.swap_labels(Api(), 7, [{"name": "active"}], claimed=False)
        self.assertEqual(calls, [(7, "In progress"), (7, "Backlog")])

    def test_status_failure_is_only_a_warning(self):
        class Api:
            def add_label(self, n, l): pass
            def remove_label(self, n, l): pass
            def set_status(self, n, name): raise RuntimeError("boom")

        with redirect_stdout(io.StringIO()) as out:
            claim.swap_labels(Api(), 3, [], claimed=True)
        self.assertIn("could not set the status", out.getvalue())

    def test_handle_closed_removes_active_label(self):
        removed = []

        class Api:
            def remove_label(self, n, l): removed.append((n, l))

        claim.handle_closed(Api(), 9)
        self.assertEqual(removed, [(9, "active")])
