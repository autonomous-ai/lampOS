# Calling a bus service

[Tiếng Việt](vi/bus-services_vi.md)

For one release, service and action clients and servers accept both
`lamp_msgs/Name` and `pai_msgs/Name`. Both use the same `pai_msgs` declarations,
including action status. The caller checks and payloads stay the same.

Use `pai_bus::service` for a short request with one answer. For example,
`memory/recall` with type stem `pai_msgs/Recall` declares two version 1
events, `memory/recall/request` of type `pai_msgs/RecallRequest` and
`memory/recall/reply` of type `pai_msgs/RecallReply`. Each datagram,
including the header, fits in 60,000 bytes. Refer to media by topic and seq.

Service names require at least two topic tokens, such as `part/verb` or
`voice/say/goal`. The type stem must be directly in `pai_msgs`.

- Bind once with `Server::bind` and a list of `Writer::new(unit, user)`.
  Linux supplies the sender's pid and uid on each request. The unit comes
  from its cgroup. Both unit and uid must match before replay or dispatch.
  Host tests can use `bind_for_test` with the dev-only `test-seam` feature.
- Poll the server with `AsFd`. Each `recv(Duration::ZERO)` consumes at most
  one datagram. A refusal, replay, expired or invalid request returns
  `None`. Keep the request until `reply(request, result)` on the same server.
- Create a `Client::new` and call `call(call_id, &body, limit)`. Use whole
  milliseconds. A missing server returns `NotConnected`. A full queue gets
  three retries after 1, 2 and 4 ms within the deadline, then `WouldBlock`.
  A timeout leaves the outcome unknown. Retry a write with the same nonempty
  id. The reply's `to` matches the request's source, boot and seq.
- `call_while(call_id, &body, limit, keep)` gives a call up once `keep` is
  false, read every 20 ms (`KEEP_EVERY`): `Interrupted`, and the client
  free at once. The server is not told; the next call passes its late
  answer over.
- Each server retains the last 128 outcomes by unit, uid and call_id in
  memory. Eviction or restart ends replay protection. Persistent writes
  needing longer protection must store their ids. At most 64 calls may be
  outstanding. The last four waiting addresses per call receive the answer.

## Private data

Use `Server::bind_private` and `Client::new_private` together for personal
data. The server must own the request's `subs` directory. It sets mode
0750, retaining setgid. The group can send to `service.sock`. Requests
skip all observers. The server connects to the reply socket named by the
kernel pid and request boot and checks the socket owner's uid. Only
`<name>/done` broadcasts the service, unit, status, payload sizes and elapsed
microseconds. Trust the bus directory administrators and processes sharing
the service accounts. Ordinary services are observable.

After a successful forget on any transport call `clear_replies()` on the
recall server before accepting further work. This discards cached outcomes
and invalidates pending handles. It cannot withdraw answers already sent.
Leave write deduplication intact on remember and forget.

A read service that keeps some requests for a later answer (a wait for a
change) calls `forget_kept()` instead. It discards the cached outcomes and
keeps the pending handles valid. The eyes' `eyes/who` calls it after each
turn's answers.

## Root by hand

`Writer::by_hand()` in a server's list admits root in a login session, a
person's root shell (`sudo` over ssh). The kernel names root and no unit,
and the caller's cgroup, read as the call arrives, is exactly
`/user.slice/user-N.slice/session-M.scope` (`caller::login_session`). It
suits a tool run by hand, such as the eyes' `eyes/who`. A subscriber's
writer list never admits it. A test names such a caller by the unit
`service::TEST_BY_HAND`.

## A developer's own user

`Writer::same_user()` admits any process of the user the server runs as,
whatever its unit: for a developer's stand-in alone, such as the
simulator's eyes, never a product service. On Linux the kernel names the
uid. Off Linux, where it names nobody, a private server that lists it takes
the caller its reply socket names, owned by the same user: compiled only
off Linux (`service::GUESSES_SAME_USER_CALLERS`, bus.md "On a developer's
machine").
