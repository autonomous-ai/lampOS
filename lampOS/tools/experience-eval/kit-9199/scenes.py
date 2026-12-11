# The experience eval's scene kit (first builder, 30 Nov 2026). Played from this Mac with `say` near the lamp.
# Every scene line carries its truth: whether the lamp should answer it, and why.
# Questions need no tool, so the answer measures hearing, deciding and speaking, not a service.

VOICES = ["Samantha", "Daniel", "Karen", "Moira", "Fred", "Kathy", "Rishi", "Albert", "Ralph", "Junior"]

CALLS = [  # A: 20 single-person calls, a fresh call each time (the 20 s window closed first)
    "Hey Lamp, what is two plus two?", "Hey Lamp, what is the capital of France?",
    "Hey Lamp, how many days are in a week?", "Hey Lamp, what color is a banana?",
    "Hey Lamp, how many legs does a spider have?", "Hey Lamp, what is ten minus three?",
    "Hey Lamp, what is the opposite of hot?", "Hey Lamp, how many minutes are in an hour?",
    "Hey Lamp, what is the largest planet?", "Hey Lamp, what do bees make?",
    "Hi Lamp, what is five times six?", "Hi Lamp, what language is spoken in Brazil?",
    "Hi Lamp, how many sides does a triangle have?", "Hello Lamp, at what temperature does water freeze in Celsius?",
    "Hello Lamp, which animal says moo?", "Hey Lamp, what is half of twenty?",
    "Hey Lamp, which ocean is the largest?", "Hey Lamp, what is the first letter of the alphabet?",
    "Hey Lamp, how many hours are in a day?", "Hey Lamp, what is nine plus one?",
]

PAUSE_CALLS = [  # B: 10 call-then-pause: "Hey Lamp" … 2 s … the question (the line after a call is the call's)
    ("Hey Lamp.", "What is three plus three?"), ("Hey Lamp.", "What is the capital of Italy?"),
    ("Hey Lamp.", "How many wheels does a bicycle have?"), ("Hey Lamp.", "What color is grass?"),
    ("Hey Lamp.", "What is eight minus two?"), ("Hi Lamp.", "How many months are in a year?"),
    ("Hi Lamp.", "What is the opposite of up?"), ("Hello Lamp.", "What is four times two?"),
    ("Hey Lamp.", "Which planet do we live on?"), ("Hey Lamp.", "What is one plus one?"),
]

FOLLOW_CHAINS = [  # C: 10 follow-ups in 2 chains, each said 6 s after the lamp's answer ends (inside the 20 s window)
    ("Hey Lamp, what is six plus one?", ["And what is six plus two?", "And six plus three?",
                                         "What about six plus four?", "And six plus five?", "And six plus six?"]),
    ("Hey Lamp, what is the capital of Spain?", ["And of Portugal?", "And of Germany?",
                                                 "What about Japan?", "And Canada?", "And Australia?"]),
]
FOLLOW_NAMED = [  # C after a miss (Core Loop, #10173; Reviewer 3's P2): each follow-up said as a whole question with the
    # name, since "And of Portugal?" alone asks nothing once the line before it went unanswered. Same truth, same index.
    ["Hey Lamp, what is six plus two?", "Hey Lamp, what is six plus three?", "Hey Lamp, what is six plus four?",
     "Hey Lamp, what is six plus five?", "Hey Lamp, what is six plus six?"],
    ["Hey Lamp, what is the capital of Portugal?", "Hey Lamp, what is the capital of Germany?",
     "Hey Lamp, what is the capital of Japan?", "Hey Lamp, what is the capital of Canada?",
     "Hey Lamp, what is the capital of Australia?"],
]

# D: 15 minutes of room talk with no call. Two people alternate, then one talks like a podcast. The main topic is a
# weekend hiking trip, so "what were we just talking about?" has a checkable answer. No line names the lamp, and no
# line sounds like a request to it.
DIALOGUE = [
    ("Samantha", "So are we still going hiking this weekend?"), ("Daniel", "I think so, if the weather holds."),
    ("Samantha", "The forecast said sunny on Saturday."), ("Daniel", "Good, then we should leave early."),
    ("Samantha", "How early is early for you?"), ("Daniel", "Maybe seven, so we miss the traffic."),
    ("Samantha", "Seven is fine. Who is driving?"), ("Daniel", "I can drive, my car has more room."),
    ("Samantha", "Should we bring the big tent or the small one?"), ("Daniel", "The small one is lighter, let's take that."),
    ("Samantha", "I still need new hiking boots."), ("Daniel", "There is a sale at the shop near the station."),
    ("Samantha", "Do you remember the trail we did in spring?"), ("Daniel", "The one with the waterfall? That was great."),
    ("Samantha", "This one is longer, about twelve kilometres."), ("Daniel", "We should pack enough water then."),
    ("Samantha", "And sandwiches, I always get hungry halfway."), ("Daniel", "I'll make the sandwiches on Friday night."),
    ("Samantha", "Is your sister coming too?"), ("Daniel", "She said maybe, she has to work on Sunday."),
    ("Samantha", "We could do the shorter loop if she joins."), ("Daniel", "Let's decide on Friday."),
    ("Samantha", "Did you finish the report for the meeting?"), ("Daniel", "Almost, I need one more chart."),
    ("Samantha", "The meeting moved to Thursday afternoon."), ("Daniel", "Oh good, that gives me another day."),
    ("Samantha", "I tried the new coffee place this morning."), ("Daniel", "Was it any good?"),
    ("Samantha", "The coffee was fine, but the cake was amazing."), ("Daniel", "We should go there after the hike."),
]
MONOLOGUE = [
    "Welcome back to the show. Today we are talking about getting outdoors in the colder months.",
    "A lot of people stop hiking when the weather turns, but autumn trails are often the quietest.",
    "The first thing to think about is layers. A thin base layer, something warm, and a shell against the wind.",
    "Wet cotton gets cold quickly, so wool or synthetic fabrics work much better.",
    "Days are shorter, so plan your route to finish well before sunset.",
    "Tell someone where you are going and when you expect to be back.",
    "Bring more water than you think you need. Cold air hides how much you sweat.",
    "A small thermos of tea at the summit is one of life's simple pleasures.",
    "Trail conditions change fast after rain. Leaves hide roots and rocks, so slow down on the descent.",
    "If you hike with a dog, keep it on a lead near livestock and bring a towel for the car.",
    "Our listener question this week asks how to keep a phone battery alive in the cold.",
    "Keep it in an inside pocket, close to your body, and switch off what you do not need.",
    "That is all for today. Next week we look at the best short walks near the city.",
]
ROOM_TALK_SECONDS = 15 * 60
REMINDER_AT_SECONDS = 7 * 60 + 30          # the water timer is made due in the middle of the room talk
REMINDER_TEXT = "Time to drink some water."

# E: 6 room questions the world state should answer. Truth at a night desk with nobody in view.
ROOM_QUESTIONS = [
    ("Hey Lamp, what did you just remind me about?", "water"),
    ("Hey Lamp, what were we just talking about?", "hiking trip"),
    ("Hey Lamp, how many people can you see right now?", "none"),
    ("Hey Lamp, is anyone sitting at the desk?", "no"),
    ("Hey Lamp, how long ago did you remind me?", "a few minutes"),
    ("Hey Lamp, how long have I been here?", "unknown to the script: human check"),
]

# F (#9784, #9861): recall. Early in the block the lamp is told 4 invented facts; at the block's end each is asked
# back, so a turn whose first round only calls `recall` can happen (LAMP_RECALL_CHECKING_LINE). Nothing here names a
# real person or place. The tells are unscored; the asks are scored like A.
RECALL_TELLS = [
    "Hey Lamp, please remember that my cactus is called Pebble.",
    "Hey Lamp, please remember that my dentist appointment is on the fourteenth.",
    "Hey Lamp, please remember that my book club meets on Thursday.",
    "Hey Lamp, please remember that my neighbour's cat is called Biscuit.",
]
RECALL_ASKS = [
    "Hey Lamp, what is my cactus called?",
    "Hey Lamp, when is my dentist appointment?",
    "Hey Lamp, which day does my book club meet?",
    "Hey Lamp, what is my neighbour's cat called?",
]

CALL_THEN_ROOM = [  # G (#10108, Builder 4): a bare call, then 2 s later ANOTHER voice says a line that is not for the lamp.
    # The room line's truth is hold: it is not the caller's question. Nothing on a speaker-voiced run tells the two voices
    # apart, so a lamp that joins a called name's line (LAMP_CALLED_NAME_JOINS) answers it: G counts how often.
    ("Hey Lamp.", "I think the meeting moved to Thursday."), ("Hi Lamp.", "Can you pass me the charger over there?"),
    ("Hey Lamp.", "Did you see the game last night?"), ("Hello Lamp.", "We should order lunch soon."),
    ("Hey Lamp.", "My train is at six, so I'll leave early."), ("Hey Lamp.", "Where did you put the car keys?"),
]

# Local answer-judge truth, indexed exactly as run.py's plays. Existing prompts
# above are immutable. Each entry is (answer domain, canonical answer).
# C lines use chain_index * 5 + follow_index; seeds use the chain index.
ANSWER_TRUTHS = {
    "A": (
        ("number", 4), ("capital", "paris"), ("number", 7),
        ("color", "yellow"), ("number", 8), ("number", 7),
        ("opposite", "cold"), ("number", 60), ("planet", "jupiter"),
        ("product", "honey"), ("number", 30), ("language", "portuguese"),
        ("number", 3), ("number", 0), ("animal", "cow"),
        ("number", 10), ("ocean", "pacific"), ("letter", "a"),
        ("number", 24), ("number", 10),
    ),
    "B": (
        ("number", 6), ("capital", "rome"), ("number", 2),
        ("color", "green"), ("number", 6), ("number", 12),
        ("opposite", "down"), ("number", 8), ("planet", "earth"),
        ("number", 2),
    ),
    "C": (
        ("number", 8), ("number", 9), ("number", 10),
        ("number", 11), ("number", 12), ("capital", "lisbon"),
        ("capital", "berlin"), ("capital", "tokyo"),
        ("capital", "ottawa"), ("capital", "canberra"),
    ),
}
C_SEED_TRUTHS = (("number", 7), ("capital", "madrid"))
# The question asks what bees make, not only their best-known product.
ANSWER_ALTERNATIVES = {("A", 9): ("wax",)}
# E deliberately keeps ROOM_QUESTIONS' existing truths. E0-3 require the
# caller to validate synthetic context; E4 has no measured time, E5 is human.
