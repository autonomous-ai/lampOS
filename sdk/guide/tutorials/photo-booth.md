# Your robot runs the photo booth

At a party the robot is the cameraman. It counts everyone in with its ring,
flashes, waits until nobody is blinking and sends the photo to whoever asks.

1. **Open the room.** With `pai sim --background` running, open `pai mirror`,
   click the room name and pick **Photo booth** (or `pai sim scene photo-booth`).

2. **Group photo.** Open **Moments**, choose **Group photo** and press
   **Watch the example**. Three friends step up and ask for a picture. The robot
   says three, two, one with a warm glow, flashes white (`pai.light("white", 5, 0.5)`)
   and publishes `photo/take`.

3. **Your program.** Press **Starter code**, save it and run it, then press
   **Try my program**. Try a slower count, a different flash colour or a little
   `laugh` gesture after the shot.

4. **Wait for every smile.** The camera reports `photo/faces` as
   `{people, smiling}`. Ask for a smile when people arrive, and take the photo
   only once `smiling` equals `people`. A photo taken too early misses that goal.

5. **Share it.** Sam asks to send the photo to Mia and Leo. Publish one
   `messages/send` to each of them, nobody else, and say it's sent.

On a real robot, `photo/take` goes to the camera program, `photo/faces` comes
from a face model reading `camera/jpeg`, and `messages/send` goes to your chat
app. Make your own party moment by copying `sdk/scenes/photo-booth.json`.
