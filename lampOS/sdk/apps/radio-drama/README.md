# Radio drama: the smallest app with the `account` grant

The app asks the lamp for tonight's episode on the Autonomous API, says its title, and tells the backend it was played.
It holds no key and no account token: `lamp.account(method, path, body)` asks the lamp to make one of the calls
`app.json`'s `account` list names (`docs/apps.md`, "Account calls").

```sh
cd lampOS/sdk/apps/radio-drama
PYTHONPATH=../../python/src python3 -m pytest -q tests   # on the SDK's fake lamp and its fake backend
```

Try your own paths: add a call to `account` in `app.json` and to `LIST` in `tests/test_app.py`, then set
`fake.account_backend`. A path the list does not name, or one that is not plain (`..`, `%`, `?`, `//`), is `bad_request`.
The real call, with the lamp's key held by `lamp-cloud`, is not on yet: a lamp answers `unavailable`.
