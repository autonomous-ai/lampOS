# Setup for a home (#806)

> The updater `lamp-update` keeps its original program name, paths and settings.

A lamp in a home is set up by its person, with a phone and no engineer: the
home's Wi-Fi, the voice's service, the person's name and time zone. Holding the
reset pinhole (RESET, on the back of the base) with a paperclip for 5 s and
letting go takes it back to setup and wipes the person's data. The
first builder decided (2026-10-15) that V2 ships with **V1's setup flow**, not
a new one. This page studies that flow and says, part by part, what V2 takes.

The study read V1 on `origin/main` at `be040af6704d`. Paths below are V1's,
on that commit. Nothing here was run on a lamp.

## What a person does in V1

1. **Power on.** The light breathes dim white, then shows "booting". The Go
   server (`os-server`) reads `set_up_completed` in `/root/config/config.json`;
   while it is false it starts the hotspot and turns the light solid white
   (`system/server/config_watch.go`). The lamp says nothing during setup.
2. **The phone joins the open hotspot** `lamp-xxxx` (no password; the suffix is
   the last four characters of the board serial or the Ethernet address). It
   gets an address in `192.168.100.50–150`; the lamp is `192.168.100.1`.
3. **The setup page.** Normally the autonomous.ai account page opens it as
   `http://192.168.100.1/setup?llm_api_key=…&device_id=…&parent_origin=…`.
   Any address also reaches the lamp: the hotspot's DNS answers every name with
   the lamp, and `/` redirects to `/setup`. The phones' sign-in checks
   (`/generate_204`, `/hotspot-detect.html`, …) get 204, so no sign-in sheet
   pops up; the person opens a browser.
4. **The wizard** shows one step in normal use: pick the home network, type
   its password, say whether to send health and crash reports (a box that
   shows the kept answer, ticked when none is kept, as reports are on by
   default; only a change is sent, and unticking it keeps a no, #2862,
   #8642), press Setup. The page's admin password defaults to the
   sticker suffix. The AI, channel, language and voice steps appear only with
   `?debug=true`.
5. **"Your device is joining Wi-Fi…"** The light blinks blue. About 2 s after
   Setup the hotspot drops (the lamp has one radio). The page follows the lamp
   to its new address if it caught it.
6. **"Preparing your robot's voice…"**, up to 5 minutes. Then the light goes
   to rest and the agent greets the person.
7. Optional: record "My Voice" (a name and a recording) and a face.
   **Time zone is not in setup**: it is in Settings, behind the admin login.

## How V1 does it

| Part | V1 code and files |
|---|---|
| Server | `system/server/device/delivery/http/handler.go` (`Setup`, `SetupStatus`, `WifiProvision`), `system/device/setup.go`, `system/network/{service,recovery,setup_failure}.go`. Behind nginx on port 80, which serves the web bundle and proxies `/api` to `127.0.0.1:5000`. |
| API | `POST /api/device/setup` (open until setup is done; body `SetupRequest`: `device_id`, `llm_api_key`, `llm_base_url`, optional `ssid`/`password`, …), `GET /api/device/setup/status` (`phase: idle/connecting/connected/failed`, `lan_ip`, `error`, `mac`, `run`, `set_up_completed`, `runtime_phase`), `GET /api/network` (scan), `POST /api/device/wifi-provision` (hotspot clients only), `POST /api/system/factory-reset`. |
| Page | `system/web/src/pages/setup/*`, `hooks/setup/useSetupStatusPolling.ts`, `pages/wifi-provision/WifiProvision.tsx`. |
| Radio | Image scripts written by `scripts/imager/build-orangepi.sh`: `device-ap-mode` (hostapd, open 2.4 GHz channel 6, dnsmasq answering every name with `192.168.100.1`), `device-sta-mode`, `connect-wifi SSID [PASS]` (rewrites `wpa_supplicant-wlan0.conf`). The image removes NetworkManager. |
| Done | `set_up_completed: true` in `config.json`, written only after the agent runtime is ready. Also there: the Wi-Fi name and password in plain text, `llm_*`, `device_id`, the admin password's bcrypt hash. |
| Time zone | `system/device/timezone.go`: writes `/etc/localtime` and `/etc/timezone`, runs `timedatectl` when present. |
| Reset | Orange Pi: a separate button on chip 0 line 100 (header pin 37), pull-up, active low, held 5 s (`robots/lamp/gpio_button.json`). HAL says "Factory reset starting", waits 3 s, releases the servos, then calls `POST /api/system/factory-reset`, which wipes `config.json`, the agent's state, users and strangers, snapshots, the Wi-Fi configuration, logs and every runtime's persona and memory, keeps `bootstrap.json` and the image, and reboots. At most once in 5 minutes. |

**The Wi-Fi switch.** After Setup: 2 s, `connect-wifi`, then up to 60 s for the
named network **and** the Internet; two wrong-key reports from wpa_supplicant
end it early as `wrong_password` (others: `ssid_not_found`, `no_dhcp`,
`no_internet`). On failure nothing is saved and the hotspot comes back in about
5–8 s. **The stuck-screen fix:** while the hotspot is still up, a loop
publishes the new LAN address every second; the page polls status every
600 ms, calls the hotspot lost after 5 s of silence, tries the new address
first, then `<host>.local` every 2 s, and shows failure at 80 s. On a first
setup the hotspot often drops before DHCP finishes, and on routers that block
mDNS nothing can redirect: the page can show failure after a join that worked.
After setup, 90 s without Wi-Fi brings back a recovery hotspot, which retries
the saved network every 2 minutes only while no phone is on it.

## Verdicts for V2

| Part | Verdict | Why |
|---|---|---|
| Open hotspot `lamp-xxxx`, `192.168.100.1`, every name answered with the lamp | **Take as is** | The same on a V2 lamp, which runs on V1's image. |
| `device-ap-mode`, `device-sta-mode` on the image | **Take as is** | Field-tested on these boards; NetworkManager is not on the image. |
| `connect-wifi SSID PASS` | **Take with a change** | It puts the password on a command line. V2 writes `wpa_supplicant-wlan0.conf` itself, private, then runs `device-sta-mode`. |
| 204 answers to the phones' sign-in checks | **Take as is** | Keeps phones from fighting the page; the person opens a browser, as now. |
| The new address published early, the `run` counter, the status reply's shape | **Take as is** | It is the fix for the stuck screen. |
| The page's redirect order and its 600 ms / 5 s / 2 s / 80 s timings | **Take as is** | Field-tested. |
| Join rules: 60 s, two wrong keys end it, named failures, hotspot back, nothing saved on failure | **Take as is** | They handle the most common failure. |
| 90 s loss to a recovery hotspot, retry every 2 min only with no phone on it | **Take as is** | `pai-surround` already has the same numbers. |
| The setup page (React bundle served by nginx) | **Take with a change** | The same Wi-Fi step and progress screens, served by V2 from the same paths with the same API shapes; the agent, channel and MQTT parts removed; a name and a time zone added. |
| Credentials only through the account page's URL | **Decided: the user's key, as in V1** | The owner, 2026-10-16 16:13 (#806, relayed by Leo; it replaces the first builder's 12:36): the key is the user's, and the factory has none to write. The account page (`/setup?llm_api_key=…&device_id=…`) or the app posts it down in `POST /api/device/setup`, and setup writes it to the voice's credential and the Policy's `jev.key`, root's, 0600, never logged or echoed. `install` still copies V1's key on a lamp that ran V1 (#1102). A reset wipes it with the rest of the person's data. |
| Admin password = sticker suffix | **Take as is** | The person has the sticker; refuse to start if the hardware ID is unreadable. |
| `set_up_completed` | **Take with a change** | One marker of V2's own, written only after the voice is healthy (not an agent); `pai.target` starts only when it exists. |
| Agent runtime, channels | **Leave** | V2 has none of them. |
| The backend's link: the MQTT four (`mqtt_endpoint`, `mqtt_port`, `mqtt_username`, `mqtt_password`), `fa_channel`, `fd_channel`, `device_id`, `llm_base_url` | **Keep** (17 Oct, #1396) | The Autonomous app sends them in the setup request (`ecm-sds-mobile` v3). They are kept so a lamp set up now can come online in the app later (`pai-cloud`, #1396) without being set up again. `pai-cloud` reads them when it is on (`PAI_CLOUD=on`, `cloud.md`, #1418): the MQTT link and the backend's ping. |
| Name and time zone | **Take with a change** | V1 does not ask during setup. V2 asks for both; the zone is written the way `timezone.go` does it. |
| Reset button: line 100, 5 s, a spoken notice, the wipe, a reboot | **Take with a change** | Same button and hold. V2 wipes its own stores (below) and the Wi-Fi configuration, then restarts into setup. |
| MQTT soft reset | **Leave** | Cloud only, and it keeps the Wi-Fi. |
| Running V1's whole `os-server` for setup | **Leave** | After Wi-Fi it waits up to 120 s for an agent runtime and drives the light through HAL; neither exists beside lampOS, and both would need V1 changes. |

## What setup must write for pai

What lamp-4ace's units read today (`deploy/lamp-4ace/`):

| Item | Today | What setup writes |
|---|---|---|
| Wi-Fi | V1's `wpa_supplicant-wlan0.conf` | The same file, mode 0600. |
| The voice's service | `/etc/pai/voice/provider.json`, which names a credential file | The user's key, in that file and in the Policy's `/etc/pai/policy/jev.key` (#806, 16:13); `provider.json` comes with `install`. |
| Update trust | `/etc/lampOS/update/key.pub` | Nothing: a trust root belongs in the image, not on a page anyone near the lamp can open. |
| Time zone | Schedule takes `--zone Asia/Ho_Chi_Minh`; Memory, Expression and the policy take `--utc-offset-minutes 420` | `/etc/localtime` and `/etc/timezone`, and `/etc/pai/zone.env` again (#820). The product's memory, Expression and skills take `--zone system`, which follows `/etc/localtime` across daylight saving and without a restart; schedule (`PAI_ZONE`) reads `zone.env`. A zone the parts' own zone data lacks leaves `zone.env` as install wrote it, since schedule would not start on it. The voice reads `/etc/localtime` itself. |
| The person's name | Read by the voice with `PAI_PERSON_NAME` (the product unit sets it, #806): told to the model after its character, and the hello's name when no face is known (`crates/voice/src/person.rs`). The instruction says the lamp belongs to the person who set it up and gives that name as the answer to "who owns this lamp?" when the name is available to the turn. If the file is absent, the character tells the model to say it cannot verify the owner rather than claiming it has none. With `PAI_PERSON_NAME_OWNER_ONLY=on` (#2602; on in the product since #4461) it is not in the character: a line is told it only when it is the owner's own known face (the face kept under the typed name, alone in view); never nobody in view, an unknown face, another known face or two faces. Beside it the voice always (#3884) tells a second-route reply the owner is most likely the one speaking unless someone else is seen or heard now, so the owner alone, or looking away within 8 s of the eyes knowing their face, is named right after setup too; nobody known in view is never named, the private room (`PAI_PRIVATE_ROOM`) included (B5186). The owner's own "forget everything about me" removes the file once their memory is emptied, and the second route reads it again for each reply, so the lamp names no one from the next (#4461, `person::forget_with_everything`, `memory.md`) | A private file, one line: `/etc/pai/person/name`. |
| The owner's language (#4473) | Read by the voice at each start with `PAI_LANGUAGE_FILE` (the product unit sets it): `en`, `vi`, `ja`, `zh` or `ko`; no file, empty, `en` or unknown is English, as before ([second-voice.md](second-voice.md), "The owner's language"). Written by setup when the request names one (below) and by the app's `language.set` ("Changed after setup"); `pai-cloud` reads it back as `system.info`'s `host.language` | `/etc/pai/setup/language` (`language` in the settings), one line, root's, 0644. A reset keeps it, as the zone. |
| The backend's link | `pai-cloud`, on in the product (`PAI_CLOUD=on` in its unit, #1418, #1815) | `/etc/pai/setup/backend.json` (`backend` in the settings), root's, 0600, written after the zone and before the key. It holds the fields above when the request carries a whole link: an endpoint, a port (a number, or digits), both channels, each field at most 512 bytes with no space or control character (the password may hold spaces). A missing or broken link writes nothing; when the request named one (an `mqtt_endpoint`) the journal gets one line naming the fields that were missing or not valid, never their values. The device's id, the endpoint, the port and both channels are needed; the base, the username and the password may be empty. Neither a broken link nor one that cannot be written fails setup: the lamp joins the Wi-Fi and talks, and only its place in the app waits. The password never appears in a debug line, and a crashed write's temporary file is removed at start. |
| The person's answer on health and crash reports | `pai-cloud`, with `PAI_REPORTS=on` (#1683, `cloud.md`, "Health and crash reports") | `/etc/pai/setup/reports.json` (`reports` in the settings), root's, **0644** so `pai-cloud` (as `pai`) reads it where it is: `{"share": bool, "asked": 1, "at": "<RFC 3339 UTC>"}`, written after the backend's link and before the key, at every setup that gives an answer, a no included. `share` is true only for the JSON `true` in the request's `share_reports`; `false`, `null`, `"true"`, `1` or anything else given is no. A request without `share_reports` (V1's page, an app that doesn't ask) gives no answer: nothing is written and a record already there stays, so a person's no outlasts a setup again; with no record, reports are on (`pai_msgs::consent::reports_by_default`, the product owner on 25 Nov 2026). This crate's own page always sends its box. `asked` is the question's wording, so a later wording asking for more starts at no. Best effort: a write that fails never fails setup, and what was kept before stands. |
| Each Wi-Fi join's outcome, counted (#6256 F8) | `pai-cloud`, when counting is enabled and the person consents (`cloud.md`, "Report counters") | `/etc/pai/setup/wifi-setup.json`, root's, **0644**: running totals `{"attempts", "ok", "fail_password", "fail_no_ip", "fail_other"}` (`wrong_password` is `fail_password`, `no_dhcp` is `fail_no_ip`, any other reason `fail_other`). Setup skips the write after each join because `wifi_counts::on()` returns false. Numbers only, never a network's name or password. A write that fails is said in the journal and never fails setup. |

## The person's data, which reset wipes

Reset restores Connect SDK to On for the next setup. It clears the
shared `developer.conf` choice, its
`/etc/systemd/system/pai-control.service.d/developer.pending` recovery
record, and the obsolete `/etc/pai/kit` folder. See [developer kit lifecycle](developer-kit-product.md).

Reset stops the installed `pai-setup-*` and `pai-skills-manage@` writers
and clears app packages and state under `/opt/pai/apps`,
`/var/lib/pai-apps-state` and `/var/lib/pai-apps-staging`.

From the units (lamp-4ace's and the product's) and the reset plans: memory `/var/lib/pai-memory`, faces
`/var/lib/pai-eyes/people.json`, its exact interrupted-write siblings
`people.json.new` and `people.json.repair.new` in the same directory, the
faces from photos not yet confirmed (`people.json.from-photos`, and
`people.json.from-photos.new` a cut save left, only with `--photo-dir`), what the eyes set aside beside it
(`/var/lib/pai-eyes/set-aside`, #1505), a labelled session's face reads
(`seems.log`), the glance log (`glance.log`) and the owner's voice print for
the linked services' sends (`owner-voice.json`, and `owner-voice.json.new`
half written) in the same folder, a vision evaluation's recordings
(`/var/lib/pai-eyes/record`, only with `pai-eyes --record on`) and its own
people file (`/var/lib/pai-eyes/eval-people.json`, with
`eval-people.json.new`, `eval-people.json.repair.new`,
`eval-people.json.from-photos` and `eval-people.json.from-photos.new` beside
it; `tools/vision-session.sh`, #9325), tasks
`/var/lib/pai-tasks/store` and their targets (`targets.json` beside it), the
skills' state `/var/lib/pai-skills-state` (daily routine claims included),
the pushed skills and the owner's yes to them `/var/lib/pai/skills-dev`, the
lasting light and volume limits `/var/lib/pai-output-caps`, schedule `/var/lib/pai-schedule/store`, voice sessions
`/var/lib/pai/voice/sessions`, reminder delivery
`/var/lib/pai/voice/schedule-delivery`, with each reminder's offline clip,
its words as sound, inside it at `schedule-delivery/ring-clips`
(`PAI_OFFLINE_RINGS`, #8708; no plan path of its own, #7771), the
conversation thread
`/run/pai-voice/thread.json`, the voice's first-output log
`/var/lib/pai/voice/first-output`, what the voice has told of tasks
`/var/lib/pai/voice/tasks-told` (its default, `PAI_TASKS_TOLD`), the
near rule's bar measured at setup `/var/lib/pai/voice/near-call.json`
(#753), the
skills made by voice and kept unconfirmed `/var/lib/pai/voice/made-skills`
(`PAI_MAKE_SKILL`, #2011), the "that was weird" session copies
`/var/lib/pai/voice/marked` (`PAI_MARK_WEIRD`, #7771), the ids of the
turns sent to the account `/var/lib/pai/voice/history-marks.json` (#7771;
not `history-forget.json` beside it, #8125's record of the account's delete
still owed, which holds no words and is how the voice notices a reset), the
person's light kept across a restart `/var/lib/pai/light` (emptied)
(`PAI_LIGHT_KEEP`), and the privacy light's look kept there too
(`privacy.json`, #8696: none there is red), the journal the image keeps on the eMMC
`/var/lib/pai-journal`, a first-time setup's and the last two boots' (#5144,
#5358, install.md), the
voice's software mute and sleep from the head (`/var/lib/pai/voice/mute`,
`--controls-mute`, #711), the
policy's log `/var/lib/pai-policy`, the person's parts of Harness under
the tasks part's home (`/var/lib/pai-tasks/.harness/` `auth`,
`connections`, `computer-id`, `cli/data`, `agent-messages`, `hook-routes`
and `logs`: the sign-in, the pairings and what they left; not `.harness`
whole, which is Harness itself, its CLI and its own Node, and not the
Harness service `install` set up, #934; Nine on #1016), the work folder
Hermes and OpenClaw share on the lamp (`/var/lib/pai-tasks/harnesses/pai-tasks`,
emptied; pai-tasks writes the lamp's `AGENTS.md` again at its start), and
Hermes's and OpenClaw's own per-person files, in a step of their own before
the plan's paths (`reset::forget_agents`, #6343, below; before them since
#7868, so OpenClaw's check of its cut runs while pai-cloud's forwarder
token, which OpenClaw's wrapper needs, is still there), right after them
every other engine's home under `/var/lib/pai-agents` (Claude Code's,
Codex's and any engine's transcripts, history, memory files and sign-ins:
each home emptied and kept with its owner and mode, anything else there
removed; `reset::forget_engine_homes`, #7771, below), then the text logs
and the eMMC log copy (`syslog`, `user.log`, `kern.log` and `auth.log` in
the `/var/log` RAM disk and then in `/var/log.hdd`, the copy orangepi-ramlog syncs it into,
truncated in place, their rotated copies removed, and each folder of
`/var/log.hdd/journal` emptied; `reset::forget_logs`, #7771, below), the user's key
(`/etc/pai/voice/credential` and `/etc/pai/policy/jev.key`, #806,
16:13), the person's own keys (`/etc/pai/voice/own`, `PAI_OWN_KEYS`), the
person's folder `/etc/pai/person`, emptied whole and kept with its owner
and mode (the name, `/etc/pai/person/name`, the owner's place from the app,
`/etc/pai/person/place`, #4333, and anything a write left beside them, one
plan path, #7771, so the plan keeps within its bound, `reset::MOST_WIPES`), the lamp's name in the app given after setup (`/etc/pai/setup/display-name`, #1959), the owner's chosen voice and character words from the app (`/etc/pai/setup/voice` and `/etc/pai/setup/character`, #5394) and the energy kept with the words (`/etc/pai/setup/energy`, #6893), the backend's link (`/etc/pai/setup/backend.json`, with the broker's password, #1396) and `pai-cloud`'s rotated login (`/var/lib/pai-cloud`, the same), the developer-deployed apps (`/var/lib/pai-bridge`, Bridge's StateDirectory), pai-control's certificate and paired computers (`/var/lib/pai-control`) and the owner's developer setting, its drop-in (`/etc/systemd/system/pai-control.service.d/developer.conf`, `control.set`), and the owner's local agent switch, its drop-in (`/etc/systemd/system/pai-control.service.d/agent.conf`, `control.set_agent`), the owner's dev monitor, pai-peek's drop-in (`/etc/systemd/system/pai-peek.service.d/monitor.conf`, `monitor.set`, #5883), and the turns it kept with their words (`/var/lib/pai-peek`, its `StateDirectory`, #9211, peek.md), the owner's Auto update turned off (`/etc/lampOS/setup/auto-update-off`, `update.auto`, #8769: after a reset Auto update is on again), the owner's Loudness boost, the speaker unit's drop-in (`/etc/systemd/system/pai-cmedia-speaker.service.d/zzz-loudness-boost.conf`, `speaker_boost`: after a reset the speaker is at the image's or the factory's level again from the next boot), the owner's quiet hours (`/etc/pai/setup/quiet-hours`, `quiet.set`: after a reset they are off again), pai-seen's record of the opt-in said back (`/var/lib/pai-seen`, #6543), pai-npu's models fetched from the Store (`/var/lib/pai-npu`, #7415: a reset wipes the model with the service's state; the eyes' `faces` and `mesh` models, #8964, are kept there too), the person's linked services' tokens (`/var/lib/pai-services`, `pai-services`' store, Queue #4710), the answer on reports (`/etc/pai/setup/reports.json`), setup's Wi-Fi joins counted (`/etc/pai/setup/wifi-setup.json`, #6256 F8) and `pai-cloud`'s later record of it and its queue of reports (in `/var/lib/pai-cloud` too, #1683), the Wi-Fi configuration (`/etc/wpa_supplicant/wpa_supplicant-wlan0.conf`) and
the setup marker. Kept: the
software, its releases, the update key, the touch calibration and other
per-lamp facts (the servos' daily load and temperature peaks in
`/var/lib/pai-body/peaks`, #4501, among them), Phonon's model and voices
(`/var/lib/pai-phonon`: fetched from pinned commits and checked by
sha256, no person data; the chosen voice is in the keys the reset wipes,
#7771), and physical privacy.

Onboarding uses `/var/lib/pai/voice/onboarding/progress.json`; the privacy
checkpoint and transient handoff files share its root-owned 0700 directory.
The room sounds yes (#1722 item 1) is `/var/lib/pai/consent/room-sounds.json`,
0640 root:pai so pai-ears can read it, and the app or an earlier walk can have saved
face expression consent at `/var/lib/pai/consent/face-expressions.json`
beside it, and pai-seen's opt-in (#6543, seen.md) is `seen-activity.json` there
too, with the app's desk noticing mark beside it, `seen-activity-mark.json`
(cloud.md, "Desk noticing from the app"); both reset plans wipe all four files.
The product unit names that canonical file and turns `PAI_ONBOARDING` on.
Both reset plans wipe the entire directory's contents, including pending writes,
temporary files and mailbox descendants, retaining the empty private container.
The installed core skill in `/var/lib/pai/skills/onboarding` is kept, as is
every skill that comes with the lamp. A skill put on from a package, made by
voice or from the Store, is the person's: each folder in `/var/lib/pai/skills`
holding `.package.json` goes, folder and all (`reset::remove_installed_skills`).
The installer's `.install-NAME-PID` and `.removed-NAME-PID` folders go too,
including an install stopped before writing its package mark. Links are not
followed. The reset's `.reset-skill-pending` folder is always finished;
folders with other names and no package mark stay.
The cleanup helper requires an absolute folder path and refuses relative paths
before reading the directory, so selection and no-follow deletion resolve the
same root. The product passes `/var/lib/pai/skills`.
A known older deployment using another progress path requires an explicit
migration; arbitrary legacy environment paths are not imported, and old progress
alone is not proof that the privacy exercise was completed.

## The reset (on for the product)

`crates/setup` builds `pai-setup`. Its first slice is the reset. The safe
shutdown (`pai-setup shutdown`, #3697) reuses its stop and its own unit, and is
shutdown.md.

```sh
pai-setup check --plan PLAN.json
pai-setup resume-reset --plan PLAN.json --enable      # at start, before the lamp
pai-setup watch-reset --plan PLAN.json --bus-root /run/pai-bus --enable
pai-setup forget-agents --dry-run [--root DIR]         # what a reset does to the agents' folders
pai-setup forget-engine-homes --dry-run [--root DIR]   # what a reset does to the other engines' homes
pai-setup forget-logs --dry-run [--root DIR]           # what a reset does to the text logs and the eMMC copy
```

Controls already turns the reset button (chip 0 line 100) held 5 s or more and
then released into one `controls/touch` event, `source: reset`,
`gesture: hold`, intent `factory_reset` (`docs/controls.md`; it needs the
`--touch` path with a `reset` line in the pins file). The product's
`pai-controls.service` serves `--touch`, and its `controls-pins.json` has
`reset` on line 100, active low, pulled up (El on #705, 2026-10-16: before,
a product lamp's reset button did nothing). Install brings both to a lamp
whose pins are still what install wrote; a running `pai-controls` keeps
its old command line until it starts again (a reboot, or `systemctl restart
pai-controls`). A lamp whose pins were changed by hand keeps them, and
without a `reset` line its button stays dead; install's only word for it is
"kept …: this lamp's own" (Nine on #1167). `watch-reset` acts on the
first such event that is valid, comes from an **enabled** Controls (a shadow
Controls never resets a lamp), is on this boot's clock and is less than 500 ms
old. It does not reset in its own process: it is part of `pai.target`, which
the keeper's stop ends, so it hands the reset to a unit of its own with the
plan's `detach` (`systemd-run --no-block --collect --unit=pai-setup-wipe …
pai-setup reset-now`). That unit, in this order:

1. it writes a journal, durably (temporary file, sync, rename, directory sync);
2. it removes the setup marker, so that from here any restart comes back into
   setup, never into the lamp with half its data;
3. it runs the plan's stop command, the keeper's `pai-keeper stop lamp`
   (#767): the voice pauses, `pai.target` stops, the body folds the lamp.
   A plan's `systemctl stop` of a target is run with every part of the
   target named too (its `ConsistsOf`, and theirs for a part that is a
   target; `reset::stop_and_wait`), so it returns only once each part has
   stopped: the target alone returns as soon as its own job is done
   (systemd 252: 0.04 s, a part's write on stop 3.1 s later), and on
   lamp-29e7 on 26 Oct Voice's onboarding, written as it stopped, outlived
   the wipe, so the customer got no first five minutes. Then every part must
   read `inactive` (or `failed`), and the parts read again must be the same.
   A stop of `pai.target` also stops the product's writers of wiped
   paths outside it (`reset::WRITERS`): `pai-setup.service`, which serves
   for 600 s after setup, its recovery, the loaded `pai-setup-change@`,
   `-keys@` and `-wifi@` instances, `pai-skills-manage@` instances,
   `pai-records`, the updater with its apply, the boot's Wi-Fi
   restore, and `pai-peek` (an office lamp's page or the owner's dev
   monitor, #5883), which a reboot kept off by
   its setup condition and which would otherwise keep port 80 from setup's
   page after a start in place (#4574; not started again until the next
   boot), and `pai`'s own systemd manager, `user@<uid>.service`, its uid
   read from `/etc/passwd` at the reset (`reset::agent_manager_unit`; no
   other user's manager is named, and a lamp without `pai` stops none
   and says so): on a product lamp it lingers, and it runs Harness's
   daemon (`harnessd.service`) and the panes it launched, the lamp's own Hermes among them. On lamp-c0a4 on 13 and 14 Nov
   a reset in place left both running: the old daemon kept the last
   owner's connection and computer id, so `harness start` failed until a
   reboot, and the old Hermes kept writing its state (#6343). The manager,
   when it was running, is started again in place, before setup (step 5), so
   the daemon starts fresh on the wiped folders. What starts them
   (`reset::STARTERS`: the helpers' and the skills' sockets, the records' timer, the updater's way back, its timer
   and a worker already running, which can restart the updater for a pending
   self-switch, and the keeper's restart socket) is stopped first, so none
   starts after they are listed, and they
   are read stopped too (reviewer-three, the reviewer-lead and Second on
   #3579). Only units whose LOAD column says `loaded` are named: systemd
   refuses to stop a unit it does not have. Parts that cannot be read, a part not stopped, or one that
   joined during the stop are as a stop that fails;
4. Before the first wipe, both the detached reset and its resume require
   `/opt/lampOS/update/current/lamp-update retire-rename` to exit successfully.
   The setup marker is absent and the reset journal remains present. The
   updater owns the lock and retires the prior owner's retained, withdrawn
   and staged copies and recovery keys, or confirms there was no migration.
   Setup waits for the command. Failure or an unavailable updater leaves the
   journal for retry and blocks enrolment. A rollback to setup without this
   check requires the updater to retire the copies before handing back control.

   It wipes each path in the plan: a file is removed, a directory keeps itself
   (systemd units name some of them and would not start without them) and
   loses everything in it. It walks by handle, one component at a time from
   `/`, following no link anywhere: a part that swaps a directory for a link
   mid-wipe makes the wipe fail instead of reaching outside the plan. A
   wiped `wpa_supplicant-wlan0.conf` goes with the copies Wi-Fi keeps beside
   it (`.conf.lamp-previous`, the old network a change or the boot's
   `pai-setup-wifi-restore` puts back, and setup's `.conf.pai-setup` and
   `.conf.lamp-setup-tmp`), matched by name so plans installed before them
   wipe them too, and `wifi-restore` puts no old network back while a reset
   is journalled (Third on #3579). Every wiped path's staging copy from
   setup (`.lamp-setup-tmp`, left by a write cut mid-way) goes with it.
   Last, each skill in `/var/lib/pai/skills` put on from a package (its
   `.package.json`, which no skill that comes with the lamp has) is removed
   with its folder, and said by count, never by name (a made skill's name
   is the person's words). Each selected folder is renamed to the reserved
   `.reset-skill-pending` and its parent synced before deleting contents.
   Resume always finishes this pending folder first, even after its package
   mark is gone; neither private files nor the person's chosen folder name
   survive a completed reset. The pending folder is removed and its parent
   synced before proceeding. A non-directory at that reserved path refuses
   cleanup and keeps the reset journal. The installer's reserved
   `.install-NAME-PID` and `.removed-NAME-PID` folders are also removed,
   even before they have a package mark, through the same durable rename.
   `NAME` and `PID` follow the installer's bounds (1–64
   lowercase letters, digits or hyphens, and 1–10 digits). A link there is
   passed over, and links inside a removed folder are unlinked, never followed.
   Then Hermes's and OpenClaw's per-person files go, each folder by what it
   keeps (`reset::AGENT_FOLDERS`, #6343): every other name in it is the
   person's and removed, a name the reset does not know among them, so a
   newer Hermes's new store goes too. Said by count. Kept, so neither needs a
   reinstall: in `/var/lib/pai-hermes` (Hermes's `HOME`, where its tools
   write), `.hermes` and, in `.local`, only `bin/hermes` (the one command
   the installer publishes; a script a tool saved in `bin`, or a `uv tool`
   entry point, goes) and `share/uv/python` (the uv-managed
   Python the installer puts there); `.bashrc` and `.profile` are written
   again as exactly the installer's text (`reset::HERMES_SHELL_TEXT`, its
   `.local/bin` `PATH` line), so a person's `export TOKEN=…` a tool added
   there goes; `.cache` and `.npm` are emptied and kept. The rest goes: a
   `pip --user` install (`.local/lib`), a `uv tool` install
   (`.local/share/uv/tools`) and anything else; in
   `HERMES_HOME` (`.hermes`), the checkout `hermes-agent`, `tools` (uv,
   ffmpeg), `installs`, the public model lists' caches
   (`models_dev_cache.json`, `models_dev_cache.etag`,
   `provider_models_cache.json`) and `config.yaml`, cut to lamp-update's
   install-time settings (`hermes_install::CONFIG`) and Harness's own
   hooks, the `hooks:` items that are exactly Harness's: one `command` of
   the form `harness hook ENGINE EVENT` with nothing after it, and only
   `matcher` and `timeout` beside it
   (`reset::cut_hermes_config`): a person's own hooks, `mcp_servers`,
   `skills.external_dirs`, personality and every other key go, and
   pai-tasks merges the lamp's provider back in once pai-cloud's
   forwarder token is there again, with no restart (tasks.md, "Hermes'
   settings on the lamp", #9083); a
   `config.yaml` the cut can't read (not UTF-8, a tab, a document marker, a
   top-level line that is not a key) is removed; the installer's
   folders `cron`, `sessions`, `logs`, `pairing`, `hooks`, `image_cache`,
   `audio_cache`, `memories` and `skills` are emptied and kept (Hermes copies
   its bundled skills back, and writes `SOUL.md` again, at its next start).
   Removed there: `.env` (the keys; pai-tasks writes the forwarder's token
   line again), `state.db*`, `runtime`, `terminal-sessions`, `sandboxes`,
   `spawn-ledger.json`, `backups`, `cache`, `SOUL.md`, the skills snapshot,
   the hooks allow-list, `auth.lock` and anything else. In
   `/var/lib/pai-openclaw`, kept: `node`, `npm` (and an earlier `pkg`),
   `.npm`, `.cache`, the lamp's `gateway-token` and `state`; in its `state`,
   only `openclaw.json`, cut to its `gateway` key, which lamp-update writes
   only at an install (`reset::cut_openclaw_config`): another provider's
   key, a channel's token, a person's skill folders and plugins go, and
   pai-tasks merges the lamp's keys back in at each start; one that is not
   a JSON object is removed. The cut is checked by OpenClaw before it lands
   (#7868), as the install's and pai-tasks' writes are: it goes to a new
   file beside `openclaw.json` with its owner and mode, and lamp-update's
   own check (`openclaw_install::validate_argv`, `config validate --json`
   as `pai`, at most 60 s) runs on it: joined to OpenClaw's gateway
   through its wrapper when `pai-openclaw-gateway.service` has a
   `MainPID` (OpenClaw 2026.11.2 refuses a check from other namespaces
   while its gateway runs, #7268), else inside `openclaw-ns` of its own
   with a stand-in token. The reset stops the gateway first, so it is
   normally the second; either way the check runs before the plan's wipes
   take `/var/lib/pai-cloud` (the forwarder token the wrapper needs),
   and the token is still wiped after it. Only status 0 renames it into place
   (`pai_checked_replace::replace_checked_in`), the folder's lock
   (`pai_checked_replace::lock`, a `flock` on the folder, shared with
   pai-tasks' and lamp-update's writes, docs/tasks.md) held from the read
   to the rename. Not taken (refused, past 60 s, not started, or the lock
   not had within 90 s), the new file is removed and so is
   `openclaw.json`, since a reset fails toward wiping and no person's key
   outlives it. The journal says "pai-setup: reset: ... removed: its cut
   was not taken: <why>" (the check's words, never a value). The reset
   goes on, so the lamp still comes back into setup, and lamp-update's
   next round has the `gateway` block written again (by Harness's
   one-shot, in OpenClaw's window) into a config that has
   none, with OpenClaw installed and no install run (docs/install.md,
   "The `gateway` block, each round", #7868). (lamp-update's own check at an install keeps the old file on a
   refusal: an update has no person's data to wipe.) With no
   `openclaw-ns` there (OpenClaw not installed) the cut is written
   unchecked, said. The lamp's `gateway-token` is kept as it is:
   made once per lamp, it is the lamp's, not the person's. In Codex's and
   Claude Code's folders (`/var/lib/pai-codex`, `/var/lib/pai-claude`,
   a tap's installs, #9646, #9647), kept: `npm` (the program) and `home`;
   in `home`, only Codex's `config.toml` and Claude Code's `.claude.json`,
   each written again as exactly the install's text: a person's sessions,
   history, logins and anything else go; the work root `work` (each
   spoken turn's folder, #9671) is kept, emptied. The Hermes a pin
   change moved aside (`/var/lib/pai-hermes.old`,
   `hermes_install::ASIDE`), with the old Hermes's sessions, memories and
   keys, is removed whole, and so is the Hermes a pin bump cut off before
   its rename left staged (`/var/lib/pai-hermes.new`,
   `hermes_install::STAGE`, with the person's state carried into it,
   #9305). Reset also removes `/var/lib/pai-openclaw.old` because an install
   can move an entire previous home there, including sessions and credentials.
   It removes OpenClaw's staged trees beside its
   home, each only when there (#7771): the next install's
   `/var/lib/pai-openclaw.next`, an interrupted switch's
   `/var/lib/pai-openclaw.interrupted` and its receipt
   `/var/lib/pai-openclaw.interrupted-id` (`reset::OPENCLAW_NEXT`,
   `OPENCLAW_INTERRUPTED`, `OPENCLAW_INTERRUPTED_ID`, lamp-update's
   `openclaw_install/staged.rs` names): a staged tree is a whole OpenClaw
   home, the person's agent state in it. The dry run lists each as
   `remove`. Removed: the
   gateway's log, OpenClaw's database, `agents`, `workspace`, `media`, `tmp`,
   `plugin-skills`, `openclaw.json.last-good` and anything else. A missing
   folder removes nothing, and no link is followed. OpenClaw's gateway
   (`pai-openclaw-gateway.service`, outside `pai.target`) is among the
   writers stopped before the wipe, and `resume-reset` stops it too before
   it finishes an interrupted reset, since it starts at boot under
   `multi-user.target`, not ordered against setup; the next boot or the
   updater's next round starts it again. `resume-reset` stops `pai`'s
   manager too (a boot starts it, lingering, with Harness's daemon signed
   in as the last owner), and starts it again, when it was running, once
   the wipe is done; a start that fails is said and setup
   goes on. `pai-setup forget-agents
   --dry-run [--root DIR]` lists what this step would do under DIR (`/` by
   default) and changes nothing: one line an entry, `keep PATH`, `remove
   PATH`, `empty PATH`, or `cut PATH (keys: kept …; dropped …)` for a kept
   settings file, key names only, never values. It is the reset's own walk
   (`reset::plan_agents`), only not acted on, so the list cannot drift from
   the reset. Right after it (#7771), every other engine's home in
   `/var/lib/pai-agents` (`reset::forget_engine_homes`): each home, the
   engine's whole `HOME` (Claude Code's, Codex's, OpenCode's: transcripts,
   history, memory files, sign-ins), is emptied and kept with its owner and
   mode, as the namespace and the next round expect it; anything else
   there, a link among them, is removed, never followed; the folder itself
   stays. Then the logs (`reset::forget_logs`, the first builder's four
   conditions on #7771): orangepi-ramlog keeps `/var/log` in a RAM disk and
   its copy on the eMMC in `/var/log.hdd`, and writes each into the other
   (install.md), so in both, the RAM disk first, `syslog`, `user.log`, `kern.log` and `auth.log`
   are truncated in place, never removed, so rsyslog, which holds them open,
   goes on writing to them, and their rotated copies (`syslog.1`,
   `syslog.2.gz`, …) are removed; each folder of `/var/log.hdd/journal` (the
   archived journals, one folder a machine id) is emptied and kept. The
   RAM disk first covers one direction only: a sync of the RAM disk into
   the copy between the two brings no old RAM line into the copy. The other
   is not covered (Reviewer-four's P3 on #8671): `pai-ramlog-postrotate`,
   run after logrotate, writes each copy file back over its RAM twin, so a
   run that falls after the RAM disk is emptied and before the copy is can
   put the copy's old lines back in the RAM disk; nothing holds it off. Files
   only: neither journald nor rsyslog is restarted (a journald restart
   broke every service's log pipe on a lamp on 15 Oct), and the live
   journal is left to the start in place's `journalctl --rotate` and
   `--vacuum-time=1s`. `pai-setup forget-engine-homes --dry-run [--root
   DIR]` and `pai-setup forget-logs --dry-run [--root DIR]` list what each
   step would do, one line an entry (`empty PATH`, `remove PATH`, and for a
   log `truncate PATH`), paths only, never what a home or a log holds, and
   change nothing; without `--dry-run` each is refused. A failure is
   handled as each step's data asks (#8671). The engines' homes hold the
   person's memory, so, as with `forget_agents`, an error there (`EROFS`,
   or `EPERM` on a stray entry) ends the reset at that point, before the
   plan's wipes: it is returned, the lamp reboots into setup with the
   journal kept, and `resume-reset` runs the steps again from the start.
   The logs step is best effort: a log, or a log folder, that can't be
   read, truncated or removed (`EACCES`, `EPERM`, `EROFS`) is said with its
   path and error (`reset: a log could not be emptied: PATH: ERROR`),
   counted and passed over. So is a live log whose opened file is not a
   regular file, or whose inode has another name (a hard link, which may be
   outside the reset's root): it is refused, never truncated (`ERROR` is
   `not a regular file, refused` or `N links to its inode, refused`,
   Reviewer-four's P2 on #8671; the dry run still lists it as `truncate`).
   Either way the reset goes on, so a stray log never leaves the person's data half wiped. In the tests that run the reset
   through the program, `PAI_SETUP_RESET_ROOT` (`reset::ROOT_ENV`) is
   where every code step that removes files finds `/` (Hermes's and
   OpenClaw's folders with OpenClaw's staged trees, the engines' homes, the
   logs, the Store apps, the skills put on from a package and `/run`'s
   folders; Reviewer-four's P2 on #8671), so no test reaches the host's own
   files; it is never set on a lamp;
5. it removes the journal, syncs, and **starts setup again in place, with no
   reboot** (#4500), on a product lamp: one whose stop is `systemctl stop
   pai.target` and which has `pai-setup.service`. It runs `systemctl
   start` on what it stopped that a boot starts outside the target and was
   running (`reset::STARTERS`, but not the updater's way back, whose timer
   starts it, and `lamp-update.service`), `pai`'s manager when it was
   running (`reset::agent_manager_unit`), and `pai-setup.service`
   (`reset::stop_and_wait_keeping`). First it empties what a reboot
   emptied by being memory, `reset::VOLATILE`: every folder a part keeps in
   `/run` past its stop, the tmpfiles' `/run/lampos-bus` reached through `/run/pai-bus` (the bus's latest
   messages, which can say a person's name or words),
   `/run/pai-apps` (the apps' socket folder), `/run/pai-photos`,
   `/run/pai-attachments` (a photo or a text from the app for the voice,
   cloud.md), `/run/pai-eyes-kept` (the eyes' sitting kept
   across a restart, eyes.md) and `/run/pai-eyes-image`
   (`camera/image`'s newest frame, a picture of the room, eyes.md), and the voice's, the records',
   pai-seen's, pai-controls' and the eyes' own folders
   (`RuntimeDirectoryPreserve=yes`: the thread's set-aside words, the room,
   the eyes' visits file, the touch strip's device claim, and the eyes'
   frames, full look, known name and sockets; `/run/pai-eyes` is made at
   boot too and kept across the eyes' stop so pai-seen's and pai-npu's
   hides hold, eyes.md, "The runtime folder", #10243).
   Every other part's `RuntimeDirectory=` goes as its unit stops. If they
   can't be emptied it reboots instead. Then, best effort, it forgets what
   else a reboot dropped from memory (`reset::FORGET`): `wpa_cli -i wlan0
   disconnect` and `remove_network all`, so the lamp is off the old owner's
   network before setup's hotspot takes the radio; and `journalctl
   --rotate` then `--vacuum-time=1s`, since the product's journal is a RAM
   disk that names the networks joined. Each is killed after 10 s
   (`QUERY_TIMEOUT`, as setup's other calls of them), so a stuck journald
   never holds the start back. A lamp without those tools still starts.
   Any that failed are named in one line after the vacuum, `reset: not
   forgotten, going on: …`, so the vacuum doesn't take it; the start's own
   line, `reset: started in place, no reboot: …`, comes next. **Not emptied:** `/tmp`, which a reboot emptied too.
   The product's lampOS parts write none of the person's words there, but
   `pai-tasks` runs agents' tools, so its unit's `PrivateTmp=` is the
   tasks owner's to settle (#4513). With the marker gone, setup serves:
   its start brings up the hotspot from the station live, as Wi-Fi's
   recovery does. Every part of `pai.target` still waits for the marker,
   and `pai-setup-done.path` starts the target once setup writes it
   again, so the lamp comes up as on a first boot. **Why:** the Orange Pi 4
   Pro's A733 hung in its boot firmware on a warm reset one time in three
   (lamp-cb94, 30 Oct, stable 8670), and a pinhole reset that rebooted left
   a lamp dark, with no ring and no hotspot, that looked dead. A keeper's
   plan, or a lamp without setup's unit, reboots as before. If the wipe
   fails, or the start in place fails, it reboots, and if the reboot
   command fails it forces one: a lamp left dark with no marker would wait
   for a hand. What a person is told after a reset, for the user guide:
   "After a factory reset, if the lamp's Wi-Fi doesn't appear within a
   minute, unplug it and plug it back in."

Read-only reset queries retain at most 64 KiB of stdout and have five seconds
per query, matching the updater's setup-unit query allowance. A timeout,
oversized output or unsuccessful command follows the existing failed-stop
path: keep the journal and personal data, and reboot into setup. The query
runner has null stdin and keeps stderr out of the reset response. It owns
its child process group and cleans it on errors, including a descendant
holding stdout after the leader exits. An unsuccessful exit also stops
descendants that closed output, before the leader is reaped. It does not
claim to stop descendants that detach or close stdout before successful
completion. Stop commands keep
their existing allowances: this query deadline does not shorten Body folding
or Wi-Fi rollback, and is not an overall reset or hard kernel-I/O deadline.

With the keeper's `--setup-marker` (the fifth builder's, agreed on #702), a
lamp with no marker starts only `pai-setup.service`. So if the stop fails,
`pai-setup` reboots at once without wiping; if the power goes during the
wipe, the lamp also comes back with no marker and a journal. Either way
`resume-reset`, the first thing `pai-setup.service` runs, finishes the wipe
with nothing of the lamp running, without a second reboot; only OpenClaw's
gateway, which starts at boot outside the lamp's target, is stopped first. A power cut between
the journal and the marker's removal leaves both, so the lamp starts; then
`watch-reset` finds the journal at its start and carries on with the reset. A plan is refused unless every path is absolute and
plain (no `.` or `..`, read from the text itself), at least two levels below a
top directory, and outside the software (`/opt/pai`), the update trust
(`/etc/lampOS/update`) and the system (`/usr`, `/boot`, `/home`, …); the
journal must not be inside a wiped path. With `--enable`, `watch-reset`
refuses a plan without `detach` at its start: its unit is read-only but the
bus (#3710), so a reset run inside it would wipe nothing; every shipped plan
hands the reset to `systemd-run`. Without `--enable`, `watch-reset`
only logs a valid reset and `resume-reset` only says whether one is unfinished.
`crates/setup/fixtures/reset-plan-example.json` is the plan for lamp-4ace's
paths; the name and Wi-Fi entries are where setup writes them, and the voice's
key is not in it.

The product plan is 65 paths, inside its bound: `reset::MOST_WIPES`, the
most `check` takes (96 since pai-peek's kept turns, #9211, made it 65).

While the reset button is held, the voice's ring worker shows the hold
counting (#5929, ring-choreography.md, "The reset's red"): nothing under 2 s,
a soft red blinking from 2 s, steady red from 5 s. Let go before 5 s, the red
goes and nothing is said or wiped. With `PAI_RESET_OPENS_SETUP=on` (on in the
product) a release from 1 s to under 4 s opens setup's hotspot instead and
says `pai_msgs::SETUP_OPENED`, nothing wiped ("Setting the Wi-Fi again: the
pinhole's short press", below); the ring shows setup's white from 1 s to 4 s
and the red only from 4 s, and a release from 4 s to under 5 s does nothing.
Let go after, `reset-now` first says
`pai_msgs::RESET_STARTING`, "Factory reset starting.", in the owner's
language from the voice's speech cache (so with no network too), through the
say service as the shutdown's last words (`reset::said_then_reset`,
`shutdown::say_through`), waited for at most `reset::SAY_WITHIN` (6 s); only
then the journal, the marker, the stop and the wipe. A line not said (no
voice, the privacy switch, a pause, not in time) is journalled and the reset
goes on; a reset carried on from its journal says nothing. Then the lamp
folds and goes dark, and the hotspot comes back with the setup light (below). Where `resume-reset` and
`watch-reset` run in the boot order, and with what rights, waits on the
keeper's owner (the fifth builder, asked on #702).

`serve.json` is read one version ahead (#1680, `docs/updates.md`): a field
this build doesn't know is dropped and named in the journal. The reset plan
follows the rule agreed on #2060, so a reset is all or nothing:

- **Anything to wipe is a plain absolute path's text in `wipe`**, which every
  build wipes. A newer plan's extra path is wiped here too, and is still
  checked against what is never wiped (`PROTECTED`).
- **Keeping something back goes only in `keep_back: [...]`.** This build
  knows no `keep_back` entry yet, so each one is dropped with a journal line
  and what it would keep is wiped: the privacy-safe side, a pairing lost at
  worst. A `keep_back` that isn't a list is refused as a bad value.
- **A `wipe` entry that isn't a path's text, or any other field this build
  doesn't know, refuses the reset** (`reset::Refused::Ahead`): nothing is
  journalled, the marker stays and nothing is wiped. `reset-now`,
  `resume-reset` and `check` exit 2 with the reason in the journal.
  `watch-reset` keeps watching instead: each 5 s hold is logged as refused and
  the person is told "Nothing was wiped. Update me, then reset again." through
  the voice's say service (skill `reset`, `docs/speaking-first.md`). That is
  the reset's only line to the person: words for the voice's model, so said
  only while the lamp has a network and `PAI_SAY=on`, with no recording.
- A bad known value, an empty `wipe`, or JSON that doesn't read is still
  refused (`reset::Refused::Bad`), as before.

Host tests (`crates/setup/tests/it/reset.rs`): the order of the steps, a failed
stop wiping nothing, a wipe that fails halfway keeping the journal and marker
until `resume-reset` finishes, a start with no journal touching nothing,
refused plans, every reason an event is not a reset, the watcher on a real bus
acting once and only logging with the switch off, the watcher of a refused
plan telling each hold and wiping nothing, a plan one version ahead (an
unknown `wipe` kind or field refused with nothing touched, an extra path
wiped, an unknown `keep_back` entry dropped and wiped), the command line, and the
example plan covering every store of the person's listed above.

## Joining the home's Wi-Fi (served by the setup server, on for the product)

`pai_setup::wifi` is V1's join (`system/network/service.go`, `SetupNetwork`;
`setup_failure.go`) in Rust, with V1's numbers: up to 60 s for the named
network **and** the Internet (ping `223.5.5.5`, else `8.8.8.8`, each for at most
2 s, else, as V1's `tlsReach`, a TLS handshake with the backend the setup request
names in `llm_base_url`, or `campaign-api.autonomous.ai:443` when it names none;
never Google's Gemini, which is blocked in China, #6256), checked every second; on every third
check, two keys rejected by the router end it early as `wrong_password`. A
failure is named as V1 names it (`wrong_password`, `association_rejected`,
`ssid_not_found`, `no_dhcp`, `no_internet`, `ssid_too_long`,
`wifi_connect_error`, `unknown`), from
wpa_supplicant's journal since the join began and `wpa_cli status`, with key
evidence first. The radio is switched by the image's own `device-sta-mode` and
`device-ap-mode`.

Three changes from V1. The network's name and password are written to
`wpa_supplicant-wlan0.conf` by this code (private, synced, renamed into place),
not passed to `connect-wifi` on a command line; a name or password holding a
line break, a password outside 8–63 printable ASCII characters, or a name over
32 bytes is refused before anything is written (V1 would have written a line
break into the file). The name is written in hex and the password raw between
quotes: wpa_supplicant takes everything between the first and last quote as it
is, so V1's `\"` and `\\` escapes made a name or password holding `"` or `\`
never match. A password holding `"` is written as its 64-hex PSK instead
(`wifi::psk`, as `wpa_passphrase` derives it): wpa_supplicant 2.10 ends a line
at a `#` after a closing quote, so `pa"ss#word` would be cut (#2617's P3 7).
And a failed join puts the previous file back before the hotspot
returns, so nothing of it is kept. `wpa_cli status` prints the joined network's
name with C escapes ("Nhà Lan" as `Nh\xc3\xa0 Lan`); it is decoded before it is
compared with the name asked for. V1's eight failure cases, from its
own captured wpa_supplicant lines, are tests here (`crates/setup/tests/it/wifi.rs`),
with the join's timing against a fake lamp. One rejected key is not the early
stop, since a router can refuse a right password's first handshake: the join
keeps waiting, a join at 20 s is kept, and one that never joins gets the whole
minute, then `wrong_password` (#4348).

**The TLS reach.** A TCP connection alone is not the Internet: anything that
accepts and stays silent, or answers in plain text, would pass. So, as V1, the
handshake must complete, and the name's lookup, the connection and the
handshake together take at most 5 s (V1's `cloudProbeTimeout` was 3 s; 5 s
lets a slow first lookup or a server about 450 ms away pass, #6256). A good
network still passes on the first ping; a dead one spends at most 2 + 2 + 5 s a
check, so the wrong-key stop on a dead network comes at about 30 s, not 20 s.
The check that passed and its time are one journal line (`the internet
answered: ping 223.5.5.5 in 48 ms`). The lookup
runs on a thread of its own, since the system's has no time limit and cannot
be stopped; one that has not come back is waited on by the next check, never
started twice, and the whole service shares that one (`LookupSlot::process`),
so a lookup that outlived a failed attempt is the next attempt's (#845). As in
V1, the certificate is not checked: the probe sends nothing, and right after
the join the lamp's clock can make every certificate look not yet valid. The
handshake's own signature is still checked, as V1's Go does. Tests: a
listener that never speaks TLS and one that answers in plain text are not the
Internet, a real handshake on this machine is, a lookup that never answers
holds no check past its time, and three attempts in a row start one lookup.

## The setup server (on for the product)

Its `GET /api/device/setup/status` answers V1's fields, plus one of its own: `"generation": "lamp-v2"`. The backend keeps one device type, `lamp`, for both generations, so the Autonomous app sets both up as one Lamp product and learns which Lamp it set up from this field; `pai-cloud` says the same on every MQTT reply (#1396, decided 19 Oct, replacing the two products decided on 17 Oct).

It also says `"share_reports"`, read only: whether health and crash reports are on as the last setup left them (#1683), so the app can show it after a reconnect: the answer it kept, or, with none given or one that could not be written, the record already there, no record being on (`serve::kept_share_reports`). Before a setup has run it says false, except in a recovery, where it is the kept answer. The app changes it later through `pai-cloud` (`reports.set`, `cloud.md`), never here.

And `"takes_own_keys"`, always said: true only when this setup takes a person's own keys (`PAI_OWN_KEYS=on`, `own-keys.md`; never while recovering), so the app asks its own-keys question only on a lamp that will use the answer. An older lamp has no such field, which the app reads as false (#2094).

```sh
pai-setup serve --config SERVE.json --plan PLAN.json --enable
```

Without `--enable` it only reads its config, says `{"enabled": false,
"reason": "--enable was not set"}` and exits. The product's
`pai-setup.service` passes it (`deploy/product/pai-setup.service`), so on a
product lamp the server, and the Wi-Fi join it serves, are on.

The keeper starts it, as `pai-setup.service`, only when the setup marker is
missing (#702). In order, it finishes an interrupted reset, refuses to run on
a lamp that is already set up, raises the hotspot with the image's
`device-ap-mode` (as V1's `os-server` does at a first boot), runs the
configuration's `free_port` and `web_start` commands, reads the lamp's name,
and answers V1's setup API with V1's shapes and wrapper
(`{"status","data","message"}`). The name is read only after the hotspot: on a
fresh image `device-ap-mode` is what renames the host `lamp-xxxx`, and a name
read before it would send the page to the wrong `.local` address.
`device-ap-mode` is given 4 minutes (`wifi::HOTSPOT_TIMEOUT`) before it is
killed with its children: it restarts hostapd up to twice, each up to systemd's
90 s, so the radio's 45 s would cut a slow hostapd and leave no hotspot
(#2617's P3 6). `device-sta-mode` keeps 45 s (`RADIO_TIMEOUT`): it starts no
hostapd, sleeps about 7 s of its own, and the Wi-Fi change's bounds are built
on it. The routes:

| Route | What it does |
|---|---|
| `GET /api/device/setup/status` | V1's `phase` (`idle`/`connecting`/`connected`/`failed`), `lan_ip`, `error`, `mac` (the kernel's host name, `lamp-xxxx`, which avahi announces), `run`, `set_up_completed`, `runtime_phase`; V2's own `generation`, `share_reports`, `takes_own_keys` and, when keys were given, `own_keys`. |
| `GET /api/network` | `iw dev wlan0 scan`, parsed as V1 does, in V1's `domain.Network` fields. |
| `POST /api/device/setup` | V1's `SetupRequest`; its other fields are accepted and ignored. Checked before anything is touched: the network's name and password as for the join; `llm_api_key`, the user's voice key (at most 512 printable characters; none keeps the key already there, as on a lamp that ran V1, but a lamp missing either key file is refused with "the lamp needs its voice key", since it would have Wi-Fi and no voice); V2's own `name` (up to 64 characters) and `timezone` (an IANA name whose file, links followed, is a `TZif` zone file inside the zone data; one the lamp lacks is skipped, not a reason to refuse setup); the optional `language` (#4473: exactly `en`, `vi`, `ja`, `zh` or `ko`, trimmed, as `language.set` checks it; absent writes nothing, which is English, and any other value is skipped with a journal line, not a reason to refuse setup, as an unknown zone). Replies at once, then, 2 s later as in V1, joins; one run at a time; refused once the lamp is set up. |

While joining it reads the station address every second and publishes it as
`lan_ip`, V1's fix for the page that lost the lamp, and once more when the join
is done. That watcher ends the moment the join does, so the save and "set up"
never wait out its second. A new run clears the last run's address at once, so V1's page cannot
follow an old one. Once joined, it saves the name, the time zone
(`/etc/localtime` linked to the zone, `/etc/timezone` naming it, as V1's
`timezone.go`, and `/etc/pai/zone.env` for schedule and skills, #820), the owner's language when the request named one (`/etc/pai/setup/language`, 644, #4473) and then the user's key (to the voice's credential and the
Policy's `jev.key`, both written before either is renamed into place, never
logged, never in a reply), each private and synced, and only then the
marker; the keeper starts the lamp. If anything cannot be saved, there is no
marker, the previous Wi-Fi file goes back, and the hotspot comes back; what
was saved before the failure stays, and the next run writes it again. The
key is saved last, so a name or zone that fails leaves the old key as it
was. A temporary file a crash left behind is removed at the next start.
One network scan runs at a time, and its list answers for 5 s. The radio may
refuse to scan while it is the hotspot (V1 lists networks in station mode
only; lamp-06c1's phone said "Could not look for networks" until it asked a
few times), so setup looks once before it raises the hotspot (at most 4 s,
its count and time in the log, so a stuck `iw` never holds the hotspot back),
scans up to three times in the hotspot's first 10 s before anyone asks, and
answers a refused scan, or one that comes back empty as some radios' does as
the hotspot, with the last list a scan gave (`http::list_networks`); only
with no list seen at all is a refusal the page's error. Every scan is killed
after 10 s, so none holds the one-at-a-time scan for long. After setup it goes on
answering for 10 minutes, so the page can follow the lamp onto the home network
and see it done.

**V1's page, through V1's nginx** (the first builder's answer to question 3,
read on lamp-4ace: nginx 1.22.1 installed but stopped; V1's built page still in
`/usr/share/nginx/html/setup`). `crates/setup/fixtures/serve-behind-v1-nginx.json`
answers on `127.0.0.1:5000`, where `os-server` did, starts nginx once the
hotspot is up and stops it when serving ends, 10 minutes after setup is done
(the unit's `ExecStopPost` stops it however serving ends). `crates/setup/fixtures/nginx-setup.conf` is V1's site with what
a V2 lamp has not removed (`hal`, `openclaw`, and V1's shell, exec, openapi,
buddy and harness routes): V1's page and cache rules, `/api/` to `pai-setup`,
and the 204 sign-in answers. It keeps no access log, since the account page's
link carries the user's key in its URL and no reset wipes nginx's log. A home
lamp's image (#811) must carry nginx, that
config as its default site, and V1's page bundle.

After the join, `runtime_phase` stays `preparing`. V1's page then keeps its
"Preparing your robot's voice…" screen; at `ready` it would reload into its own
settings, which need V1's server. The lamp's greeting, as in V1, is how the
person learns it is done. V1's page takes the key from the account page's URL
(`?llm_api_key=…&device_id=…`) or, with `?debug=true`, in its AI step.
`serve-own-page.json` answers on port 80 with
`page: true`: this crate's own page (`src/page.html`, one step: network,
password, the voice's key unless the account page passed one, the person's
name; the time zone comes from the phone), and 204 to the phones' sign-in
checks, as V1's nginx does. `device-ap-mode` restarts nginx whether or not it
is used, and nginx would hold port 80, so this configuration's `free_port`
(`systemctl stop nginx`) runs after the hotspot is up and before answering; on
a lamp without nginx it fails, is logged, and setup goes on. A hotspot raised
again after a failed join restarts nginx once more, which then finds port 80
taken by `pai-setup` (read from the script, not run on a lamp). Its progress
screen keeps V1's timings: status every 600 ms, the hotspot lost after 5 s of
silence, then the new address first and `<name>.local` every 2 s, and a
failure shown at 80 s. Each fetch
gives up after 2 s, so a request to a hotspot that has just gone cannot hold
those checks back.

Host tests (`crates/setup/tests/it/serve.rs`): every refused request, a run that
joins and saves in order with the address published while joining, a wrong
password that saves nothing, a save that fails and leaves no marker, the
private files and the zone link, V1's routes and shapes, one run at a time, no
second setup, the page and the 204s only with `page`, the scan with iw's
escapes, the name read after a hotspot that renames the lamp, and the start's
order with both configurations: own page, hotspot then nginx stopped (a failed
stop only logged); behind V1's nginx, hotspot then nginx started, never
stopped. No phone, router or radio was used.

V1's page also asks `/api/network/check-internet`, `/api/network/current`,
`/api/system/info`, `/api/device/config` and the voice lists. `pai-setup` does
not answer them (404); V1's page has a fallback for each failure (read in its
source: not online, no current network, no capabilities so no voice or face
step, an empty form), so its one Wi-Fi step still works. A lamp run must
confirm it.

## A robot already online (#11086, #10751)

A robot brought up beside other software, such as an Intern on its office
Wi-Fi or a Reachy Mini on its own network, is already online. The page's
hotspot and join would cut it off. `pai-setup online --config FILE
--enable` is that robot's setup, run as root by an organiser over SSH. It
reads one request line on standard input: the page's request without
`ssid` or `password`. A request that names either is refused. Every other
field is checked as the page checks it (`serve::check_online`), so a blank
`llm_api_key` keeps the key install carried over from V1, but only when
both the voice's credential and the Policy's key are there.

It joins nothing: no hotspot, no scan, no Wi-Fi file and no clock service.
It asks once for a TLS handshake with the voice's service (the request's
`llm_base_url`, or the product's relay), and refuses an offline robot
before writing anything. A robot that already has the marker is refused;
its settings change through `change`, `wifi` and `keys`. It then saves as a
first setup does (`serve::save_settings`): the name if given, the zone,
the language, the backend's link, the reports answer, the key and own
keys, then the marker. It skips the first volume, the first update and
starting the parts (`serve::Online`). A robot whose devices another program
holds starts its parts itself, and the owner chooses when it updates. The
marker still starts whatever `pai-setup-done.path` starts. It replies with
one line, `{"ok": true, "own_keys": {...}}` or `{"ok": false, "error":
"..."}`, and never prints a key. Give a key on standard input, never as
an argument:

`--config` names setup's settings, which `online` reads only for their
paths: the marker, the keys, the name and the zone files. An install with
`--setup off`, the usual one beside other software, writes no
`/etc/pai/setup/serve.json`. Pass the trusted checkout's
`os/crates/setup/fixtures/serve-own-page.json` instead. `online` never
reads its `listen`, `page` or `free_port`, so no hotspot or page starts.
Do not run `install --setup on` or `pai-setup serve` to get the file:
both would bring up the hotspot.

```sh
echo '{"timezone": "Asia/Ho_Chi_Minh"}' |
  sudo /opt/pai/setup/current/pai-setup online \
    --config os/crates/setup/fixtures/serve-own-page.json --enable
```

Host tests (`crates/setup/tests/it/serve.rs`, `an_online_*`): a blank key
kept with both key files, the zone and marker written through the real
files, nothing started, the reach asked at the request's service, and each
refusal before any save. No robot was used.

## The setup light (on for the product)

From the reset to the lamp's first words the voice is not running, so
without this the lamp is dark and silent, and a person would think it broke
(the first builder, #806, 17 Oct 14:44). With `"light": true` in setup's
settings, `pai-setup serve` draws a light on the ring itself, with no voice
and no Controls. The product's `serve-own-page.json` has it on; left out, it
is off (`serve-behind-v1-nginx.json`).

| Setup's phase | The ring |
|---|---|
| `idle`: the hotspot is up, waiting for the person | soft white (24, 20, 14 of 255), breathing once every 6 s |
| `connecting`: joining the home's Wi-Fi and saving | soft blue (4, 12, 24), breathing once every 3 s, busy but not hurried |
| `failed`: the join failed, the hotspot is back | amber (24, 8, 0), breathing once every 6 s, until the next try |
| `connected`: set up | dark, and the ring is the lamp's |

The whole ring is one colour. A breath goes from 35 hundredths of the colour
to all of it and back, never dark, so it reads as on; no channel is ever over
24, the night's light cap and under the product voice's day ring ceiling
(`--ring-channel-ceiling 30`, #8832), so setup is no brighter than the lamp
after it. It fades in over 1.5 s, one look
turns into the next over 0.8 s, and the breath runs on through a change, so
nothing jumps or blinks: a calm thing breathing, quicker while it works.

It starts once `serve` knows the lamp is not set up, before the network look
and the hotspot, so the light comes up about as soon as the service does.
It follows the status the page reads, one frame every 50 ms, so it begins to
change within 50 ms of the phase. Setup turns `connecting` the moment it
accepts Setup, so blue begins within 50 ms of the press; the join itself
starts 2 s later, as in V1. Just before the marker is written, the light
fades out over 0.6 s, sends black and closes the ring device (waiting at
most 2 s, and saying so if that was not enough): the marker starts the lamp,
and the voice's ring worker must find the device free, or the voice runs
with no ring. From then on the ring is opened only while a look is wanted,
so a retry that comes due during the fade out never takes the device after
the marker. If saving then fails, the hotspot comes back and so does the
ring, amber, and the next press shows blue at once. When serving ends,
after setup or on a stop (`systemctl stop`, a shutdown: SIGTERM ends serving
the same way), the light ends with black. The stop is listened for before
the light starts: one during the first network look ends setup before the
hotspot, and one while the hotspot comes up ends serving as soon as it has
begun, so a stop in the first seconds also ends in black (the reviewer on
#1325). systemd's stop reaches the whole unit, so it also ends the hotspot
script; setup then says it was asked to stop, with the script's error,
and exits cleanly, and the unit does not read failed (the reviewer on
#1336 and #1341). That choice is `serve::start_unless_stopped`, tested in
`tests/it/serve.rs` (Fourth on #1341).

It is painted by `pai_setup::light` from a thread of `pai-setup`, through
`pai_ring::setup::SetupRing`, a writer like the asleep face's that needs no
permit: it can show only the setup colours over the whole ring, no brighter
than 24, and black. A ring that cannot be opened or written is said once in
the journal and tried again every 5 s; setup goes on either way. Only a
process killed outright (SIGKILL, a crash) cannot send black: its last frame
stays until something writes the ring again (after a crash, `pai-setup`
itself, 20 s later).

Host tests: `crates/ring/src/setup.rs` (one colour over the ring, never over
24, black first and last); `crates/setup/src/light.rs` (each phase's look,
the fade in, a breath that never goes dark, the change, the fade out, joining
breathing twice as fast); `crates/setup/tests/it/light.rs`, the painter's
thread on a fake ring: white, blue, then black and the ring closed before the
marker; amber again after a save that failed; nothing drawn after the marker
of a run that finished; black at stop; a ring that cannot be opened said once
and letting go waiting for nothing; a ring that failed and is free again
during the fade out not opened after the marker (the reviewer's probe on
#1325; it fails without the fix); the press after a failed save blue at once,
never dark; and with the switch off no ring opened. Not shown on a lamp: the colours, the
brightness in a room and the timing on the ring itself are a lamp check.

The stop-order fixture uses the same frame-stepped `Fast` clock as the
adjacent fade tests. It still waits for white, stops the painter, then
checks that its last frame is black and the ring is closed. The product's
fade durations and the real two-second stop deadline are unchanged.

## A person's own keys (#2094, built, off unless set)

With `PAI_OWN_KEYS=on`, the setup request may carry a person's own
DeepSeek endpoint and key and Deepgram key (`deepseek_api_key`,
`deepseek_base_url`, `deepgram_api_key`). Each is checked once against its
service after the join and before the marker, and kept only if it works, in
`/etc/pai/voice/own/` (root's, 0700, each key 0600), which the reset
wipes. None fails setup: the status's `own_keys` gives each answer. After
setup the app changes them through root's keys helper,
`pai-setup keys` on `pai-setup-keys.socket`. All of it is in
[own-keys.md](own-keys.md).

## A new lamp's first volume (#5551, on for the product)

The speaker's volume is the softvol control "Speaker" on the HDMI card
(`allwinnerhdmi`, `device_speaker` in `/etc/asound.conf`, -30 to 0 dB over
0 to 100), the one `pai-actions` changes for "louder", "quieter" and the
app's slider. Read from the code on 6 Nov, before this switch:

- Nothing in lampOS sets or stores it. alsa-lib makes the control at the
  first open of `device_speaker` (`pai-cmedia-speaker.service`'s `aplay`)
  at its loudest, 100 %, and `pai-actions` keeps no level of its own
  (`crates/actions/src/sound.rs`). The only level kept across a boot is
  the image's ALSA state: `alsa-utils`' own `alsa-restore.service` stores
  every control at a clean shutdown and restores it at boot. So a level
  survives a clean reboot, and a power cut brings back the level of the
  last clean shutdown (or of a hand-run `alsactl store`), or 100 % if
  none was stored. That service comes from the Debian package, not from
  this repository, and is not shown on a lamp here.
- The reset touches neither the control nor `/var/lib/alsa/asound.state`
  (`crates/setup/fixtures/reset-plan-product.json`): a reset in place
  keeps the level as it was, and one that reboots brings it back from the
  store, so the next owner hears the last owner's level.
- `factory-run.sh`'s 75 % is the C-Media hardware "Speaker"
  (`pai-cmedia-speaker.service`'s drop-in), a different control,
  re-pinned at every boot.

A setup run that has
joined the Wi-Fi and saved the settings sets that control to 70 % (about
9 dB below full) and stores that card alone (`alsactl store allwinnerhdmi`,
so a power cut before the first clean shutdown keeps it), just before the
marker (`serve::Save::first_volume`, `crates/setup/src/first_volume.rs`).
The marker is what starts the voice, so its first line is already at 70 %,
and the volume waits on nothing slow on the voice's side. Setup runs only
on a lamp with no marker, a new one or one just reset, so this is once per
setup. A V1 lamp moved to lampOS gets its marker from `pai-keeper
prepare` (`crates/keeper/src/profile.rs`; it is already on its home's
Wi-Fi), so it starts the lamp, not setup, and its level is not touched at
the move. It starts at 70 % only once it is put back into setup. A level
the person chooses afterwards, by voice, a button or the app, is never
changed by an update or anything else, and needs no mark of its own.
Recovery's network-only run (`NetworkOnly`) never sets it. Both
commands are bounded (0.8 s and 2 s) and best effort: a control that is
not there yet or a tool that fails is a line in setup's log, never a failed
setup. The C-Media hardware level and `--volume-ceiling` are unchanged.

Not shown on a lamp: the hello at 70 % after a reset and setup, and the
person's level after a reboot and after a power cut.

## The first update after setup (#6284, on for the product)

With `PAI_FIRST_UPDATE=on` in `pai-setup`'s unit, setup writes
`/var/lib/pai-setup/first-update` (`pai_msgs::FIRST_UPDATE_FILE`, 0644,
`{"at_unix_ms": <ms>, "boot": {"id", "ms"}}`) just before its marker, after the first volume
(`crates/setup/src/first_update.rs`). The marker starts the lamp as before;
the file asks for one thing more: the lamp's first update, before the setup
walk begins.

- lamp-update, with the same switch, starts a round at once while the file
  is there and removes it when that round ends, whatever its outcome
  ([updates.md](updates.md), "The first update after setup").
- The voice, with the same switch, holds the walk's beginning while it is
  there, and says one line in the owner's language once a build with changes
  is being fetched ([onboarding.md](onboarding.md), "Held for the first
  update").
- pai-cloud tells the app when an update starts and ends
  ([cloud.md](cloud.md), `update.started`, `update.ended`).
- The file counts as gone for every reader twenty minutes after `at_unix_ms`
  (`FIRST_UPDATE_WITHIN_MS`, the product's call on #6284: 10 min, raised to 20
  after a 0.17 MB/s office network on lamp-e82d), so a lamp-update
  that never ran or died never holds the walk longer. Within the boot that
  wrote it, the twenty minutes are counted on that boot's own clock (`boot`:
  `/proc/sys/kernel/random/boot_id` and `/proc/uptime` in ms), since a new
  lamp joins Wi-Fi on its last saved wall clock, often hours behind, and
  timesyncd sets it a minute later; that jump would otherwise end the hold
  at once.

Best effort: a write that fails is a journal line (`the first update's file
was not written`), never a failed setup, and the lamp starts as before.
Recovery's network-only run never writes it. A lamp already current loses a
few seconds: one round that finds nothing to change.

## Changed after setup (#1959, on for the product)

The person changes their name, the lamp's name in the app, the time zone or
the owner's language from the app, without a reset. The app's side is `pai-cloud`'s
(`PAI_SETTINGS_CHANGE=on`, `cloud.md`, "Changed after setup"); the writing is
here, in root's helper `pai-setup change` (`src/change.rs`), so the files are
left as a setup with the new value leaves them. Wi-Fi is #1959's second piece.

**The helper.** systemd holds `/run/pai-setup-change/change.sock`
(`deploy/product/pai-setup-change.socket`) and starts
`pai-setup change --config /etc/pai/setup/serve.json --bus-root /run/pai-bus --enable` as root for
each connection (`pai-setup-change@.service`), with the connection as its
standard input and output. It reads one line (at most 4 KiB), answers
`{"done": …}` or `{"refused": why}` on one line, and exits, unless a zone
or the language changed, or developer access (below). It checks every
request itself, whoever connects: exactly one of `{"person_name": s}`,
`{"display_name": s}`, `{"timezone": s}`, `{"language": s}`,
`{"owner_place": …}` or `{"control": bool}` (the table below).
Without `--enable` every request is refused, "changes after setup are off",
and nothing is written. **`pai-cloud`, and two other peers by cgroup, may
ask:** the socket's group lets
a `pai` process connect, and the helper then takes its peer's credentials
(`SO_PEERCRED`) and refuses any peer outside `pai-cloud.service`'s cgroup,
before its line is read, with `{"refused": "only the app's link may change the
lamp's settings"}` and nothing changed (`keys::socket_peer_refused`, as the keys
helper does). The second peer is `pai-skills.service`, by its cgroup
(`keys::TURN_OFF_CGROUP`), for the unplug's turn-off alone (#5747,
unplug.md step 7): its line is read, and only exactly `{"shutdown":"lamp"}`
is taken (`change::turn_off_asker_may`); any other line from it, a restart
or a setting included, gets the same refusal with nothing changed. The
third is `pai-voice.service`, by its cgroup (`keys::VOICE_CGROUP`), for the
language or the voice asked out loud at the lamp alone ("Lamp, speak Spanish
from now on", "use Brian's voice": the voice's `change_language` and
`change_voice`, `crates/voice/src/language_asked.rs`): its line is read, and
only exactly one key, `{"language": string}` or `{"voice": string}`, is taken
(`change::voice_asker_may`), the value then checked again by `parse` as the
app's is (the 8 codes; a name in `ELEVENLABS_VOICES`); any other line from
it, two keys or the character included, gets the same refusal with nothing
changed. `PAI_SETTINGS_CHANGE` does not gate
the voice's asks: `change_language` is declared wherever this socket is (a
set-up lamp), and `change_voice` only there with `PAI_CHOSEN_VOICE=on` too,
as the app's `voice.set`. The voice sends at most 3 changes in 10 minutes, the language and the voice
counted together (kept in
`/var/lib/pai/voice/language-asked` across the restart each makes), far
under `pai-voice.service`'s 10 starts in 600 s, and only for a line heard at
the lamp, not a typed one or a skill's, and not during onboarding. Anyone
heard at the lamp may ask, as for the volume. The
privacy light's two lines (#8696, below) are held tighter still: after its
line is read, the helper takes them only from pai-cloud's own process, its
peer's uid `pai`'s **and** its cgroup pai-cloud's
(`change::privacy_light_refused`, the first builder's rule), whatever else
connects; any other peer gets the same refusal with nothing read or written.
Run by hand, its standard input not a socket, it takes the line
as before. `PAI_SETTINGS_CHANGE` decides whether `pai-cloud` asks. A
refusal never holds the value asked, and the
journal says what changed, never a name ("the person's name was changed (8
characters)"); a zone is said.

**The app's restart and shutdown** (#2193, #3697) are asked on the same
helper, as the lines `{"restart":"lamp"}` and `{"shutdown":"lamp"}`
(`pai_keeper::restart`'s requests, answers and update lock, one copy with
the keeper's own helper). Each takes lamp-update's lock
(`/var/lib/lampos-update/lock`, writable in the unit) without waiting: held
by an update, `{"refused":"an update is being installed: try again once it is
done"}`; one it cannot check is refused too, with why. Otherwise it answers
first, `{"done":{"restarting":true}}` or `{"done":{"shutting_down":true}}`,
and then acts: the restart holds the lock, waits for the voice to rest
between turns (5 s resting, nobody heard, nothing said; at most 45 s, then
all the same) and runs `systemctl restart pai.target`, never the machine
(this connection's instance is not part of the target, so the restart does
not stop it); the shutdown lets the lock go and starts `pai-setup shutdown`
(shutdown.md), which takes it again. Which of them `pai-cloud` asks is its
own (a restart always, a shutdown with `PAI_SHUTDOWN`; cloud.md).

| Change | Checked | Written | Who follows, and how |
|---|---|---|---|
| The person's name | trimmed, at most 64 characters, no control character, line or paragraph separator or direction mark (the voice's own rule); `""` removes it | `/etc/pai/person/name`, 600 root, as setup writes it; removed for `""` | the voice reads it again at each hello and each new session: nothing restarts. The second route's owner-only and by-default notes read it again for each reply (#4461). The Live route (`PAI_VOICE_ROUTE` other than `second`, not the product's) reads it once, at the voice's start, so there a change or the owner's forget holds only from the voice's next start (the Reviewer-lead's P3 on #4476) |
| The lamp's name in the app | the same, and not empty | `/etc/pai/setup/display-name`, 644 root (`display_name` in the settings), one line | `pai-cloud` reads it at each `system.info` as `host.device_name`. **It never changes what the lamp answers to: the wake word stays "Lamp"** |
| The time zone | an IANA name the lamp's zone data has (`zone_known`, as setup) **and** the parts' bundled zone data has, else refused, so `zone.env` and `/etc/localtime` never disagree | `/etc/localtime`, `/etc/timezone` and `/etc/pai/zone.env`, as setup writes them | the voice, memory, Expression and skills follow `/etc/localtime` at each reading. `pai-schedule` takes `PAI_ZONE` at start, so after a zone that changed `zone.env` the helper waits for the lamp to be quiet, as an update does before it restarts the voice (`pai_update::quiet`: resting, nobody heard and nothing said for 45 s), then for no update at work, taking lamp-update's lock and holding it through `systemctl try-restart pai-schedule.service` (`change::quiet_and_unlocked`): a round puts its build back when a unit it restarted changes process in its watch (`updates.md` step 9), so the zone's restart never falls in one; while an update holds the lock it looks again 10 s later, after the quiet again. The zone's files are written before the wait, so a round running then reads the new `zone.env` at its own restart of `pai-schedule`, which is the person's zone, with no extra restart in its watch; and a round `serve` starts while the helper holds the lock (a few seconds, as for the app's restart and shutdown) ends `not-quiet` ("another lamp-update is at work"), as after no quiet moment, so neither the app's update page nor an update alert says it failed, and the next round tries again (Second's and Reviewer-two's P3s on #4490; `updates.md`). It waits at most 30 minutes in all; then schedule keeps the old zone until it next starts, and the journal says so. Reminders already set keep the zone they were set in (`schedule.md`) |
| The owner's language (#4473, `language.set`) | exactly `en`, `vi`, `ja`, `zh` or `ko`, else refused, "language must be one of en, vi, ja, zh, ko", with the file untouched. lamp-update's lock is taken first, so no round's watch sees the voice restart: held (by the change before it, until the voice has restarted, or by an update), it is waited for, looked for every 1 s, at most 8 s (`change::CLOSE_LOCK_MOST`, under pai-cloud's 10 s wait), so a change made while the last one is still applying applies after it and the app hears `success` (#5394); still held then, refused, "the lamp is still applying a change; try again in a moment", and nothing written; otherwise held through the write and the voice's restart, and let go at once when the language is the same | `/etc/pai/setup/language`, 644 root, one line, staged and renamed into place as setup writes it, before the answer, so `host.language` reads it at once | the voice reads it at start (`PAI_LANGUAGE_FILE`), so after a language that changed the file the helper waits for the voice to rest between turns (5 s resting, nobody heard, nothing said; at most 45 s, then all the same, as the app's restart) and runs `systemctl try-restart pai-voice.service`. The same language again restarts nothing. `pai-cloud` keeps running, so `system.info`, `mic.get` and the link stay answered through it |
| The owner's place (#4333, [owner-place.md](owner-place.md); a set sent by `pai-cloud` only with `PAI_OWNER_PLACE=on`, a clear whatever it is, #4356) | `{"owner_place": {"name", "lat", "lon", "set_at"}}`: rounded again here to about a kilometre (`pai_msgs::owner_place::fit`), the name as the person's name's rule, `set_at` ISO 8601 UTC; `{"owner_place": null}` clears it | `/etc/pai/person/place`, beside the name, 600 root, one JSON line; removed for `null`, and a clear with none kept is no error. The journal says only that it was set or cleared | the voice reads it again for each line that needs a place: nothing restarts |
| The owner's developer setting (`control.set`, [control.md](control.md)) | `{"control": bool}`, a boolean only | On by default after setup. An explicit choice is stored in `/etc/systemd/system/pai-control.service.d/developer.conf`, owned by root with mode 0644. Off closes Bridge and the Control listener and clears the local-agent choice. Control retains local sockets. | On products with Bridge, the helper waits up to 8 seconds for the updater lock before changing anything. It completes the [shared transition](developer-kit-product.md) before returning success. Reset clears the choice. |
| The owner's local agent switch (`control.set_agent`, [control.md](control.md), "The local agent") | `{"local_agent": bool}`, a boolean only; no user is ever named in a request | on: refused ("turn developer access on first: the local agent's socket is the developer door's") when Connect SDK is disabled, and, where the lamp has not had the installer's step (the group `lamp-agents` is not in the group file (`agent_group_file`, `/etc/group`), the user `lampagent` is not in the passwd file, or the socket's folder (`agent_folder`, `/run/pai-agent`) is not there), **made first by the owner's tap** (`change::answer_agent_on`, before the answer: under lamp-update's lock, `groupadd --system lamp-agents`, `useradd --create-home --shell /bin/bash --no-user-group --gid lamp-agents lampagent`, `install -d -m 0755 -o pai -g pai /run/pai-agent`, all from the constants of `pai_msgs::local_agent`, nothing from the request (each step is run by systemd as a transient unit, `systemd-run --wait --collect`, one fixed program with the constants' arguments, and not by the helper itself: the helper's own unit stays sandboxed, `ProtectSystem=strict` and `ProtectHome=yes` unchanged, so it never gets `/home` or `/run` to write); a step that fails is refused in words, "the agent's user could not be set up: ...", and no drop-in is written; `change::AGENT_NOT_READY` is only said where that step was not run): a unit naming either does not start, and the developer door goes down with it; else `/etc/systemd/system/pai-control.service.d/agent.conf` (`agent_dropin` in the settings), 644 root, exactly `pai_msgs::local_agent::DROPIN_TEXT` (`PAI_CONTROL_LOCAL_AGENT=lampagent`, `SupplementaryGroups=lamp-agents`, `ReadWritePaths=/run/pai-agent`: the user, the group and the folder are constants in the code), written beside and renamed into place; Off takes the lock before checking for the drop-in, even when absent. With the drop-in there, it is closed before the answer, as developer access is (`change::close_before_answer`): the lock first (every 1 s, at most 8 s; else refused, "an update is installing: try again in a few minutes", the drop-in kept), then the drop-in removed, `systemctl daemon-reload` and `systemctl restart pai-control.service`, and only then `{"done": {"on": false, "closed": true}}`; a restart that fails answers `"closed": false` with the note that the door may stay open until the lamp next restarts; with none there, a plain `{"done": {"on": false}}`. On waits up to 8 seconds for the updater lock even when the account is ready. It rechecks developer access and the account and publishes the flag under that single lock. The lock is released before the reply. On asks for the restart after the answer (the journal says "the local agent is on" or "off", "already" when nothing changed); the developer setting's drop-in stays when only the agent is turned off, the agent's switch is its own, but developer access off takes the agent's drop-in with it | on: as the developer setting's: lamp-update's lock, then `systemctl daemon-reload` and `systemctl restart pai-control.service`; the user, the group and the socket's folder are made by lamp-update's installer, not here |
| The owner's dev monitor (`monitor.set`, #5883, [peek.md](peek.md); sent by `pai-cloud`) | `{"monitor": bool}`, a boolean only | on: `/etc/systemd/system/pai-peek.service.d/monitor.conf` (`monitor_dropin` in the settings), 644 root, exactly `[Service]` and `Environment=PAI_PEEK=monitor`, written as pai-control's; off: removed. The journal says "the dev monitor is on" or "off" (with "already" when nothing changed) | as the developer setting, for `pai-peek.service`: **on:** written and answered, then lamp-update's lock held through `daemon-reload` and `restart pai-peek.service` (`change::restart_peek_when_unlocked`); **off with the drop-in there:** the lock, the drop-in removed, `daemon-reload` and `stop pai-peek.service`, then, only once the stop succeeded, pai-peek's kept turns removed (`/var/lib/pai-peek/turns.jsonl` and a `.new` beside it, `monitor_kept` in the settings, #9211: never before the stop, which writes the last turns), and only then `{"done": {"on": false, "closed": true}}` (`change::close_before_answer`), so no page stays open and no word is kept once the app says off; a stop that fails answers `"closed": false` with a note that the page may stay open until the lamp next restarts, and leaves the kept turns to pai-peek's next start; a removal that fails answers `"closed": true` with the note `change::MONITOR_KEPT_STAYS`. A reset wipes the drop-in |
| The owner's Auto update (`update.auto`, #8769, [updates.md](updates.md), "Auto update") | `{"auto_update": bool}`, a boolean only | off: `/etc/lampOS/setup/auto-update-off` (`auto_update_off` in the settings, `pai_msgs::AUTO_UPDATE_OFF`), 644 root, `off`; on: removed. The journal says "Auto update is on" or "off" (with "already" when nothing changed) | nothing restarts: lamp-update reads the mark at its next round. A reset wipes it, so Auto update is on again |
| The setup helper's Loudness boost | `{"speaker_boost": bool}`, a boolean only | on: `/etc/systemd/system/pai-cmedia-speaker.service.d/zzz-loudness-boost.conf` (`speaker_boost_dropin` in the settings, `pai_msgs::speaker_boost::DROPIN`), 644 root, exactly `pai_msgs::speaker_boost::DROPIN_TEXT`: one more `ExecStart`, `amixer -q -c device_cmedia sset Speaker 100%` (0 dB, the card's top), after the image's pin (step 9, -28 dB) and its first open of the speaker, written as pai-peek's; off: removed. The image's `pai-cmedia-speaker.service` stays as it is, and updates never touch a drop-in (updates.md). It sorts after a factory lamp's `zz-factory-speaker.conf` (75 %, -9 dB), so its pin runs last there too: at the card's top it never makes a lamp quieter. The journal says "Loudness boost is on" or "off" (with "already" when nothing changed) | on or off, once changed and answered: lamp-update's lock, then `systemctl daemon-reload` and `systemctl start pai-cmedia-speaker.service` (a oneshot that does not stay active, so `start` runs its pins again), so the card's level changes at once (`change::follow_speaker_boost_when_unlocked`); the pins run again at each boot and each return of the card, so it is kept. The person's volume (the softvol "Speaker", 0 to 100) is untouched and works over its whole range above the new level. A reset wipes the drop-in |
| The owner's quiet hours (`quiet.set`) | `{"quiet_hours": "HH:MM-HH:MM"}` (two different times) or `{"quiet_hours": "off"}` | on: `/etc/pai/setup/quiet-hours` (`quiet_hours` in the settings, `pai_local_time::QUIET_HOURS_FILE`), 644 root, the window; off: removed. The journal says "quiet hours are 22:00 to 07:00 local" or "off" (with "already" when nothing changed) | nothing restarts: voice, control, body, skills and world read it at each check. A reset wipes it, so quiet hours are off again |
| The owner's chosen voice and character words (#5394, [chosen-voice.md](chosen-voice.md); sent by `pai-cloud` only with `PAI_CHOSEN_VOICE=on`) | `{"voice": s}`: a name of `pai_msgs::chosen_voice::ELEVENLABS_VOICES`; `{"character": s}`: plain text on one line, at most 200 characters, no `<`, `>`, `[`, `]`, `{`, `}` or backticks (`pai_msgs::chosen_voice::fit_character`), or `{"character": {"text": s, "energy"?: 1..5}}` (#6893, `fit_energy`), or `{"character": {"energy": 1..5}}` alone (#7566: the energy file written as chosen, the words file left as it is, nothing restarted); `""` clears either. Anything else is refused with nothing written | `/etc/pai/setup/voice` and `/etc/pai/setup/character`, beside the language, 644 root, one line each, removed for `""`; with the words, `/etc/pai/setup/energy` (`N` and `chosen` or `derived`, the level given or `energy_of` the words, worked out once here; `pai-cloud` says the model's level for derived words instead, #7314), removed with them. The journal names the voice, and only the length of the words | the voice reads both at start: after a change that altered the file, restarted as for a new language (rested, under lamp-update's lock); the same value again restarts nothing, and so does a change of the energy alone |
| The owner's two yeses from the app (#5500, [onboarding.md](onboarding.md) "The two yeses from the app"; sent by `pai-cloud`, room sounds only on a lamp with no slide) | `{"consent": {"face_expressions": bool}, "if": REV}`, `{"consent": {"room_sounds": bool}, "if": REV}` or `{"consent": {"seen_activity": bool}, "if": REV}` (#6543), exactly one key, a boolean only, and `if`, the key's revision the app saw (1 to 64 printable ASCII characters); anything else refused with nothing written | `/var/lib/pai/consent/face-expressions.json`, `room-sounds.json` and `seen-activity.json` (`consent` in the settings, the folder 0750 root:pai), a compare-and-set, the folder held by `flock` through it (`pai_msgs::consent::hold`): `if` unequal to the key's revision now (`pai_msgs::consent::rev`; a state file that is missing or can't be read is first replaced by a fresh boundary, which the helper also keeps on each connection) changes nothing and answers `{"stale": {KEY: bool}, "rev": {KEY: REV}}`. Equal: a fresh revision kept first in `app-revs.json` beside them (`{"version":1,"revs":{KEY:{"wrote":REV}}}`), then `{"version":1,KEY:"yes","at_unix_s":N,"by":"app","rev":REV}` written whole beside and renamed into place, 0640 and the folder's group (0600 where it is root's), or off removes it (with `PAI_NOTICING_BY_DEFAULT` on, or once the old nos are kept, keeps a no with the same revision in its place, #7767); the answer is `{"done": {KEY: bool}, "rev": {KEY: REV}}`. A yes already standing (a default's too) is left as it is; an off always renews the revision, even with nothing there. The journal says "the face expressions yes is on from the app" or "off" (with "already" when nothing changed), or "asked from an older view in the app: left as it is" | pai-eyes and pai-seen read their yes every 2 s: nothing restarts. A new room sounds yes is answered, then pai-ears is restarted (`systemctl try-restart pai-ears.service`) holding lamp-update's lock alone, looked for every 10 s, at most 30 minutes (`change::restart_ears_when_unlocked`); an off is followed by pai-ears within 2 s. A reset wipes all three |
| The privacy light's look (#8696, [ring-choreography.md](ring-choreography.md#the-persons-look-8696); sent by `pai-cloud` only with `PAI_PRIVACY_LIGHT=on` on a lamp with a slide, for `led.privacy.set` and `led.privacy.get`) | `{"privacy_light": "red"\|"dim"\|"off"}`, exactly one of the three names, else refused ("look must be red, dim or off") with the file untouched; `{"privacy_light_get": true}` reads it back, writing nothing. Taken only from pai-cloud's own process (above) | `/var/lib/pai/light/privacy.json` (`privacy_light` in the settings), `{"look":"dim"}` written whole beside and renamed into place, root's, 0600; the folder stays 0700 root (`pai.conf`) and is made 0700 if missing. Both answer `{"done": {"look": NAME}}` as the file then reads, red for none (`pai_msgs::privacy_light::read`). The journal says "the privacy light is now dim" | the voice's privacy ring worker looks at the file every 100 ms and paints by it with the slide closed: nothing restarts. A reset wipes the folder, so the look is red again |

Tests (`crates/setup/tests/it/change.rs`): each change's files, modes and reply;
a name removed; a rename to nothing refused; each language written and a
bad one refused with the file untouched, the same one restarting nothing,
and the voice's restart after the 5 s rest; a zone either zone data lacks,
or a path, refused with nothing changed; the same zone again restarting
nothing; the switch off, nothing written; requests that are not exactly one
change, refused without echoing them; the quiet wait (45 s resting, 45 s after
a turn, a conversation that never ends and a voice that says nothing given up
at the bound); the binary on standard input and output with a journal line
holding no name; the product's reset wiping the lamp's name and keeping
the language and the zone, and the units running the helper; the developer
setting's drop-in written, removed and refused. The tests under
lamp-update's lock (the zone's restart, the app's restart and shutdown, a
new language, and the developer setting's lock wait, close before the
answer, refusal under an update and restart once unlocked) are in
`crates/setup/tests/update_lock.rs`, a
binary of their own: they let go of the lock and take it again at once, and
on macOS a non-blocking `flock` on a lock nobody held was turned down now and
then while the `it` binary's other tests were busy with files (#1569). Not run
on a lamp.

## The Wi-Fi changed after setup (#1959, built, off unless set)

The person gives the lamp a new Wi-Fi from the app (`wifi.set`, `cloud.md`),
without a reset. Off unless `pai-cloud` has `PAI_SETTINGS_WIFI=on` beside
`PAI_SETTINGS_CHANGE=on`: its own switch, since this is the one change that
can take the lamp off the network the app reaches it on.

**Root's helper, `pai-setup wifi`** (`crates/setup/src/wifi_change.rs`), on a
socket of its own: `/run/pai-setup-wifi/wifi.sock` (`pai-setup-wifi.socket`:
root's, group `pai`, 0660, `Accept=yes`, **one connection at a time**), each
connection starting `pai-setup-wifi@.service` as root, with the names'
helper's sandbox (`NoNewPrivileges`, `ProtectSystem=strict`, `ProtectHome`)
less what the radio needs: the network (the broker's check), netlink, and
writes to `/etc` (the Wi-Fi file and V1's `device-sta-mode`, which edits
`/etc/dhcpcd.conf`), `/run` and the real `/tmp` (`wpa_cli`'s reply socket, so
no `PrivateTmp`). The names' helper has `PrivateNetwork=yes` and could not.
**Only `pai-cloud` may ask, and so confirm:** a peer outside
`pai-cloud.service`'s cgroup is refused before its line is read, as for the
change helper above. A change is kept only when its broker is reached on the
new network and the app confirms it. One line in,
`{"wifi": {"ssid", "password", "broker": "host:port"}}`, checked with setup's
own `wpa_conf` and its page's words (`serve::refused_words`); one line out at
the end, `{"done": {"ssid"}}` or `{"refused": why}`.

**It never strands the lamp:**
1. The old network's file is kept beside the live one
   (`wpa_supplicant-wlan0.conf.lamp-previous`, 0600) until the new one is
   confirmed. A lamp with no Wi-Fi file is refused, with nothing changed.
2. The new file is written as setup writes it, and V1's `device-sta-mode`
   restarts the radio, as setup's join does.
3. **Proven** = the new name is the one joined, with a station address,
   and a TCP connection to the broker `pai-cloud` is on is made and closed
   (5 s at most, name lookup included, #6256), within 60 s (setup's own bound). Two
   rejected keys stop early, as setup's join does. **Kept** only once the app
   also confirms through it: the helper writes `{"joined": {"ssid",
   "online_within_ms", "confirm_within_ms"}}`, `pai-cloud` makes its link
   again over the new network, says `wifi.joined` to the app on it and,
   once the broker acks that, says `{"online": true}` within the first
   (60 s, `ONLINE_WAIT`), and only then does the helper's window of 120 s
   (`CONFIRM_WAIT`) start; `pai-cloud` hands back the app's `wifi.confirm`
   as `{"confirm": true}` within it (`CONFIRM_SLACK`, 500 ms, for the line to
   cross the socket). Without it (the app closed, the phone gone) the lamp
   goes back as if the join had failed (#1959's P1, #2617's P2). Once
   confirmed, `.lamp-previous` is removed and its folder synced; a removal
   that fails is tried 3 times, and then the file is made the new network's
   own, so no later restore can undo a confirmed change (#2617's P3 3).
4. Otherwise the old file goes back (its write tried 3 times a second apart
   when it fails, at once, not left to the stop's restore; #2617's P3 2),
   then `wpa_cli reconfigure` **first**, so
   wpa_supplicant never keeps the new network loaded, then V1's
   `device-sta-mode`. Each command is bounded (`wifi::RADIO_TIMEOUT` 45 s for
   the script, killed with its children; 10 s for `wpa_cli` and
   `journalctl`; a command that ends while a child of its own keeps its
   output open is waited on 1 s more, then its group is killed, #2617's P3
   6), and the reconfigure and the restart are tried up to 3 times
   (`BACK_TRIES`), each try waiting 60 s for the old network: its name the
   one joined (`ssid=` in `wpa_cli status`, against the old file's
   `ssid=`), with an address and the broker, not merely any address (#2617's
   follow-up 1). If all three writes of the old file fail, wpa_supplicant
   runs the old network from memory at once (its control socket:
   `REMOVE_NETWORK all`, `ADD_NETWORK`, the old file's `SET_NETWORK` lines,
   `SELECT_NETWORK`, never `SAVE_CONFIG`, and not `wpa_cli`, so the password
   is in no command line), with no radio restart, which would read the new
   file, up to 3 tries a second apart; `.lamp-previous` stays for the stop's
   restore, which writes it (follow-up 6). A hold that fails part-way may
   have left wpa_supplicant with no network, since its networks are removed
   first, so `wpa_cli reconfigure` follows it at once, and once more if the
   old network never came back: the lamp is then on the live file's
   network, the new one that worked, not on none (#2686's P2). A
   lamp whose old network does not come back either stays on it and keeps
   trying it: **never the hotspot**, since after setup there is no setup page
   behind it.
5. **Restore before any kill** (#1959's P1): `.lamp-previous` is written
   before the switch and removed only once the change has ended. A helper cut
   before that (a crash, `RuntimeMaxSec=25min`, a kill) is followed by the
   unit's `ExecStopPost=pai-setup wifi-restore`, which puts the old file back
   and has wpa_supplicant re-read it and the radio restarted, the old
   network judged back by its name and an address, all within 90 s
   (`RESTORE_MOST`; a try starts only while its two commands' bounds, 55 s,
   fit). In practice that is **one** radio try, not the way back's three:
   after one try and its wait, 55 s no longer fits. A shutdown is held 90 s
   at most
   (`TimeoutStopSec=2min`, room for a poll past it; follow-up 4).
   `.lamp-previous` is removed only once that has worked; otherwise it stays
   for the boot's restore, the backstop (#2617's P3 1).
   `pai-setup-wifi-restore.service` (at boot, before `wpa_supplicant@wlan0`
   and `dhcpcd.service`, only when `.lamp-previous` is there) puts the old
   file back after a power cut, so the lamp always boots on the network it
   had. Before dhcpcd too, since V1's `device-sta-mode` drops `nohook
   wpa_supplicant` from `/etc/dhcpcd.conf`, so dhcpcd's hook may start a
   wpa_supplicant of its own on the same file (#2617's P3 4). A
   `.lamp-previous` that cannot be read is an error (`Failed`, the command
   exits non-zero), never "nothing to restore" (#2617's P3 5). Install never
   lists the helper's units without the restore unit, enabled (a test on
   `install`'s list, `crates/update/src/install.rs`).

**Why lamp-0c89 stayed off (#1959's P1, build 4814):** the old file went back,
but the radio's one restart failed or hung, so wpa_supplicant kept running the
new network until a reboot. Nothing tried again. The lost line was silent
because the `wifi_lost` clip is not rendered yet. Now it is said in plain words
when the voice lacks the clip.

**The lamp says what happened**, through the voice's say service (`PAI_SAY`,
`speaking-first.md`) from the skill `wifi`, never the network's name or
password. The two lines said while online go as `text`, words for the voice's
model: "I'm on the new Wi-Fi now."; "I couldn't join that one, so I've gone
back to the old Wi-Fi.". With neither network back, "I can't reach any Wi-Fi.
If you changed your Wi-Fi's name or password, push a paperclip into the hole
marked reset on the back of my base and hold it for five seconds. That erases
me and starts setup again." at most once a minute, for 10 minutes at most or
until a network is back (#3743). It names the reset, not the main button,
whose 2 s hold only puts the lamp to sleep ([controls.md](controls.md)), and
where it is: the pinhole labelled RESET on the back of the base, beside the
round POWER button, held 5 s with a paperclip or SIM pin (the hardware lead on
#3743). It says the hold erases; the words are kept in one constant,
`wifi_change::SAY_LOST`. A lamp moved over from V1 has no reset pinhole
(`reset: none`, [cloud.md](cloud.md)), so the line's instruction doesn't apply
to it. It is first said only after the old network has not
come back in three 60 s waits, so 3 minutes at least after the lamp left it: a
router's restart (2-3 minutes) never hears it.

**With the recovery file there, the hotspot speaks instead** (#5550, from
#4141; `recover` no longer writes it, since it keeps trying): when
`/run/pai-setup-recover/on` is there and no `.lamp-previous` is left to hold it busy
(`wifi_change::left_to_hotspot`), the helper holds its lost line after a
change that left the lamp on no network, and journals `recovery is on: the
no-Wi-Fi line waits for its hotspot's`. `recover` opens its hotspot 90 s
later and says its own line ("When the saved network is gone", below); once
the voice took it, `recover` keeps `/run/pai-setup-recover/told`
(`recover::TOLD_FILE`, removed whenever the hotspot is neither open nor
retried from), and the helper then says nothing, so nobody is sent to erase
a lamp that opens setup by itself. With no `told` within 160 s
(`wifi_change::HOTSPOT_LINE_WAIT`: the 90 s, the line's minute of asks
again, two 5 s looks) — its recording missing or refused throughout, or the
radio held associated with no address, where the hotspot never opens — the
helper journals `the hotspot's line did not come` and says the pinhole line
as above, once a minute until a network is back, `told` appears, or 10
minutes from the change's end. A `.lamp-previous` still there (the old file
could not be put back) keeps `recover` busy, so the pinhole line is said at
once as above.

**The no-Wi-Fi line is a recording** (the first builder on #1722, 01:56): with
no network the voice cannot reach its model, so this one line is never words
for it. It is recorded once at build time in the lamp's own voice and played
by the voice:

- **Asked** as `{"skill":"wifi","recording":"wifi_lost","priority":7,"expires_in_ms":60000}`.
  The say service takes only the names it knows (`wifi_lost` and
  `wifi_recovering`), and only from
  the Wi-Fi helper: the socket's peer must be root (`SO_PEERCRED`, read on
  Linux), so a skill, under any name, is refused ("recording is asked by the
  Wi-Fi helper only") and cannot say there is no Wi-Fi while the lamp is
  online (`say::Caller`). Its samples are
  played as a skill's sound is (`play_skill_sound`): a turn of the lamp's own,
  on the head cue's speaker path at the recorded level, with the same gates
  (not paused, muted, speaking, listening or owing an answer; 15 s after the
  last turn; one sound in 30 s). Nothing goes to the provider.
- **Where it lives:** the failure notice `wifi_lost` (`failure-notices.md`) in
  `/opt/pai/voice/notices`, placed by `lamp-update install` from
  `deploy/product/models.json` (#1844): `manifest.json` names `wifi-lost.en-US.wav`
  with its SHA-256, frames, transcript, voice and approval, and the loader
  refuses anything that does not match. `pai-voice.service` passes
  `--failure-notice-dir /opt/pai/voice/notices --failure-notice-language en-US`.
  It is read once at start; `failure_notice_capability` reports `wifi_lost`.
- **Rendered** by `tools/render-wifi-line.sh PROVIDER.json NEW_FOLDER [production|test] [lost|recovering]`
  (`lost` by default; `recovering` is the recovery hotspot's line, below):
  the voice's own route, model and voice (`gemini-3.8-live`, `Kore`), the line
  as one written turn, as the say service's `text` is
  (`crates/gemini/examples/render_line.rs`), kept as 24 kHz mono 16-bit with
  the silence at either end cut. The example itself hashes it and writes the
  manifest beside it (the kind, the words, the provider file's voice and
  model, the approval, the SHA-256 and the frames); the script only calls it
  and then checks the folder with `pai-audio notices`. It needs the voice's key in its credential file; it
  never prints it. `test` unless `production` is given, after a person has
  listened to it.
  **The product's copy** of `wifi_lost` and `wifi_recovering` is this tool's
  `production` render in Kore, retimed to 1.25x after a person's listen
  (#3743), and comes with the other three lines from the
  `notices-2026-11-03` release ([failure-notices.md](failure-notices.md),
  "The product's recordings", #1844).
- **Missing:** with no folder, no manifest, or a file that fails a check, the
  voice refuses the ask at once with the loader's reason (`the recording is not
  there: not_provisioned`), nothing is heard, and the helper journals it:
  `pai-setup: wifi: the recording wifi_lost was not played: refused, ...`. The
  helper waits at most 2 s for the voice's first answer, and a refusal within
  them (the lamp speaking or listening when the voice comes to it) is
  journalled the same way. After them the helper has hung up and counts the
  ask as waiting in the voice: a refusal that comes later is read by nobody
  and **not journalled**. Either way the next try is a minute later.

**The password** is in the request line and the network file, and nowhere
else: no reply, error or journal line holds it, and the journal holds no
network name either, only its length.

Tests (`crates/setup/tests/it/wifi_change.rs`, with a fake network manager): a
network that joins and reaches the broker kept, and the old file gone; the old
file kept while waiting; a wrong password, a network out of range, one with no
address and one without the broker each back on the old network, never the
hotspot; one rejected key kept waiting, then joined and kept, or the whole
bound and back with the wrong password (#4351); an old network that does not come back kept, within 2 min; no Wi-Fi
file refused; the request's checks in setup's words; the password and the names
in no reply or journal line, for every outcome; the switch off, the radio
untouched; the three lines, and the lost line at most once a minute and given
up at its bound; the lost line always the recording, never words for the
model, and the other two always words; a recording not there journalled with
the voice's reason, and nothing said; the units, and the voice's unit loading
the fixed folder. The voice's side (`crates/voice/src/say.rs`,
`coordinator/notices.rs`): a recording asked by name reaches the voice as a
sound, one not provisioned is refused with why, and only known names are taken.
Not run on a lamp.

## On a lamp

For a builder with a lamp other than lamp-4ace (#806 asks for one), from #817's
ARM64 run and the keeper's `--setup-marker` (#816):

1. **Keep a way back.** Copy `/etc/wpa_supplicant/wpa_supplicant-wlan0.conf`,
   `/etc/nginx/sites-enabled/default`, the voice's `provider.json` and
   credential, and every path in the reset plan, which a reset wipes.
2. **Install.** `pai-setup` under `/opt/pai/setup/<sha256>/`; the two units
   from `crates/setup/units/` with `BUILD` replaced; `/etc/pai/setup/serve.json`
   from `serve-behind-v1-nginx.json` (the lamp's country) and `/etc/pai/setup/reset-plan.json` from
   `reset-plan-example.json` (the lamp's own stores); `nginx-setup.conf` as
   nginx's default site, nginx left disabled; the keeper with
   `--setup-marker /var/lib/pai-setup/done`.

   **On a lamp put on by `lamp-update install`** ([install.md](install.md),
   "Setup at first boot, without the keeper"), the units come with the
   product and there is no keeper: the reset plan is
   `reset-plan-product.json`, the example stopped by
   `systemctl stop pai.target` (every part is `PartOf` the target), and
   nothing else changes. `install --setup on` writes both files
   (`SETUP_SETTINGS` in `crates/update/src/install.rs`); without it, both
   are put there by hand. The product's pair is `serve-own-page.json` with
   `reset-plan-product.json`: a test holds them to the same marker, and what
   setup saves of the person, the user's key in both its places and the name,
   is what the reset wipes. Settings that name no key files take the
   product's places. `serve-own-page.json` needs only a phone, and the
   account page's link fills the key.
3. **First boot.** With no marker, reboot. Expect the open hotspot `lamp-xxxx`
   and no lampOS part running. Join it with a phone and open
   `http://192.168.100.1/setup?llm_api_key=<key>&device_id=<lamp>` as the
   account page does (or `http://192.168.100.1/` and type the key in the own
   page). Time, separately: phone joined
   to page shown (target under 5 s); Setup pressed to the hotspot gone; to
   `connected` or a named failure (at most 60 s); marker to the lamp's first
   word. With the product's settings, the setup light: the service's start
   to the ring's first soft white (expect about 2 s, its fade in), white
   while waiting, blue at once after Setup, dark before the marker,
   and the voice's ring worker starting with no "ring startup" fault.
4. **Failures.** A wrong password (expect `wrong_password` and the hotspot back
   by about 40 s on the lamp: on lamp-0c89, 29 Oct, the router's second
   rejection came 26 to 27 s after the join began and the run ended at 38 s,
   in both runs; the tests' 5 s is the fake's clock. From the app, expect up
   to about 80 s, with the phone's rejoin of the hotspot), a network out of
   range (`ssid_not_found` at 60 s), a name with an accent and one with a `"`.
   Each failure must leave the previous Wi-Fi file, and the ring amber until
   the next try.
5. **Reset.** Controls with `--touch` and a `reset` line in its pins file. Hold
   the RESET pinhole 5 s with a paperclip and release: the lamp pauses, folds and
   starts setup again in place with no reboot, its hotspot up within 60 s, and every path in the plan is empty. Once, cut the power during the
   wipe: setup must finish it at the next start.

Most likely wrong on a lamp: what V1's image left of the radio (whether
`device-ap-mode`, dhcpcd and the `wpa_supplicant@wlan0` override still work
after V2 went on); `iw dev wlan0 scan` while the hotspot is up (refused at
times on lamp-06c1, below); V1's page meeting a 404 where this page reading says
it falls back; `systemd-run` and the keeper's path on the image; and the time
from the hotspot going to the page finding the lamp on the home network.

**First run: lamp-06c1, 2026-10-16** (El, with its person and a phone; build
1009, `6d2bea2e1`, from `lamp-update install`, the own page). The hotspot was
up 26 s after the reboot. The phone's first network lists failed ("Could not
look for networks") and "Look again" worked after a few tries (since fixed as
above, not yet run on a lamp). Setup pressed to `connected` and the marker:
14 s (12:40:12 to 12:40:26). The lamp back on the office network: 12:40:48,
22 s after the marker. The engineer's steps it needed are El's list on #705
and #811 (the two settings files, `provider.json`, the voice's sessions
folder, the lock folders' modes).

## A lamp moved from V1 (the generic package, #2937)

A V1 lamp moved to V2's generic lamp-os package (#2163, #2396) gets setup
as a product lamp has it, so a person who changes router can join the new
Wi-Fi without a put-back to V1:

- **The units** (`deploy/units/`): `pai-setup.service` and
  `pai-setup-recover.service`, the product's twins with the same commands,
  conditions and hardening; no reset unit (below). A test
  (`the_generic_package_sets_up_and_resets_as_the_product_does`,
  `crates/update/src/unit.rs`) holds them to the product's, and names
  setup's product units a moved lamp does not get yet (the app's Wi-Fi,
  settings and own-key changes after setup, and the marker's path unit).
- **The settings** (`pai-keeper prepare`, [keeper.md](keeper.md)): where
  missing, `serve-own-page.json` and `reset-plan-product.json`, the pair
  `install --setup on` writes, and, with the plan, setup's marker. A moved
  lamp got the package over its home's Wi-Fi, so it is set up already, and
  the move never opens a hotspot. A lamp with the plan and no marker was
  put back into setup, and prepare leaves it so.
- **No 5 s reset on a moved lamp** (the first builder on #2975, after El's
  P1): the generic controls run without `--touch` and the pins never carry
  `reset`, whatever the lamp's own V1 wiring says. V1's wired head pad
  idles high and goes low on a touch, as a pulled-up button does, so a pad
  on line 100 can't be told from the reset button, and a hand on the head
  must never wipe a lamp. pai-cloud's `system.info` says `"reset": "none"`
  for it, so the app sends its person to the hotspot instead. This stays
  until a real V1 pad on line 100 has been measured and a safe way to tell
  them apart is shown.
- **Its way to a new Wi-Fi** is setup's hotspot when the saved network is
  gone (#3020, below), on its `pai-setup-recover.service` (Fourteen's P2
  on #2977).

**What a moved lamp keeps of V1:** prepare never touches V1's own files,
and the product's reset plan names V2's stores only, so V1's person data
would outlive a reset; with no reset on a moved lamp, that waits for the
first builder's call when a reset comes back. **Wiping a moved lamp before
it is given away** has no way at the lamp yet: neither the hold nor
recovery wipes anything. Until a reset is allowed, that is a hand step for
the team (the first builder's call on #2937).

**On main:** #2977 carries setup and recovery in the generic package, and its
adapter starts setup alone on a lamp with no marker, then the lamp once
setup writes it. Not run on a lamp.

## When the saved network is gone (#3020)

**Kept on trying** (the person's ask on Queue #9075, 4 Dec, after a hackathon lamp stayed off
its network after an outage until it was unplugged): a lost network never
opens the hotspot. The lamp keeps trying its saved network, as a phone or a
TV does: wpa_supplicant scans and rejoins by itself, and as a net under it
`recover` starts the station again (`device-sta-mode`) after 90 s off every
known network, then each gap twice the last up to 10 min, back to 90 s once
online. No line is said, and pai-cloud's `recovery` is not set. The hotspot
opens only when the person asks for it ("Setting the Wi-Fi again", below).
What follows is the older behaviour, hotspot on a loss, which no lamp runs now
that keeping on trying has no switch; its code is still to be removed.

There, a set-up lamp
whose saved network is gone (a new router, a changed password, a move)
opens setup's own hotspot after 90 s, as V1 did (`system/network/recovery.go`
in the parent repository), so the app's setup flow sets the new network
without a 5 s reset. A lamp moved from V1 has no reset (above), so this is
its only way back once its package carries the unit.

- **Watched** by `pai-setup recover`, one look every 5 s: a station address
  on the Wi-Fi (online), `wpa_state` (joined to a known network's radio,
  waiting for an address: only slow), `pai-setup.service` and a Wi-Fi
  change from the app (busy), and while the hotspot is open the phones on it
  (`iw dev wlan0 station dump`, or the resolved neighbours on `wlan0` in
  `/proc/net/arp` when there are more: lamp-0c89's radio listed no station
  while hostapd had a phone associated, #5417; an `iw` that can't be read
  counts as some).
  This count and the station address (`ip -4 -o addr show`, also read every
  second while joining) use the reset queries' five-second bound below: a
  stalled or pipe-holding read is stopped and reads as none.
- **The policy** (`crates/setup/src/recover.rs`, pure, tested in
  `tests/it/recover.rs`): 90 s off every known network, not joining one and
  not busy, opens the hotspot. Only slow or busy, the 90 s start again. The
  saved network in reach but never joining (a changed password) is gone. From
  the hotspot the saved network is tried every 2 min, 45 s each, never during
  a setup run that takes steps, and from under a phone only once it has held
  the retry 10 min (a phone that remembers the open hotspot may join it by
  itself while the router reboots); not sooner when it shows in a scan,
  since with a changed password it always would. A try that joins the radio
  and waits for an address, or that a Wi-Fi change takes, is never cut back
  to the hotspot: it counts as lost afresh, the 90 s again once that clears
  (reviewer-two on #3024).
  **A setup run holds the retry only while it goes on** (#8484): a step is
  the run coming on (`busy`, above) or one more run on the hotspot's page
  (`serve::Status::run`, `Seen::run`), and a run that took no step for
  10 min (`recover::PHONE_HOLDS_MS`, the phone's bound reused) holds it no
  more: an app closed halfway, or a run that never ended, would otherwise
  leave the lamp on its hotspot for good. The retry then goes on as for a
  lost network, a phone on the hotspot holding it its own 10 min past due,
  and the try is not taken by the run, so it runs out and the hotspot opens
  again. A step is a run coming on, so a live run must fit inside the bound
  whole. A page run is about 6 min at most: the 2 s pause,
  `device-sta-mode`'s 45 s, the join's 60 s and `device-ap-mode`'s 4 min
  back. A Wi-Fi change is about 7 min at most when its radio commands
  answer: its 60 s join, 60 s for the link to come up, 120 s for the app's
  confirmation and three 60 s waits back. Only if every radio command also
  runs to its bound (45 s each, and 10 s for each reload on the way back)
  does it reach about 10.5 min, past the bound, and the Lost arm's 90 s
  after the bound still ends after it. If the Wi-Fi queries inside its
  checks hang as well (10 s each, and 5 s for the broker), it can reach
  about 12 min, past the Lost arm's 90 s too. A person
  setting it up starts a new run at each try, so a phone really setting it
  up keeps the hold. The phone count is not part of it: during a run's join
  the radio is a station, so the count can read none under a live run. Off
  the hotspot, a run holds the 90 s the same way: they start again only while
  it takes steps, so a run that never ended can't keep a lamp off its network
  and off the hotspot for good (Ten's P2 on #8500). Online at any time ends recovery, and a 5 s reset
  (the marker gone) ends the watcher, setup's own then serving.
- **The hotspot** is setup's own (`device-ap-mode`), with its page and API,
  the marker and the person's data kept, and no setup light (the ring is the
  voice's). Its status says `runtime_phase: "recovering"`, which tells the
  app it is recovery and not a first setup. A setup request there joins its
  network and **saves nothing else** (`serve::NetworkOnly`, El on #3024):
  the key, the name, the zone, the backend's link, the reports answer and own
  keys in it are not kept, so the app's one full request works and nobody on
  the open hotspot can change the settings the owner kept. They are still
  checked as at first setup, so a malformed one refuses the request before
  any join. The status's `share_reports` is the answer the last setup
  kept, read as pai-cloud reads that record, never the request's. **The
  network is the one thing such a request sets.** Joined, recovery ends.
  **Only the owner's key sets it** (#3020): the hotspot is open, as at
  first setup, and its name ends in the sticker's suffix, so the sticker
  proves nothing. A request there must carry, as `llm_api_key`, the voice
  key already on the lamp (`serve::recovery_key_matches`, compared in
  constant time, before any other check); the owner's signed-in account
  page passes it, as at first setup. Any other gets 403, "this lamp's own
  key is needed to set its Wi-Fi again". The journal says the first
  refusal, then at most one line a minute with the count since the last
  line (`http::Refusals`), never the key, as an open hotspot can be asked
  many times a second and the journal is in RAM; a lamp without its key file refuses every one. Without it, someone
  in radio range could set **their own** network (the Reviewer-lead on
  #3024). The first builder signed off on recovery on in the
  product on 11 Nov (#5758); the row on lamp-52e6 is owed.
- **Back to the station when the hotspot closes** (#4863). `device-ap-mode`
  masks `wpa_supplicant@wlan0`, adds `denyinterfaces wlan0` to
  `/etc/dhcpcd.conf` and enables `hostapd` and `dnsmasq`, and all of it
  outlives a boot; only `device-sta-mode` undoes it. So when `recover` is
  stopped with its hotspot open (a `systemctl stop`, a shutdown), it runs
  `device-sta-mode` and then `sync` (the root is mounted `commit=600`)
  (`recover::closed`). Not when the marker is gone (a 5 s reset): setup's own
  hotspot takes over. During a shutdown systemd refuses the script's
  restarts, but its lasting steps come before them, so the next boot is a
  station either way; a failure is said, never fatal.
- **Repaired at the start, whatever the switch says** (#4863, this changes
  every lamp's default). A power cut sends no stop, so `recover` first looks
  at whether the lamp was left a hotspot (`recover::left_as_hotspot`:
  `wpa_supplicant@wlan0` masked, its unit a link to `/dev/null`, or not
  enabled, no link in `multi-user.target.wants`, or the
  `denyinterfaces wlan0` line), first of all, and if
  so runs `device-sta-mode` and `sync` (`recover::at_start`). A try that
  fails with the lamp still left a hotspot is tried again, 3 tries in all,
  20 s apart (the script disables the hotspot before an `iw` with no
  fallback, so a radio not ready yet leaves it neither a hotspot nor a
  station); at most about 4 minutes, before the watch begins. Only with the
  marker (the unit's `ConditionPathExists=` and the code again: a first
  setup's hotspot is meant), `pai-setup.service` not active and no
  `.lamp-previous` (a Wi-Fi change's). It waits up to 30 s for `wlan0` to
  appear. The lamp's own state is read, not a note of ours: it repairs a
  lamp a build before this one left (lamp-0c89, 2 Nov), a lamp whose 3
  tries all failed is still read as one, so the next boot tries again, and
  the unit can't
  write `/var/lib` (`ProtectSystem=strict`). The journal says
  `the radio was left a hotspot: back to the station`. A stuck lamp on an
  older build is put back by hand: `sudo /usr/local/bin/device-sta-mode`.
- **A new unit starts after the next round.**
  `pai-setup-recover` is enabled and, as docs/updates.md's "A part added
  over the air" says of every unit that ends at once with nothing to do,
  never started or watched inside a round. A round that switches, once its
  watch has passed and the build is kept, starts it once when it is
  enabled
  (`round::start_recover_if_enabled`). A failed start is said and
  the round stays switched. So a lamp updated to a build with `recover`
  watches from that round.
- **Said:** the journal (`pai-setup-recover`) says when it opens and why,
  each retry, and when recovery ends; once a run, when a setup run that
  went quiet holds the retry no more, `a setup run took no step for 10 min:
  it holds the saved network's retry no more (N phone(s) on the hotspot)`,
  counts only, never a network's name or a phone's address (#8484); pai-cloud's `system.info` says
  `"recovery": true` while it runs with its switch on, so the app names the
  hotspot only to a lamp that will open one (Fourteen's ecm-sds-mobile#50).
- **Spoken** (#3743, the words agreed with Sixth): as the hotspot first opens
  for a loss, `recover` asks the voice's say service for the recording
  `wifi_recovering`, "I can't reach my Wi-Fi, so I've opened setup. I'll
  keep trying it, or set my Wi-Fi again in the app." (`recover::SAY_OPENED`).
  It names no control and sends nobody to the reset, and says that the lamp
  keeps trying its saved network by itself (#8484), as it does every 2 min
  from the hotspot. The English recording in `notices-2026-11-03` still has
  the words before #8484 ("Set my Wi-Fi again in the app." after the first
  sentence) until a release rendered from the new words is pinned
  ([failure-notices.md](failure-notices.md)); a lamp in another language
  says the new words from its speech cache. Once a loss (`Recovery::says_opened`): not at a
  reopening after a failed try of the saved network, nor after a try that
  went back to lost (only slow, or busy; Second's P3 on #4157), and again
  only after the lamp was back online. The voice stays up while the hotspot is open, as
  `recover` stops no unit. With no network there is no model, so it is the
  recording only, never words. One the voice doesn't hold (`not_provisioned`
  until its notices release, [failure-notices.md](failure-notices.md)) is
  journalled and the hotspot opens all the same.
  **Not played** (refused: the lamp speaking or listening, a higher say, the
  voice not up yet; or no say service), it is journalled and asked again at
  a later look, 5 s, then 15 s, then 35 s after the first ask
  (`recover::SAY_AGAIN_FIRST_MS`, the wait doubling), never past the ask's
  60 s `expires_in_ms` from the first (`SAY_AGAIN_WITHIN_MS`), and only while
  the hotspot is open: not during a try of the saved network, nor once the
  lamp is online, nor while a setup run on its page (or a Wi-Fi change) is
  in progress, the person already setting the network; it stays due for the
  next look that is not (`Recovery::not_played`, `Recovery::says_again`,
  `Recovery::says_line`, `recover::say_line`, #5550). Played (begun, or
  waiting to be), it keeps `told` for a Wi-Fi change's helper (above).
  The hotspot is never held for it: each ask waits at most the 2 s of the
  answer, after the hotspot opened. A missing recording is asked again too,
  three more journal lines.

Not shown on a lamp: the check is a lamp with its person, the router's SSID
changed, the hotspot open within 2 minutes, the app setting the new network,
and the voice back.


## Setting the Wi-Fi again: the pinhole's short press

With `PAI_RESET_OPENS_SETUP=on` (on in the product's `pai-controls`,
`pai-voice` and `pai-setup-reset` units) and recovery's `recover` running,
the reset pinhole pressed 1 s and let go before 4 s opens setup's hotspot and
page on a set-up lamp, nothing wiped, so the app sets a new network (a new
router, a changed password). While it is held, the ring shows setup's soft
white from 1 s to 4 s; from 4 s the reset's red blinks, and from 5 s it stays
lit. Let go between 4 and 5 s, nothing happens; held 5 s or more, it is the
factory reset, as before.

- **Controls** says the release on `controls/touch`: source `reset`,
  gesture `tap`, intent `open_setup`.
- **`pai-setup watch-reset`** takes a valid one (enabled, this boot's clock,
  fresh) and asks `pai-setup recover` for the hotspot with `SIGUSR1`
  (`systemctl kill --kill-whom=main`). It never resets for one. Once it has
  asked, it says "Setup is open. Set my Wi-Fi again in the app."
  (`pai_msgs::SETUP_OPENED`, in the owner's language) from the voice's
  speech cache, as the factory reset says its line, waiting at most 6 s:
  the person hears that the press took (the person's ask on Queue #9075,
  7 Dec). Said or not, the hotspot opens.
- **`recover`** opens it at once, says no line of its own, and holds it 10 min with no
  phone on it (a phone or a setup run holds it as for a loss) before trying
  the saved network. A setup run there that joins a network ends it. Kept on
  trying, a try that does not join goes back to trying the saved network,
  never to the hotspot. A press while setup or a Wi-Fi change has the radio,
  or while the hotspot is open already, is passed over.

## After a setup from the Autonomous app

A checklist to run on the lamp once its setup from the app has finished (the
first builder on #705, 18 Oct), read from the product's own settings
(`crates/setup/fixtures/serve-own-page.json`, which install writes as
`/etc/pai/setup/serve.json`) and units. **Read each file as present or
missing, with its mode and owner, never its contents:** several hold the
person's key or the account's password.

```sh
for f in /var/lib/pai-setup/done /etc/pai/voice/credential \
         /etc/pai/policy/jev.key /etc/pai/person/name \
         /etc/localtime /etc/timezone /etc/pai/zone.env \
         /etc/pai/setup/language \
         /etc/pai/setup/backend.json /etc/pai/setup/reports.json \
         /etc/wpa_supplicant/wpa_supplicant-wlan0.conf; do
  sudo stat -c '%a %U %n' "$f" 2>/dev/null || echo "missing $f"
done
readlink /etc/localtime
```

**What setup writes, and what a 5 s reset does with it:**

| Path | After setup | After a reset |
|---|---|---|
| `/var/lib/pai-setup/done` (the marker) | present, written last | removed (the plan's `marker`) |
| `/etc/pai/voice/credential` (the voice's key) | 600 root | wiped |
| `/etc/pai/policy/jev.key` (the Policy's key) | 600 root | wiped |
| `/etc/pai/person/name` (the name typed) | 600 root, when a name was typed | wiped |
| `/etc/pai/person/place` (the owner's place from the app, #4333) | absent; 600 root once the app sets one with `PAI_OWNER_PLACE=on` | wiped |
| `/etc/pai/person` (the folder of the name and the place) | as install or setup made it | emptied whole, a half-written copy beside them too, and kept with its owner and mode (#7771) |
| `/etc/localtime` | a link to the phone's zone under `/usr/share/zoneinfo`, **when the request carried a zone the lamp's zone data has**; else as install left it | kept (decided on #806, 17 Oct 23:39) |
| `/etc/timezone` | the phone's zone, on the same condition | kept |
| `/etc/pai/zone.env` | `PAI_ZONE` and today's offset, 644, on the same condition and only for a zone the parts' own zone data has too; else as install wrote it | kept |
| `/etc/pai/setup/language` (the owner's language, #4473) | one code, 644 root, when the request named one the lamp speaks; else absent (English) | kept, as the zone, and with it the voice's `/var/lib/pai/voice/language-said`, so the first start after a reset announces no change, and `/var/lib/pai/voice/language-asked` (the out-loud changes' send times, numbers only, #10737) |
| `/etc/pai/setup/backend.json` (the app's link) | 600 root, **only when the app's request carried a whole link** | wiped |
| `/etc/pai/setup/reports.json` (the answer on reports, #1683) | 644 root, at every setup, a no included, unless the write failed | wiped |
| `/etc/pai/setup/wifi-setup.json` (Wi-Fi joins counted, #6256 F8) | 644 root if present. Setup currently skips this write | wiped |
| `/etc/pai/setup/display-name` (the lamp's name in the app, #1959) | not written by setup; 644 root after a `device.rename` from the app | wiped |
| `/etc/pai/setup/voice`, `/etc/pai/setup/character` and `/etc/pai/setup/energy` (the owner's chosen voice, character words and their energy, #5394, #6893) | not written by setup; 644 root after the app's `voice.set` or `character.set` with `PAI_CHOSEN_VOICE=on` | wiped: the default voice and no character words again ([chosen-voice.md](chosen-voice.md)) |
| `/etc/pai/voice/own` (the person's own keys, #2094) | absent; with `PAI_OWN_KEYS=on` (on in the product, #8367), a 700 root folder with each key that worked when checked, 600 | wiped |
| `/etc/systemd/system/pai-control.service.d/developer.conf` (the owner's developer setting, `control.set`, docs/control.md) | absent by default (On), 644 root for an explicit choice | wiped |
| `/etc/systemd/system/pai-control.service.d/agent.conf` (the owner's local agent switch, `control.set_agent`, docs/control.md) | absent; 644 root while the local agent is on in the app | wiped |
| `/etc/systemd/system/pai-peek.service.d/monitor.conf` (the owner's dev monitor, `monitor.set`, #5883, docs/peek.md) | absent; 644 root while the dev monitor is on in the app | wiped |
| `/etc/lampOS/setup/auto-update-off` (the owner's Auto update turned off, `update.auto`, #8769, docs/updates.md) | absent; 644 root while Auto update is off in the app | wiped |
| `/etc/systemd/system/pai-cmedia-speaker.service.d/zzz-loudness-boost.conf` (the owner's Loudness boost, `speaker_boost`) | absent; 644 root while Loudness boost is on | wiped |
| `/etc/pai/setup/quiet-hours` (the owner's quiet hours from the app, `quiet.set`) | absent (off); 644 root, `HH:MM-HH:MM`, while on | wiped |
| `/etc/wpa_supplicant/wpa_supplicant-wlan0.conf` | 600 root | wiped |

Setup saves them in this order: the name, the zone, the language, the backend's link, the
answer on reports, the key, the person's own keys, then the marker. So a marker means all the others were written, but
the backend's link, the answer on reports and the own keys: those are best effort, and a marker with no
`backend.json` is what a failed write leaves (its journal line is below). The
reset plan (`reset-plan-product.json`) also wipes the person's stores
(memory, faces, a labelled session's face reads (`seems.log`) and the glance log (`glance.log`), tasks and Harness's sign-in, schedule, the Policy's and
`pai-cloud`'s folders, the voice's sessions). It also empties
`/var/lib/pai-skills-state` (including daily routine claims) and
`/var/lib/pai-output-caps` (durable light and volume restrictions), even
when those features are switched off. These stores belong to the previous
owner; the private service directories remain for the next start. The zone
and the language are the setup settings it keeps. The installed plan comes from
`crates/setup/fixtures/reset-plan-product.json`; its wipe list matches the
keeper example in `reset-plan-example.json`. It follows the build (#806):
each install, and each update round with `LAMP_UPDATE_APPLY=on`, writes the
build's over any plan the lamp has, the old one kept in lamp-update's
records, so a store a later build adds is wiped by a lamp set up earlier.
A lamp with no plan gets none (docs/updates.md, "Setup's reset plan").

**The units the marker starts.** `pai-setup-done.path` starts
`pai.target` once the marker exists. Every part that is `PartOf` it waits
for the marker (`ConditionPathExists=/var/lib/pai-setup/done`): actions,
add-ons, air and its clock, body, cloud, controls, ears, expression, eyes,
health, memory, mood, name, policy, schedule, the self-test's timer, the
reset's watcher, skills, tasks and voice, and the change, keys and Wi-Fi
helpers' sockets. `pai-setup` itself stops being started once the
marker is there; `lamp-update` and `pai-records` don't wait for it.

**The parts a target already up leaves behind (`pai_setup::parts`).** When
`pai.target` is already active as the marker comes, the path's start of
it does nothing, so its `Wants=` are not pulled in again. A part its own
condition skipped at boot, before the marker was there, then stayed dead
until the next reboot. A tester's lamp showed it with `pai-services`: it
was skipped at boot by `ConditionPathExists=/var/lib/pai-setup/done`, the
path fired when setup finished, and the part stayed dead for five days,
until an update round restarted it. The app showed accounts linked, and the
links went nowhere. So, just after the marker is written, setup
(`Save::start_parts`, only on a first setup, never in recovery's
network-only run) does three things:

1. It reads what the target wants (`systemctl show --property=Wants --value
   -- pai.target`). Those are the units enabled into it.
2. It reads how each of them and the target are (`systemctl show
   --property=Id,ActiveState,Type`).
3. If the target is active, it starts each wanted unit that is `inactive`,
   is not a template, and whose `Type=` is not `oneshot`, with `systemctl
   start --no-block -- <unit>`. `pai-services.service` goes first.

Each start writes one log line: `started <unit>, which pai.target wants
and was not running`, or `<unit> could not be started (…); it starts at the
next boot`. A running part is never restarted. A failed part is left, and so
is a one-shot, which reads as inactive once it has run and would run again.
When the target is not active, the path's start of it pulls in every part,
and nothing more is done. The two reads are bounded at 5 s each, and each
start returns once systemd has the job (5 s at most). None of it fails setup.

```sh
systemctl is-active pai.target pai-voice pai-setup-reset pai-policy
systemctl is-active pai-setup        # active for up to 10 minutes after setup, so the page can follow the lamp; inactive after that
systemctl status pai-cloud --no-pager -n 3
```

**`pai-cloud` is on in the product (#1815).** It is enabled and starts
with the target once the marker, `backend.json`, the voice's credential and
`/var/lib/lampos-update/state.json` all exist. Its unit carries
`PAI_CLOUD=on` and stops V1's `os-server` as it starts, so on a lamp set up
from the app the journal says `online on the broker …` straight after
setup, and again after a reboot. A lamp masked to keep it off
(`systemctl mask pai-cloud`) shows it masked. A lamp set up under V1, with no
`backend.json`, shows it skipped by its conditions, and its `os-server` is
left running. Don't paste the address. A failing 15 s ping says
`the backend's ping fails: …`, once for each new reason, and `the backend's
ping answers again` when it comes back.

**The setup journal, one line for each step** (`journalctl -u pai-setup -b`;
the board keeps its journal in RAM, so read it before a reboot, or follow it
live):

| Step | Line |
|---|---|
| The radio looked before the hotspot | `pai-setup: N networks seen before the hotspot, in M ms`, or `… no networks seen …` |
| The hotspot is up | `pai-setup: the lamp's hotspot is up; answering on 0.0.0.0:80` |
| The app's request named a link that can't be kept | `pai-setup: the request named a backend link, but <fields> … missing or not valid; setup goes on without it` (field names only) |
| The link couldn't be written | `pai-setup: the backend's link could not be saved (…); setup goes on without it` |
| The run ended | `pai-setup: run N ended Connected`, or `… ended Failed: …` with the reason |
| Already set up, at a later boot | no line from `pai-setup`: systemd skips its start for `ConditionPathExists=!/var/lib/pai-setup/done`, and `journalctl -u pai-setup -b` shows only systemd's own line saying so. (`this lamp is already set up; nothing to serve` is printed only when it is run by hand.) |

Then the voice, once the target is up: `journalctl -u pai-voice -b | grep
"person's name"` gives `the person's name from /etc/pai/person/name is used
(N characters)`, or `the person's name is not used: …` when the file can't be
read. With no name typed there is no file, and the voice says nothing of it.
It never prints the name.

## Units

`crates/setup/units/` holds the two units, for the image (#811) and the
keeper's release to carry; `BUILD` stands for the build's directory.
`pai-setup.service` is started by the keeper alone, when the marker is
missing, and is never part of `pai.target`. `pai-setup-reset.service` is
part of `pai.target`: it watches for the reset while the lamp runs. Both run
as root: the radio scripts, wpa_supplicant's file, `/etc/localtime` and nginx
for the first; the person's stores, which belong to several parts, the keeper's
stop and the reboot for the second.

## Open questions (asked on #806)

1. Where does a home lamp's voice credential come from? **Answered** (the
   owner, 2026-10-16 16:13, replacing the first builder's 12:36): the user's
   key, posted down to setup as in V1; a reset wipes it.
2. Is `key.pub` put in the image at the factory (proposed), not by setup?

## Not shown

The V1 behaviour above is read from source and V1's own documentation, not
measured. V2's own setup has run on lamps since this page was first
written (15 Oct): lamp-06c1 with its person and a phone (16 Oct, "First
run" above), and the ten customer lamps, each set up through the app on
Wi-Fi by the hardware team before it was reset and packed (the lead,
#1711, 30 Oct). What a section still lacks on a lamp, it says itself ("Not
shown on a lamp: …").
