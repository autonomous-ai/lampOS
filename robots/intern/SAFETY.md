---
schema: autonomous.safety.v1
---

# Autonomous Intern safety

These are acceptance criteria for the port. The profile alone cannot enforce them.

- Keep the person's mute setting through restarts and migration. If the prior
  setting is unknown, start muted. Capture must stop when permission expires.
- Get permission before using the camera. Check that withdrawing permission
  closes it. A camera fault must never be answered with a stale view.
- Keep private messages, credentials and overheard speech out of spoken replies.
  A sound in the room gives no authority to run a task.
- Confirm the recipient and scope before sending sensitive material. If delivery
  is uncertain, check the existing task before retrying.
- Keep unverified outputs disabled. Never rely on the tip light to indicate privacy.
