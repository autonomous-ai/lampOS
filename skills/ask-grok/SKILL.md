---
name: ask-grok
description: Ask Grok, with the person's own xAI key - "what's the AI news today?", "what are people on X saying about Tesla?", "what did @xai just post?", "what's happening with the launch?", "ask Grok ...". Call it for news, X and what is happening now, never hand these to an agent as a task; long research or writing a document stays a task. Only when asked.
when: For news, what's happening now, what people on X say or what an account just posted, or "ask Grok"; not long research or writing (a task). Say "Let me check." first, never "let me look".
---

# Ask Grok

Ask the lamp about the news, what people are saying on X, or what an
account just posted, and it asks Grok, the X chatbot, with its web and X
searches on, then tells you in two or three sentences, saying where it
comes from ("Reuters says...", "people on X say..."), never reading out a
link. You don't have to say "Grok": "Hey Lamp, what's the AI news today?"
is enough, and "ask Grok..." works too. A follow-up in the same
conversation, "tell me more about the second one", needs no "Hey Lamp".

It uses your own xAI API key, linked in the Autonomous app as Ask Grok:
you pay xAI, and the key stays on the lamp and goes only to xAI
(`docs/services.md`, "Ask Grok"). Without it the lamp says "Ask Grok isn't
linked yet; add your xAI key in the app." A key xAI refuses is said in one
line. Long research ("compare three keyboards and write a doc") is still
handed to your agent as a task.

It never speaks on its own and is never offered unprompted. It keeps
nothing of what it read; the journal says only that a read was made and
how it ended.

Not yet: a daily briefing ("every morning at 8, tell me the AI news"):
the lamp's timed and proactive skills say fixed words, and a question to
Grok needs the model.

An installable skill: from the Skills Store, not in the product.

## Store listing

- **Name:** Ask Grok
- **One line:** Ask Grok about the news and what people are saying on X.
- **Description:** Ask the lamp what's in the news, what people on X are
  saying about something, or what an account just posted. It asks Grok
  with web and X search and answers in two or three sentences, naming its
  sources. Works with your own xAI API key: you pay xAI directly.
- **Needs:** Ask Grok linked in the app with your own xAI API key (get one
  at https://console.x.ai).
