// The simulator relay and the robot bus share this local tap. Nothing here
// opens a device or publishes sound. A zero rate clears a cancelled line.
export type Source = 'mic' | 'speaker';
type Sink = (source: Source, samples: Float32Array, rate: number) => void;
let sink: Sink | undefined;
export function setReplaySink(next?: Sink) { sink = next; }
export function replayAudio(source: Source, samples: Float32Array, rate: number) {
  sink?.(source,samples,rate);
}
