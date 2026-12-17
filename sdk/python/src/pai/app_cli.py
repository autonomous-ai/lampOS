"""pai app and pai login: an app for the Store, from a folder (the library's lamp.store).

    pai app check my-app              check an app's folder or packed tar as the Store's reader does
    pai app pack my-app               pack it as the Store's unsigned tar, NAME-VERSION.tar
    pai login                         sign in to the Store with your Autonomous account's emailed code
    pai app submit my-app             check, then upload it for review (it stays unlisted)
    pai logout                        forget the Store sign-in kept here

The rules and the words are the SDK's `lamp app check|pack|submit` and `lamp login|logout`, and the
sign-in is kept where the SDK keeps it, so one sign-in serves both. Nothing here talks to a robot:
check and pack stay on this computer; submit and login talk to the Store. The Store commands take
--staging, or --store URL and --account URL. Plain lines by default; --json gives one document a line.

pai's own helpers are imported in each function, never at the top: pai imports this module.
"""

from __future__ import annotations

import argparse
import sys
from collections.abc import Callable
from pathlib import Path
from typing import Any

Run = Callable[[argparse.Namespace], int]


def add(command: Callable[[str, Run, str], argparse.ArgumentParser], common: argparse.ArgumentParser) -> None:
    """Add `pai app`, `pai login` and `pai logout` to pai: ``command`` is pai's own maker of a command,
    and ``common`` gives each verb --robot and --json, as every command has them."""
    login = _store_options(command("login", _login, "sign in to the Store with your Autonomous account's emailed code"))
    login.add_argument("--email", help="the account's email (asked if left out)")
    login.add_argument("--code", help="the emailed code, when you already have one (asked if left out)")
    login.add_argument("--token", help="keep this account token instead of signing in (also LAMP_STORE_TOKEN)")
    _store_options(command("logout", _logout, "forget the Store sign-in kept here"))

    app = command("app", _which, "an app, from a folder: check and pack it, push it to your paired robot, submit it to the Store")
    verbs = app.add_subparsers(dest="verb", required=True, metavar="verb")

    def verb(name: str, run: Run, text: str) -> argparse.ArgumentParser:
        sub = verbs.add_parser(name, parents=[common], help=text, description=text)
        sub.set_defaults(run=run)
        return sub

    check = verb("check", _check, "check app folders or packed tars as the Store's reader does")
    check.add_argument("paths", nargs="+", help="each an app's folder (with app.json) or a packed .tar")
    pack = verb("pack", _pack, "pack an app's folder as the Store's unsigned tar")
    pack.add_argument("folder")
    pack.add_argument("-o", "--output", help="the tar's path (NAME-VERSION.tar)")
    submit = _store_options(verb("submit", _submit, "check, then upload an app for review (it stays unlisted)"))
    submit.add_argument("path", help="an app's folder (packed for you) or a packed .tar")
    submit.add_argument("--icon", help="a PNG, exactly 1024x1024, 2 MB at most")
    submit.add_argument("--cover", help="a PNG, exactly 1600x900, 2 MB at most")
    submit.add_argument("--title", help="the Store's title, 100 characters at most")
    submit.add_argument("--description", help="plain text, 1000 characters at most")
    submit.add_argument("--category", help="a Store category slug")
    from .door.cli import add_app_verbs

    add_app_verbs(verb, _store_options)


def _store_options(sub: argparse.ArgumentParser) -> argparse.ArgumentParser:
    sub.add_argument("--staging", action="store_true", help="the staging Store and account, not production's")
    sub.add_argument("--store", help="the Store developer API's base URL (LAMP_STORE_URL)")
    sub.add_argument("--account", help="the account sign-in's base URL (LAMP_ACCOUNT_URL)")
    return sub


def _which(args: argparse.Namespace) -> int:
    from .cli import _Usage

    raise _Usage("pai app check PATH, pack FOLDER, push PATH, list, remove NAME, submit PATH, status or request-public ID")


def _where(args: argparse.Namespace) -> Any:
    from .store import endpoints

    return endpoints(staging=args.staging, store=args.store, account=args.account)


def _report_lines(report: Any) -> None:
    name = report.folder.name
    for line in report.errors:
        print(f"{name}: error: {line}")
    for line in report.warnings:
        print(f"{name}: warning: {line}")


def _check(args: argparse.Namespace) -> int:
    from . import cli
    from .store import check

    failed = 0
    for path in args.paths:
        report = check(path)
        if args.json:
            cli._print_json({"path": path, "ok": report.ok, "errors": report.errors, "warnings": report.warnings})
        else:
            _report_lines(report)
            if report.ok:
                print(f"{report.folder.name}: ok, an app (format 2)")
        failed += not report.ok
    return cli.FAILED if failed else cli.OK


def _pack(args: argparse.Namespace) -> int:
    from . import cli
    from .store import pack

    package = pack(args.folder)
    out = Path(args.output or f"{package.name}-{package.version}.tar")
    try:
        out.write_bytes(package.data)
    except OSError as error:
        return cli._fail(cli.FAILED, f"can't write {out}: {error.strerror}", args.json)
    if args.json:
        cli._print_json({"path": str(out), "name": package.name, "version": package.version,
                         "bytes": len(package.data), "sha256": package.sha256})
    else:
        print(f"{out}: {package.name} {package.version}, {len(package.data)} bytes, sha256 {package.sha256} "
              "(unsigned: the Store signs it at approval)")
    return cli.OK


def _package_for_upload(path: str, as_json: bool) -> tuple[bytes, str] | None:
    """The bytes to upload and their file name: a folder packed, a tar as it is; either refused
    here, before anything is sent, if the check refuses it."""
    from . import cli
    from .store import check, pack

    report = check(path)
    if as_json:
        cli._print_json({"path": path, "ok": report.ok, "errors": report.errors, "warnings": report.warnings})
    else:
        _report_lines(report)
    if not report.ok:
        print(f"pai: {report.folder.name}: refused by the check, so nothing was sent", file=sys.stderr)
        return None
    if Path(path).is_dir():
        package = pack(path)
        return package.data, f"{package.name}-{package.version}.tar"
    return Path(path).read_bytes(), Path(path).name


def _submit(args: argparse.Namespace) -> int:
    from . import cli
    from .store import Store, describe

    store = Store.signed_in(where=_where(args))
    upload = _package_for_upload(args.path, args.json)
    if upload is None:
        return cli.FAILED
    data, filename = upload
    art = {key: Path(value).read_bytes() for key, value in (("icon", args.icon), ("cover", args.cover)) if value}
    app = store.submit(data, filename=filename, title=args.title, description=args.description, category=args.category, **art)
    if args.json:
        cli._print_json(app)
    else:
        print(describe(app))
        print("submitted: a reviewer reads it next; `pai app status` follows the review")
    return cli.OK


def _typed(prompt: str, without: str) -> str:
    """What the person types at `prompt`. With no one to type (stdin closed, or a script), `without` says what to do."""
    from . import cli

    try:
        return input(prompt).strip()
    except EOFError:
        print(file=sys.stderr)  # the prompt's line is still open
        raise cli._Usage(without) from None


def _login(args: argparse.Namespace) -> int:
    from . import cli
    from .store import Store, save_token

    where = _where(args)
    if args.token:
        path = save_token(args.token, where, args.email)
        said = f"kept the token for {where.account} in {path}"
    else:
        email = args.email or _typed("Your Autonomous account's email: ", "no email was typed: give --email you@example.com")
        store = Store(where=where)
        if not args.code:
            store.send_code(email)
            print(f"a sign-in code is on its way to {email}", file=sys.stderr if args.json else sys.stdout)
        code = args.code or _typed(
            "The code from the email: ",
            f"no code was typed. When it arrives, finish with the same options and: pai login --email {email} --code CODE",
        )
        token = store.sign_in(email, code)
        path = save_token(token, where, email)
        said = f"signed in as {email}; the token is kept in {path} (0600)"
    cli._print_json({"signed_in": True, "account": where.account, "kept": str(path)}) if args.json else print(said)
    return cli.OK


def _logout(args: argparse.Namespace) -> int:
    from . import cli
    from .store import forget_token

    where = _where(args)
    forgot = forget_token(where)
    if args.json:
        cli._print_json({"signed_out": forgot, "account": where.account})
    else:
        print(f"signed out of {where.account}" if forgot else f"no sign-in kept for {where.account}")
    return cli.OK
