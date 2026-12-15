# Radio drama: the smallest app with the `account` grant

The app asks the lamp for tonight's episode on the Autonomous API, says its title, and tells the backend it was played.
It holds no key and no account token: `lamp.account(method, path, body)` asks the lamp to make one of the calls
the lamp's fixed list names, for built-in apps only (`docs/apps.md`, "Account calls"; the list and its exact paths are agreed on #10720: this sample's two paths are a stand-in on the fake backend).

```sh
cd lampOS/sdk/apps/radio-drama
PYTHONPATH=../../python/src python3 -m pytest -q tests   # on the SDK's fake lamp and its fake backend
```

Try your own paths: add a call to `LIST` in `tests/test_app.py` (the fake lamp's stand-in for the lamp's fixed list),
then set `fake.account_backend`. A path the list does not name, or one that is not plain (`..`, `%`, `?`, `//`), is `bad_request`.
On a lamp the call is made by `lamp-cloud` with the lamp's key, for the built-in app only; here it is the fake backend.
