# Find your way around Mirror

Mirror shows your robot, what it senses and how it responds to your code.
Start with a simulated room. You can try it without a webcam or microphone.

1. **Open the simulator.** With the [Python kit](../python-setup.md) installed, run
   `pai sim --background`, then `pai mirror`. A green dot beside the robot’s name
   means Mirror is connected. Hover over the name to check the address.
2. **Look around.** Drag the scene to orbit and scroll to zoom. Open **Learn → Parts**
   to identify the robot’s parts. Click its name to change its appearance in **Customize**
   ([Make your robot yours](make-it-yours.md)).
3. **Try a response.** In a second terminal connected to the same simulator, run
   `pai say "Hello, world"`. Look for an amber **Said** line in **Say**.
   Blue lines in **Hear** show what the robot heard. The speaker icon mutes playback.
4. **Run a challenge.** Click the room name at the top and choose **Home office · Morning**.
   Open **Moments** and pick **Focus timer**. Follow [Your first moment](your-first-moment.md)
   to run the Python example and tick off the goals.

## Explore the senses

Open **See** for the camera and **Body** for the current joint angles and light.
Open **Touch**, then click the simulated robot’s head to see a pet. In **Learn**,
try **Stuffy air** and **Fresh air** and watch CO₂ change in **Feel** beside
particles, temperature and humidity. Only supported senses appear.

## Use your computer’s camera and microphone

Choose **LIVE** in the room gallery on the local simulator. The red badge means
the room uses this computer’s devices. The camera and microphone icons control
which inputs are enabled. The browser asks for permission when needed.
Programs connected to the simulator can read webcam images on `camera/jpeg`.

**T** hides the panels and leaves capture running. The red badge stays visible.
Switch to a simulated room to release both inputs.
Reloading also opens a simulated room.

## Watch a physical robot

On the same network, open **☰ → Robot address** in your local Mirror, enter
the robot’s address (for example, `my-robot.local:8765`) and press Enter.
You can also append `?robot=my-robot.local:8765` to the local Mirror URL.

The studio shows the robot’s actual pose. **See** uses its camera, **Hear**
shows its microphone level, and **Say** follows speech on its speaker.
**Body** lists the joint angles and light. This view has no room picker,
Moments or recording controls. It never requests your computer’s camera or microphone.

## Make space

Click a pane title to fold it. Drag the title to either side, or focus it and
press **Alt + an arrow key**. Use **☰ → Reset layout** to restore the starting
arrangement. Press **F** for full screen and **Esc** to leave.
