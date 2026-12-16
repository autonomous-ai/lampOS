// Compiled with tsc --noEmit in CI, never run: the generated types say what a program may write.
import * as pai from "@autonomous-ai/physical-ai";

async function main(): Promise<void> {
  const conn: pai.Robot = await pai.connect("127.0.0.1:8765");
  const current: pai.Robot = pai.theRobot();
  const error: pai.RobotError = new pai.NotConnected("closed");
  void [current, error];
  const presence = await pai.api.topics.room_presence.latest();
  if (presence !== null) {
    const someone: boolean = presence.someone;
    void someone;
  }
  const call = await pai.api.topics.memory_forget_calls.latest();
  if (call !== null) {
    const result: 0 | 1 | 2 | 3 = call.result;
    void result;
  }
  const said = await pai.api.services.voice_say.call({ text: "Hello" });
  const outcome: string | undefined = said.outcome;
  void outcome;
  for await (const joints of pai.api.topics.body_joint_states.listen({ seconds: 1 })) {
    const names: string[] = joints.name;
    void names;
  }
  // @ts-expect-error voice/say's text is a string
  await pai.api.services.voice_say.call({ text: 3 });
  conn.close();
}
void main;
