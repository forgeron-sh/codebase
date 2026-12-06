#!/usr/bin/env python3
"""Check the `work/` folder of a repository that follows the Nanofactory method.

Managed by the `nanofactory` layer. Python 3.11 or later, standard library only.

    python3 .nanofactory/check.py [work-dir]

Prints one line per error, `path: message`, and exits 1 if there is any.
A repository that migrated from an older system may write `work/nanofactory.toml`
(see METHOD.md section 9):

    ignore = ["spikes"]       # folders of work/ that are not read (archive never is)
    [legacy]                  # the highest number per prefix before the migration
    MIS = 123
    DEC = 80

Entities numbered at or below their prefix's legacy number are history: they are exempt
from the states, `decided` and report checks. Front matter and unique ids still apply.
"""

from __future__ import annotations

import re
import sys
import tomllib
from pathlib import Path

STATES = {
    "initiative": {"draft", "planned", "active", "review", "achieved", "dropped"},
    "pitch": {"idea", "exploring", "shaped", "bet", "dropped"},
    "delivery": {"draft", "planned", "active", "review", "done", "abandoned"},
    "mission": {"draft", "ready", "running", "review", "human", "done", "problem", "abandoned"},
    "ticket": {"triage", "backlog", "shaping", "planned", "in_progress", "done", "wont_do"},
    "question": {"open", "answered", "assumed"},
    "decision": {"proposed", "accepted", "rejected", "superseded"},
    "bench": {"asked", "researching", "trying", "workshop", "recommended", "decided", "dropped"},
    "research": {"current", "stale"},
}
PREFIX = {
    "initiative": "INI",
    "pitch": "PIT",
    "delivery": "DLV",
    "mission": "MIS",
    "decision": "DEC",
    "bench": "BEN",
    "research": "RES",
}
TICKET_TYPES = {"DEF", "RSK", "DBT", "TSK", "REQ", "QST"}
REPORT_FIELDS = (
    "mission", "date", "minutes", "budget", "budget_exceeded", "review", "verdict",
    "blocking", "cause", "verified", "not_verified", "deviations", "tickets_created",
)
CAUSES = {"contract", "infra", "scope", "review-loop", "none"}
ID = re.compile(r"^([A-Z]{3})-(\d{4,})$")


class Checker:
    def __init__(self, work: Path) -> None:
        self.work = work
        self.errors: list[str] = []
        self.config: dict = {}
        self.ids: dict[str, Path] = {}
        self.entities: dict[str, dict[str, dict]] = {k: {} for k in (*PREFIX, "ticket")}

    def err(self, path: Path, msg: str) -> None:
        try:
            shown = path.relative_to(self.work.parent)
        except ValueError:
            shown = path
        self.errors.append(f"{shown}: {msg}")

    def front(self, path: Path) -> dict | None:
        try:
            text = path.read_text(encoding="utf-8")
        except (OSError, UnicodeDecodeError) as e:
            self.err(path, f"cannot read ({e.__class__.__name__})")
            return None
        lines = text.split("\n")
        if not lines or lines[0].strip() != "+++":
            self.err(path, "no TOML front matter (first line must be +++)")
            return None
        try:
            end = next(i for i in range(1, len(lines)) if lines[i].strip() == "+++")
        except StopIteration:
            self.err(path, "front matter is not closed by +++")
            return None
        try:
            return tomllib.loads("\n".join(lines[1:end]))
        except tomllib.TOMLDecodeError as e:
            self.err(path, f"front matter is not valid TOML: {e}")
            return None

    def states(self, kind: str) -> set[str]:
        return STATES[kind]

    def legacy(self, ident: object) -> bool:
        """An entity numbered at or below its prefix's legacy number is history."""
        if not isinstance(ident, str) or not ID.match(ident):
            return False
        table = self.config.get("legacy", {})
        limit = table.get(ident[:3]) if isinstance(table, dict) else None
        return isinstance(limit, int) and not isinstance(limit, bool) and int(ident[4:]) <= limit

    def register(self, kind: str, path: Path, data: dict, stem: str) -> None:
        ident = data.get("id")
        if not isinstance(ident, str) or not ident:
            self.err(path, "missing id")
            return
        m = ID.match(ident)
        expected = PREFIX.get(kind)
        if not m or (expected and m.group(1) != expected):
            self.err(path, f"id {ident!r} is not {expected or 'a ticket id'}-nnnn")
            return
        if not (stem == ident or stem.startswith(ident + "-")):
            self.err(path, f"file name does not start with its id {ident}")
        if ident in self.ids:
            self.err(path, f"id {ident} is also used by {self.ids[ident].relative_to(self.work.parent)}")
            return
        self.ids[ident] = path
        status = data.get("status")
        if status not in self.states(kind) and not self.legacy(ident):
            self.err(path, f"status {status!r} is not one of the {kind} states")
        self.entities[kind][ident] = data

    def ignored(self, path: Path) -> bool:
        rel = path.relative_to(self.work).parts
        skip = {"archive", *self.config.get("ignore", [])}
        return bool(rel) and rel[0] in skip

    def files(self, folder: str, pattern: str) -> list[Path]:
        base = self.work / folder
        if not base.is_dir():
            return []
        return sorted(p for p in base.glob(pattern) if p.is_file() and not self.ignored(p))

    def run(self) -> int:
        if not self.work.is_dir():
            print(f"{self.work}: not a directory")
            return 1
        cfg = self.work / "nanofactory.toml"
        if cfg.is_file():
            try:
                self.config = tomllib.loads(cfg.read_text(encoding="utf-8"))
            except (tomllib.TOMLDecodeError, OSError) as e:
                self.err(cfg, f"invalid: {e}")

        for kind, folder in (("decision", "decisions"), ("delivery", "deliveries"),
                             ("initiative", "initiatives"), ("pitch", "pitches"),
                             ("research", "research")):
            for p in self.files(folder, "*.md"):
                if p.name == "README.md":
                    continue
                data = self.front(p)
                if data is not None:
                    self.register(kind, p, data, p.stem)
        for p in self.files("benches", "*/bench.md"):
            data = self.front(p)
            if data is not None:
                self.register("bench", p, data, p.parent.name)
        missions: list[tuple[Path, dict]] = []
        for p in self.files("missions", "*/mission.md"):
            data = self.front(p)
            if data is not None:
                self.register("mission", p, data, p.parent.name)
                missions.append((p, data))
        for p in self.files("tickets", "*.md"):
            self.ticket(p, triage=False)
        for p in self.files("tickets/triage", "*.md"):
            self.ticket(p, triage=True)
        for p, data in missions:
            self.mission(p, data)
        for ident, data in self.entities["delivery"].items():
            self.decided(self.ids[ident], data)
        for line in self.errors:
            print(line)
        return 1 if self.errors else 0

    def ticket(self, path: Path, triage: bool) -> None:
        data = self.front(path)
        if data is None:
            return
        kind = data.get("type")
        ident = data.get("id", "")
        if not kind and isinstance(ident, str) and ID.match(ident):
            kind = ident[:3]
        if kind not in TICKET_TYPES:
            self.err(path, f"type {kind!r} is not one of {', '.join(sorted(TICKET_TYPES))}")
            return
        states = self.states("question") if kind == "QST" else self.states("ticket")
        if triage:
            if ident:
                self.err(path, "a ticket in triage has no number yet (id = \"\"); nf-plan numbers it")
            if re.match(r"^[A-Z]{3}-\d{4,}", path.stem) and not path.stem.startswith("MIS-"):
                self.err(path, "a ticket in triage is named after its mission (MIS-nnnn-slug), not a ticket number")
            if data.get("status") not in states:
                self.err(path, f"status {data.get('status')!r} is not a {'question' if kind == 'QST' else 'ticket'} state")
            return
        if not ident:
            self.err(path, "a numbered ticket needs an id; unnumbered tickets live in tickets/triage/")
            return
        if not isinstance(ident, str) or not ID.match(ident) or ident[:3] != kind:
            self.err(path, f"id {ident!r} does not match type {kind}")
            return
        if not (path.stem == ident or path.stem.startswith(ident + "-")):
            self.err(path, f"file name does not start with its id {ident}")
        if ident in self.ids:
            self.err(path, f"id {ident} is also used by {self.ids[ident].relative_to(self.work.parent)}")
            return
        self.ids[ident] = path
        if data.get("status") not in states and not self.legacy(ident):
            self.err(path, f"status {data.get('status')!r} is not a {'question' if kind == 'QST' else 'ticket'} state")
        self.entities["ticket"][ident] = data

    def decided(self, path: Path, data: dict) -> None:
        if self.legacy(data.get("id")):
            return
        for dec in data.get("decided", []) or []:
            got = self.entities["decision"].get(dec)
            if got is None:
                self.err(path, f"decided names {dec}, which does not exist")
            elif got.get("status") != "accepted":
                self.err(path, f"decided names {dec}, which is {got.get('status')!r}, not accepted")

    def mission(self, path: Path, data: dict) -> None:
        delivery = data.get("delivery", "")
        if delivery and delivery not in self.entities["delivery"]:
            self.err(path, f"delivery {delivery} does not exist")
        self.decided(path, data)
        for dep in data.get("depends_on", []) or []:
            if dep not in self.entities["mission"]:
                self.err(path, f"depends_on names {dep}, which does not exist")
        for t in [] if self.legacy(data.get("id")) else data.get("closes", []) or []:
            if t not in self.entities["ticket"]:
                self.err(path, f"closes names {t}, which is not a numbered ticket in tickets/")
        budget = data.get("budget")
        if budget is not None and (not isinstance(budget, int) or isinstance(budget, bool) or budget <= 0):
            self.err(path, "budget must be a positive number of minutes")
        ident = data.get("id", "")
        if data.get("status") != "done" or self.legacy(ident):
            return
        report = path.parent / "report.md"
        if not report.is_file():
            self.err(path, "a done mission needs report.md")
            return
        rep = self.front(report)
        if rep is None:
            return
        missing = [f for f in REPORT_FIELDS if f not in rep]
        if missing:
            self.err(report, f"front matter lacks {', '.join(missing)}")
        if rep.get("mission") not in (None, ident):
            self.err(report, f"mission is {rep.get('mission')!r}, the folder is {ident}")
        if "cause" in rep and rep["cause"] not in CAUSES:
            self.err(report, f"cause {rep['cause']!r} is not one of {', '.join(sorted(CAUSES))}")


def main(argv: list[str]) -> int:
    work = Path(argv[1]) if len(argv) > 1 else Path("work")
    return Checker(work.resolve()).run()


if __name__ == "__main__":
    sys.exit(main(sys.argv))
