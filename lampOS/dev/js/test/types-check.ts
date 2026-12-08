// Compiled with tsc --noEmit in CI, never run: the generated types say what a program may write.
import * as lamp from "lampos-kit";

async function main(): Promise<void> {
  const conn: lamp.Lamp = await lamp.connect("127.0.0.1:8765");
  const presence = await lamp.api.topics.room_presence.latest();
  if (presence !== null) {
    const someone: boolean = presence.someone;
    void someone;
  }
  const tracked = await lamp.api.topics.humans_faces_tracked.latest();
  if (tracked) {
    const captureUs: number | null | undefined = tracked.frame_capture_monotonic_us;
    const legacy: typeof tracked = { faces: tracked.faces };
    void [captureUs, legacy];
  }
  const said = await lamp.api.services.voice_say.call({ text: "Hello" });
  const outcome: string | undefined = said.outcome;
  void outcome;
  for await (const joints of lamp.api.topics.body_joint_states.listen({ seconds: 1 })) {
    const names: string[] = joints.name;
    void names;
  }
  // @ts-expect-error voice/say's text is a string
  await lamp.api.services.voice_say.call({ text: 3 });
  conn.close();
}
void main;
