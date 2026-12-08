#!/usr/bin/env python3
from __future__ import annotations

import argparse
from datetime import datetime, timedelta, timezone
import json
import os
import re
import sys
from typing import Any
import urllib.error
import urllib.parse
import urllib.request

BOT_ACTOR = "github-actions[bot]"
CLAIM_LABEL = "active"
HELP_WANTED_LABEL = "help needed"
IN_PROGRESS_STATUS = "In progress"
BACKLOG_STATUS = "Backlog"
BLOCKED_LABELS = frozenset({"tracker", "proposal", "not claimable"})
PRIVILEGED_ASSOCIATIONS = frozenset({"OWNER", "MEMBER", "COLLABORATOR"})
CLAIM_LIMIT = 10
STALE_DAYS = 5

AGENT_PREFIX_RE = re.compile(r"^🤖\s*Agent:\s*")
CLAIM_RE = re.compile(r"^/claim(?=$|\s|[.,!?;:])", re.IGNORECASE)
UNCLAIM_RE = re.compile(r"^/unclaim(?=$|\s|[.,!?;:])", re.IGNORECASE)
LOGIN_RE = re.compile(r"^@([A-Za-z0-9](?:[A-Za-z0-9-]{0,37}[A-Za-z0-9])?)$")
MARKDOWN_RE = re.compile(r"[`*_~\[\]()<>#!|\\@]+")
TRAILING_PUNCT = ".,!?;:"


def sanitize(text: str, limit: int = 80) -> str:
    return " ".join(MARKDOWN_RE.sub("", text or "").split())[:limit]


def parse_command(body: str) -> tuple[str, str | None] | None:
    in_fence = False
    for raw_line in (body or "").splitlines():
        line = raw_line.strip()
        if line.startswith("```"):
            in_fence = not in_fence
            continue
        if in_fence or not line:
            continue
        line = AGENT_PREFIX_RE.sub("", line).lstrip()
        if CLAIM_RE.match(line):
            return ("claim", None)
        if UNCLAIM_RE.match(line):
            rest = line[len("/unclaim"):].strip().rstrip(TRAILING_PUNCT)
            if not rest:
                return ("unclaim", None)
            match = LOGIN_RE.match(rest)
            if match:
                return ("unclaim", match.group(1))
    return None


def parse_iso(value: str) -> datetime:
    return datetime.fromisoformat(value.replace("Z", "+00:00")).astimezone(timezone.utc)


class GitHubAPI:
    def __init__(self, repo: str, token: str, api_base: str = "https://api.github.com") -> None:
        self.owner, self.name = repo.split("/", 1)
        self.repo, self.token, self.api_base = repo, token, api_base.rstrip("/")

    def _req(self, method: str, path: str, payload: Any = None) -> tuple[Any, dict[str, str]]:
        url = path if path.startswith("http") else f"{self.api_base}{path}"
        headers = {
            "Accept": "application/vnd.github+json",
            "Authorization": f"Bearer {self.token}",
            "User-Agent": "foundry-settlements-claim-bot",
            "X-GitHub-Api-Version": "2022-11-28",
        }
        data = json.dumps(payload).encode("utf-8") if payload is not None else None
        if data is not None:
            headers["Content-Type"] = "application/json"
        req = urllib.request.Request(url, data=data, headers=headers, method=method)
        try:
            with urllib.request.urlopen(req) as resp:
                raw = resp.read().decode("utf-8")
                return (json.loads(raw) if raw else None), dict(resp.headers.items())
        except urllib.error.HTTPError as exc:
            detail = exc.read().decode("utf-8", errors="replace")
            raise RuntimeError(f"GitHub API {method} {path} failed ({exc.code}): {detail}") from exc

    def _paginate(self, path: str) -> list[dict[str, Any]]:
        results: list[dict[str, Any]] = []
        next_url: str | None = path
        while next_url:
            body, headers = self._req("GET", next_url)
            if isinstance(body, list):
                results.extend(body)
            link = headers.get("Link") or headers.get("link") or ""
            match = re.search(r'<([^>]+)>;\s*rel="next"', link)
            next_url = match.group(1) if match else None
        return results

    def get_issue(self, number: int) -> dict[str, Any]:
        return self._req("GET", f"/repos/{self.repo}/issues/{number}")[0]

    def list_open_issues(self, assignee: str) -> list[dict[str, Any]]:
        q = urllib.parse.urlencode({"state": "open", "assignee": assignee, "per_page": 100})
        return [i for i in self._paginate(f"/repos/{self.repo}/issues?{q}") if "pull_request" not in i]

    def get_timeline(self, number: int) -> list[dict[str, Any]]:
        return self._paginate(f"/repos/{self.repo}/issues/{number}/timeline?per_page=100")

    def get_closing_prs(self, number: int) -> list[dict[str, Any]]:
        query = (
            "query($owner:String!,$name:String!,$number:Int!){"
            "repository(owner:$owner,name:$name){issue(number:$number){"
            "closedByPullRequestsReferences(first:20,includeClosedPrs:false){"
            "nodes{number state author{login}}}}}}"
        )
        body, _ = self._req("POST", "/graphql", {"query": query, "variables": {"owner": self.owner, "name": self.name, "number": number}})
        if body and body.get("errors"):
            raise RuntimeError(f"GraphQL error: {body['errors']}")
        issue = ((body or {}).get("data") or {}).get("repository", {}).get("issue") or {}
        nodes = (issue.get("closedByPullRequestsReferences") or {}).get("nodes") or []
        return [{"number": pr["number"], "author": (pr.get("author") or {}).get("login") or ""} for pr in nodes if pr and pr.get("state") == "OPEN"]

    def add_assignees(self, number: int, logins: list[str]) -> dict[str, Any]:
        return self._req("POST", f"/repos/{self.repo}/issues/{number}/assignees", {"assignees": logins})[0]

    def remove_assignees(self, number: int, logins: list[str]) -> dict[str, Any]:
        return self._req("DELETE", f"/repos/{self.repo}/issues/{number}/assignees", {"assignees": logins})[0]

    def add_label(self, number: int, label: str) -> None:
        self._req("POST", f"/repos/{self.repo}/issues/{number}/labels", {"labels": [label]})

    def remove_label(self, number: int, label: str) -> None:
        try:
            self._req("DELETE", f"/repos/{self.repo}/issues/{number}/labels/{urllib.parse.quote(label, safe='')}")
        except RuntimeError as exc:
            if "(404)" not in str(exc):
                raise

    def set_status(self, number: int, status_name: str) -> None:
        """Set the issue's planning status (e.g. "In progress", "Backlog") so the Active tab matches the claim."""
        node_id = self.get_issue(number)["node_id"]
        query = 'query($o:String!,$n:String!){repository(owner:$o,name:$n){planningStatuses(first:50){nodes{id name}}}}'
        body, _ = self._req("POST", "/graphql", {"query": query, "variables": {"o": self.owner, "n": self.name}})
        nodes = (((body or {}).get("data") or {}).get("repository") or {}).get("planningStatuses", {}).get("nodes") or []
        status_id = next((s["id"] for s in nodes if s["name"].lower() == status_name.lower()), None)
        if not status_id:
            raise RuntimeError(f"no issue status named {status_name!r}")
        mutation = "mutation($i:ID!,$s:ID!){setIssueStatus(input:{issueId:$i,statusId:$s}){clientMutationId}}"
        body, _ = self._req("POST", "/graphql", {"query": mutation, "variables": {"i": node_id, "s": status_id}})
        if body and body.get("errors"):
            raise RuntimeError(f"GraphQL error: {body['errors']}")

    def post_comment(self, number: int, body: str) -> None:
        self._req("POST", f"/repos/{self.repo}/issues/{number}/comments", {"body": body})

    def add_reaction(self, comment_id: int, content: str) -> None:
        self._req("POST", f"/repos/{self.repo}/issues/comments/{comment_id}/reactions", {"content": content})


def get_linked_open_prs(api: Any, number: int, timeline: list[dict[str, Any]] | None = None) -> list[dict[str, Any]]:
    seen = {int(pr["number"]): pr for pr in api.get_closing_prs(number)}
    for ev in (timeline if timeline is not None else api.get_timeline(number)):
        if ev.get("event") != "cross-referenced":
            continue
        src = (ev.get("source") or {}).get("issue") or {}
        if "pull_request" in src and src.get("state") == "open":
            pr_num = int(src["number"])
            seen.setdefault(pr_num, {"number": pr_num, "author": (src.get("user") or {}).get("login") or ""})
    return list(seen.values())


def swap_labels(api: Any, number: int, current_labels: list[dict[str, Any]], *, claimed: bool) -> None:
    names = {lbl["name"].lower() for lbl in current_labels}
    add_lbl, rem_lbl = (CLAIM_LABEL, HELP_WANTED_LABEL) if claimed else (HELP_WANTED_LABEL, CLAIM_LABEL)
    if add_lbl not in names:
        api.add_label(number, add_lbl)
    if rem_lbl in names:
        api.remove_label(number, rem_lbl)
    set_status = getattr(api, "set_status", None)
    if set_status is not None:
        try:
            set_status(number, IN_PROGRESS_STATUS if claimed else BACKLOG_STATUS)
        except RuntimeError as exc:
            print(f"::warning::could not set the status of #{number}: {exc}")


def handle_closed(api: Any, number: int) -> None:
    """A closed issue is no longer being worked on: drop the claim label."""
    api.remove_label(number, CLAIM_LABEL)


def is_exempt(login: str, association: str, exempt_raw: str) -> bool:
    if (association or "").upper() in PRIVILEGED_ASSOCIATIONS:
        return True
    return login.lower() in {item.strip().lower() for item in (exempt_raw or "").split(",") if item.strip()}


def handle_comment(
    api: Any, *, issue_number: int, comment_id: int, body: str, author: str, author_association: str, exempt_raw: str = ""
) -> str:
    parsed = parse_command(body)
    if not parsed:
        return "ignored"
    cmd, target = parsed
    issue = api.get_issue(issue_number)
    if "pull_request" in issue:
        api.post_comment(issue_number, "Cannot claim a pull request; claim the issue it fixes instead.")
        return "refused:pr"
    if issue.get("state") != "open":
        api.post_comment(issue_number, f"Cannot {cmd}: this issue is closed.")
        return "refused:closed"
    if issue.get("locked"):
        api.post_comment(issue_number, f"Cannot {cmd}: this issue is locked.")
        return "refused:locked"

    assignees = [a["login"] for a in (issue.get("assignees") or [])]
    labels = issue.get("labels") or []

    if cmd == "claim":
        for lbl in labels:
            if lbl["name"].lower() in BLOCKED_LABELS:
                api.post_comment(issue_number, f"Cannot claim: this issue is labeled {sanitize(lbl['name'])}.")
                return "refused:label"
        others = [a for a in assignees if a.lower() != author.lower()]
        if others:
            api.post_comment(issue_number, f"Cannot claim: already assigned to {sanitize(others[0])}.")
            return "refused:assigned"
        if any(a.lower() == author.lower() for a in assignees):
            swap_labels(api, issue_number, labels, claimed=True)
            api.add_reaction(comment_id, "+1")
            return "already_claimed"
        for pr in get_linked_open_prs(api, issue_number):
            if pr["author"].lower() != author.lower():
                who = sanitize(pr["author"]) or "another user"
                api.post_comment(issue_number, f"Cannot claim: open pull request #{pr['number']} by {who} already links this issue.")
                return "refused:open_pr"
        if not is_exempt(author, author_association, exempt_raw):
            held = [
                i for i in api.list_open_issues(author)
                if i["number"] != issue_number and any(lbl["name"].lower() == CLAIM_LABEL for lbl in (i.get("labels") or []))
            ]
            unlinked = sum(
                1 for item in held if not any(pr["author"].lower() == author.lower() for pr in get_linked_open_prs(api, item["number"]))
            )
            if unlinked >= CLAIM_LIMIT:
                api.post_comment(issue_number, f"Cannot claim: you already hold {unlinked} claimed open issues with no linked open pull request (limit is {CLAIM_LIMIT}).")
                return "refused:limit"
        updated = api.add_assignees(issue_number, [author])
        if author.lower() not in [a["login"].lower() for a in (updated.get("assignees") or [])]:
            api.post_comment(issue_number, f"Could not assign {sanitize(author)}: GitHub dropped the assignment because this account cannot be assigned on this issue.")
            return "refused:unassignable"
        swap_labels(api, issue_number, labels, claimed=True)
        api.add_reaction(comment_id, "+1")
        return "claimed"

    release_login = target or author
    if release_login.lower() != author.lower() and (author_association or "").upper() not in PRIVILEGED_ASSOCIATIONS:
        api.post_comment(issue_number, "Cannot unclaim another user: only repository owners and collaborators can release someone else's claim.")
        return "refused:unauthorized"
    matched = next((a for a in assignees if a.lower() == release_login.lower()), None)
    if not matched:
        who = "you are" if release_login.lower() == author.lower() else f"{sanitize(release_login)} is"
        api.post_comment(issue_number, f"Cannot unclaim: {who} not assigned to this issue.")
        return "refused:not_assigned"
    updated = api.remove_assignees(issue_number, [matched])
    if not (updated.get("assignees") or []):
        swap_labels(api, issue_number, labels, claimed=False)
    api.add_reaction(comment_id, "+1")
    return "unclaimed"


def release_stale(api: Any, *, now: datetime | None = None, dry_run: bool = False) -> list[tuple[int, str]]:
    cutoff = (now or datetime.now(timezone.utc)) - timedelta(days=STALE_DAYS)
    released: list[tuple[int, str]] = []
    for issue in api.list_open_issues("*"):
        number, assignees = issue["number"], [a["login"] for a in (issue.get("assignees") or [])]
        if not assignees:
            continue
        timeline = api.get_timeline(number)
        if get_linked_open_prs(api, number, timeline=timeline):
            continue
        to_release: list[str] = []
        for login in assignees:
            ev = next(
                (e for e in reversed(timeline) if e.get("event") == "assigned" and ((e.get("assignee") or {}).get("login") or "").lower() == login.lower()),
                None,
            )
            if ev and ((ev.get("actor") or {}).get("login") or "").lower() == BOT_ACTOR and parse_iso(ev["created_at"]) < cutoff:
                to_release.append(login)
        if not to_release:
            continue
        if dry_run:
            for login in to_release:
                print(f"[dry-run] Would release #{number} from {login}")
                released.append((number, login))
            continue
        updated = api.remove_assignees(number, to_release)
        if not (updated.get("assignees") or []):
            swap_labels(api, number, issue.get("labels") or [], claimed=False)
        names = ", ".join(sanitize(u) for u in to_release)
        api.post_comment(number, f"Released claim from {names}: no linked open pull request after {STALE_DAYS} days. Anyone can /claim this issue.")
        released.extend((number, login) for login in to_release)
    return released


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="FoundrySettlements-Sunrise /claim issue bot")
    sub = parser.add_subparsers(dest="mode", required=True)
    sub.add_parser("detect")
    sub.add_parser("handle")
    sub.add_parser("release").add_argument("--dry-run", action="store_true")
    sub.add_parser("closed")
    args = parser.parse_args(argv)

    if args.mode == "detect":
        line = f"command={'true' if parse_command(os.environ.get('COMMENT_BODY', '')) else 'false'}\n"
        out = os.environ.get("GITHUB_OUTPUT")
        if out:
            with open(out, "a", encoding="utf-8") as fh:
                fh.write(line)
        else:
            sys.stdout.write(line)
        return 0

    api = GitHubAPI(os.environ["GITHUB_REPOSITORY"], os.environ["GITHUB_TOKEN"])
    if args.mode == "handle":
        res = handle_comment(
            api,
            issue_number=int(os.environ["ISSUE_NUMBER"]),
            comment_id=int(os.environ["COMMENT_ID"]),
            body=os.environ.get("COMMENT_BODY", ""),
            author=os.environ["COMMENT_AUTHOR"],
            author_association=os.environ.get("AUTHOR_ASSOCIATION", "NONE"),
            exempt_raw=os.environ.get("CLAIM_LIMIT_EXEMPT", ""),
        )
        print(f"claim-bot: {res}")
        return 0

    if args.mode == "closed":
        handle_closed(api, int(os.environ["ISSUE_NUMBER"]))
        print("claim-bot: closed issue unlabelled")
        return 0

    released = release_stale(api, dry_run=args.dry_run)
    print(f"claim-bot: released {len(released)} stale claim(s)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
