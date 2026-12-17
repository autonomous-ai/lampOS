# People in Mirror's rooms

## Background

Mirror's simulated rooms can hold people. Your robot sees them: in every
simulated room, Mirror renders a 320 x 240 picture from the robot's head
twice a second and publishes it on `camera/jpeg` with `frame_id: "head"`.
Your program reads it exactly as it would read a real robot's camera.

## Before you start

Run `pai sim` and open Mirror with `pai mirror`. Any simulated room works; the
Live room uses this computer's webcam instead.

## 1. Bring in a person

Add `?person=squat` to Mirror's address, for example
`http://127.0.0.1:8765/?person=squat`. A person appears and starts squatting.
Try any of these moves:

| Move | What you see |
|---|---|
| `type`, `write`, `cards`, `read` | at the desk: typing, writing, holding a hand of cards, following a book's lines |
| `squat`, `plank` | a workout: squats every 2.4 s, a plank on the forearms |
| `dance`, `toast`, `gesture` | a party: dancing, raising a glass, talking with hands |
| `cook`, `luggage` | stirring a pot at a counter, walking in with a bag |
| `clap`, `laugh`, `yawn`, `stretch`, `nod` | the upper body and face only: a seated person stays in the chair |
| `wave`, `talk`, `look` | turns to the robot |

## 2. See what the robot sees

Open the Camera pane. It shows the robot's own view of the room, person
included. Save one picture from a program:

```python
import base64
import pai

with pai.connect(timeout=5):
    with pai.listen("camera/jpeg", timeout=5) as frames:
        frame = next(f for f in frames if f.get("frame_id") == "head")
    open("robot-view.jpg", "wb").write(base64.b64decode(frame["data"]))
    print("saved robot-view.jpg")
```

Give that picture to a vision model to count squats, read the cards on the
table or check whether the onion is done.

## 3. People in your own scene

A scene file's people appear in Mirror by themselves. Give each person a spot
`[x, z, facing]` in metres and degrees and a pose such as `sit`, `type`, `drink`
or `wave`. A moment's `walk` step moves them between spots. Put a seated
person's spot on their chair's seat. Add a fourth number for a high seat, for
example `[0.25, 0.72, 190, 0.78]` for a bar stool. A place whose floor isn't
73 cm below the work surface sets `"floor"` in its `place` (the kitchen's is
-0.9).

People come in eight looks: `owner`, `ana`, `ben`, `kim`, `elder`, `young`, `ren` and `teen`.
Add `"appearance": "elder"` to a person to choose one. Without it, `you` is the
owner, common first names get a fitting look, and the others get one picked from their id. A person's `"colour"`
sets their top. Open `/?people=lineup` to see them, or `/?person=read&floor&look=teen` for one.

## 4. For room builders

In a room built on Mirror's office, add people anywhere:

```ts
const friend = await office.addPerson({ at: { x: 1, y: -0.73, z: 0.3 }, facing: -0.4, action: 'toast', look: 'ana', top: '#7a4b3a' });
friend.play('dance');               // any move above
friend.lookAt(robotHeadPosition);   // or null to look ahead again
```

`at` is a spot on the floor in metres. `facing` is a heading in radians, where 0
faces +Z. `top` dyes the person's sweater, so a second or third person looks
different. Each look is one download of 0.7 to 1.2 MB, shared by everyone who wears it
and loaded only when a room asks for that person.
