// The lamp's body, as the lamp's own software has it (the Rust lampOS this folder sits in): its five joints and what
// they may do. Everything here is the body's own, kept in its numbers, so that a move made on this page is one the lamp
// takes:
//   the joints, their order, and a move's frames     crates/body/src/moves.rs (head pitch, head roll, base yaw, shoulder, elbow)
//   a joint's degrees and their signs                docs/control.md, "One convention for every joint's degrees"
//   how far a move may take each joint               moves.rs FARTHEST, CEILING and Reach; crates/body/src/body.rs app_reach_of
//   how fast a joint may be asked to go              moves.rs FASTEST
//   how long a move is, and how it begins and ends   moves.rs check_reach (1.5 to 10 s, from nothing to nothing)
//   how far the body may lean off its base           crates/body/src/cog.rs (22 mm), on deploy/lamp-4ace/lean-first-software.json
//
// A pose here is five numbers: each joint's DEGREES FROM THE POSE A STANDING LAMP IS IN, in a move's own order. All zeros
// is the lamp standing. The signs are the lamp's own (`get body`): the head's pitch is positive up, the base's yaw
// positive to the lamp's own right, and the roll, the shoulder and the elbow positive with more encoder counts (the arm
// rises with more). What the lamp itself is sent is counts (4,096 a turn), which a pose becomes only at the door
// (toCounts): for the head's pitch, up is fewer counts. Nothing here draws or plays; the page and the server both use it.

export const JOINTS = ['pitch', 'roll', 'yaw', 'shoulder', 'elbow'] as const;
export type Joint = (typeof JOINTS)[number];
/** A pose: the five joints' degrees from standing, in JOINTS' order. */
export type Pose = number[];
/** The lamp standing: every move begins and ends here (moves.rs: "it begins and ends at nothing"). */
export const HOME: Pose = [0, 0, 0, 0, 0];

/** Degrees a count: the servos count 4,096 to a turn. */
export const DEG = 360 / 4096;
/** Which way a joint's degrees go against its counts: with them, but for the head's pitch, where up is fewer. */
const WAY = [-1, 1, 1, 1, 1];
/** A pose as the lamp is sent it: whole counts from the standing pose, a move's frame. */
export const toCounts = (pose: Pose): number[] => pose.map((deg, i) => { const count = Math.round((deg * WAY[i]) / DEG); return count === 0 ? 0 : count; });
/** A frame of counts as a pose. */
export const fromCounts = (frame: number[]): Pose => frame.map((count, i) => (count === 0 ? 0 : count * WAY[i] * DEG));

// ------------------------------------------------------------------ how far a move may take each joint
/** How far a move may take each joint from the standing pose on one lamp, in counts, in JOINTS' order: `low` toward
    fewer counts, `high` toward more (moves.rs Reach; for the head's pitch, up is fewer). */
export type Reach = { low: number[]; high: number[] };
/** What any lamp takes today (moves.rs FARTHEST each side; the base's yaw is 250 on a lamp given a `--reach`, and 150
    on one that was not: docs/body.md, "Moves from files"). */
export const TODAY: Reach = { low: [200, 200, 250, 350, 350], high: [200, 200, 250, 350, 350] };
/** What a lamp takes once it is on its own hardware's ranges (`LAMP_BODY_APP_REACH` with the lamp's reach map): 90% of
    each joint's range from the standing pose, each side (moves.rs Reach::of_hardware, body.rs app_reach_of). The numbers
    are the reference lamp's, lamp-75c9. The head and the base are docs/body.md's ("Moves from files": yaw 1,075 down and
    1,127 up, roll 1,032 and 998, pitch 398 up and 1,016 down). The arm is worked out as app_reach_of does it, from its
    window (the way between folded and stood up, and 420 either side: body.rs arm_windows, ARM_WINDOW_MARGIN) with
    lamp-75c9's folded and standing counts (docs/lamp.model.json: 2,076 and 2,045 folded, 2,639 and 2,570 stood up):
    983 and 945 counts toward the fold and 420 past the stand, of which 90%. Another lamp's differ by a few counts.
    Today no lamp gives all of it: the map file has not gone out to lamps, and it does not hold the roll and the yaw yet
    (body.rs app_reach_mapped), so a move made here is fitted to the lamp it is sent to (motion.ts fitted). */
export const WIDE: Reach = { low: [398, 1032, 1075, 884, 850], high: [1016, 998, 1127, 378, 378] };
/** The most the lamp's door lets through for any lamp (moves.rs CEILING): a reach is never past it. */
export const CEILING = [1300, 1300, 1300, 1000, 1000];

const inward = (deg: number) => Math.floor(deg * 10) / 10;
/** A reach as degrees from standing, each joint's least and most, a hair inside it (a tenth of a degree is rounded
    inward), so that a pose inside these never rounds to a count outside the reach. */
export function limitsOf(reach: Reach): Record<Joint, readonly [number, number]> {
  const out = {} as Record<Joint, readonly [number, number]>;
  JOINTS.forEach((joint, i) => {
    const fewer = inward(reach.low[i] * DEG), more = inward(reach.high[i] * DEG);
    out[joint] = WAY[i] > 0 ? [-fewer, more] : [-more, fewer];
  });
  return out;
}
/** What each joint may be asked for on this page: the wide reach. */
export const LIMITS = limitsOf(WIDE);
/** A pose with every joint inside a reach's limits. */
export const clamped = (pose: Pose, limits: Record<Joint, readonly [number, number]> = LIMITS): Pose =>
  pose.map((value, i) => Math.min(limits[JOINTS[i]][1], Math.max(limits[JOINTS[i]][0], value)));

// ------------------------------------------------------------------ how fast, and how long
/** The fastest a move may ask each joint to go, counts a second (moves.rs FASTEST). */
export const FASTEST = [900, 1300, 1000, 800, 800];
/** The same in degrees a second: the head's pitch 79, its roll 114, the base 88, the shoulder and the elbow 70. */
export const FASTEST_DPS = FASTEST.map((counts) => counts * DEG);
/** The fastest any joint may be asked to go (the head's roll): each joint has its own, FASTEST_DPS. */
export const MAX_SPEED = Math.max(...FASTEST_DPS);
export const FPS = 25;                 // frames a second a move is made and sent at: 40 ms a step, the least the lamp takes
export const STEP_MS = 1000 / FPS;
export const SHORTEST = 1.5;           // seconds a move lasts at least (moves.rs SHORTEST_US)
export const LONGEST = 10;             // and at most (LONGEST_US): 251 frames at 40 ms
export const MAX_COG_MM = 22;          // mm the centre of gravity may sit off the base's axis (cog.rs CLIP_MM): a move past it is dropped

/** The fastest any joint turns between two frames `dt` apart, in deg/s. */
export const speedBetween = (a: Pose, b: Pose, dt: number): number => Math.max(...a.map((value, i) => Math.abs(b[i] - value))) / Math.max(dt, 1e-3);
/** The joint asked for the largest share of its own top speed between two frames `dt` apart, and that share (1 is its top). */
export function hurry(a: Pose, b: Pose, dt: number): { joint: Joint; share: number; dps: number } {
  let worst = { joint: JOINTS[0] as Joint, share: 0, dps: 0 };
  a.forEach((value, i) => {
    const dps = Math.abs(b[i] - value) / Math.max(dt, 1e-3), share = dps / FASTEST_DPS[i];
    if (share > worst.share) worst = { joint: JOINTS[i], share, dps };
  });
  return worst;
}

/** A move's times with every gap wide enough for each joint's own top speed: what asks a joint for more is slowed,
    and no pose is dropped or changed. (The lamp refuses a move that asks for more: this is why the page never sends one.) */
export function stretched(times: number[], frames: Pose[]): number[] {
  const out = [times[0]];
  for (let i = 1; i < frames.length; i += 1) {
    const authored = Math.max(times[i] - times[i - 1], 1e-3);
    const needed = Math.max(...frames[i].map((value, j) => Math.abs(value - frames[i - 1][j]) / FASTEST_DPS[j]));
    out.push(out[i - 1] + Math.max(authored, needed));
  }
  return out;
}

/** Frames put on an even grid of `fps` a second, straight lines between the frames there are. The grid's last frame is
    the move's last pose: where the length is not a whole number of steps, the last step is the short one, played over
    a whole step, so nothing is asked faster than it was written. */
export function resampled(times: number[], frames: Pose[], fps = FPS): Pose[] {
  const duration = times[times.length - 1] - times[0];
  if (!(duration > 0)) return frames.map((frame) => [...frame]);
  const total = Math.max(1, Math.ceil(duration * fps - 1e-6));
  const out: Pose[] = [];
  let src = 0;
  for (let k = 0; k <= total; k += 1) {
    const t = times[0] + Math.min(k / fps, duration);
    while (src < times.length - 2 && times[src + 1] < t) src += 1;
    const span = times[src + 1] - times[src];
    const p = span <= 0 ? 0 : Math.min(1, Math.max(0, (t - times[src]) / span));
    out.push(frames[src].map((value, j) => value + (frames[src + 1][j] - value) * p));
  }
  return out;
}

// ------------------------------------------------------------------ the tip-over rule
// The lamp's own anti-tip rule (crates/body/src/cog.rs): how far the centre of gravity sits off the base's axis, by the
// first lamp software's body model (deploy/lamp-4ace/lean-first-software.json, read by crates/lean/src/model.rs
// check_pose), fed each servo's angle from its count. The masses there are estimates (1.49 kg against 7 kg on the
// spec), so the millimetres rank poses and are no measurement of any lamp; they are the ones the lamp judges a move by.
type Link = { servo: number; origin: number[]; rpy: number[]; axis: number[]; zero: number; mass: number };
// (each joint's place on its parent, its fixed turn there, its axis, its angle at the model's zero, and the mass it
// carries; `servo` is its place among the servos by their IDs 1 to 5: yaw, shoulder, elbow, roll, pitch)
const CHAIN: Link[] = [
  { servo: 0, origin: [0, 0, 0.0495], rpy: [0, 0, 0], axis: [0, 0, -1], zero: 0.01994175, mass: 0.12 },
  { servo: 1, origin: [0, 0, 0.0471], rpy: [0, -0.520108, 0], axis: [0, 1, 0], zero: -0.00076699, mass: 0.1 },
  { servo: 2, origin: [-0.0948, 0, 0.0986], rpy: [0, 0.472984, 0], axis: [0, -1, 0], zero: -0.00076699, mass: 0.14 },
  { servo: 4, origin: [0.0706, 0, 0.0684], rpy: [0, 0.459022, 0], axis: [0, 1, 0], zero: 0.336708783, mass: 0.05 },
  { servo: 3, origin: [0.0377, 0, 0.0415], rpy: [0.0960535, -0.00508842, 0.10577], axis: [-0.672406, 0, -0.740182], zero: -0.169504877, mass: 0.18 },
];
const BASE_MASS = 0.9;
/** The pose a standing lamp is in, in counts, in JOINTS' order: the reference lamp's, lamp-75c9 (docs/body.md, "Moves
    from files": its pitch 1,900, roll 2,044 and yaw 2,015; docs/lamp.model.json: its shoulder 2,639 and elbow 2,570).
    Each lamp has its own, some counts off, and judges a move on its own. */
export const STAND = [1900, 2044, 2015, 2639, 2570];

type M3 = number[][];
const mul = (a: M3, b: M3): M3 => a.map((row) => [0, 1, 2].map((j) => row[0] * b[0][j] + row[1] * b[1][j] + row[2] * b[2][j]));
const apply = (m: M3, v: number[]): number[] => m.map((row) => row[0] * v[0] + row[1] * v[1] + row[2] * v[2]);
const rpy = (r: number, p: number, y: number): M3 => {
  const cr = Math.cos(r), sr = Math.sin(r), cp = Math.cos(p), sp = Math.sin(p), cy = Math.cos(y), sy = Math.sin(y);
  return [
    [cy * cp, cy * sp * sr - sy * cr, cy * sp * cr + sy * sr],
    [sy * cp, sy * sp * sr + cy * cr, sy * sp * cr - cy * sr],
    [-sp, cp * sr, cp * cr],
  ];
};
const about = (axis: number[], angle: number): M3 => {
  const n = Math.hypot(axis[0], axis[1], axis[2]);
  const x = axis[0] / n, y = axis[1] / n, z = axis[2] / n;
  const s = Math.sin(angle), c = Math.cos(angle), t = 1 - c;
  return [
    [t * x * x + c, t * x * y - s * z, t * x * z + s * y],
    [t * x * y + s * z, t * y * y + c, t * y * z - s * x],
    [t * x * z - s * y, t * y * z + s * x, t * z * z + c],
  ];
};

/** The body from the servos' own counts, by their IDs 1 to 5 (yaw, shoulder, elbow, roll, pitch): where each joint is,
    in metres from the middle of the base's foot (x the way the arm heads, z up), and how the head is turned. */
function bodyAt(byId: number[]): { places: number[][]; turned: M3[] } {
  let rot: M3 = [[1, 0, 0], [0, 1, 0], [0, 0, 1]];
  let at = [0, 0, 0];
  const places: number[][] = [], turned: M3[] = [];
  for (const link of CHAIN) {
    const step = apply(rot, link.origin);
    at = [at[0] + step[0], at[1] + step[1], at[2] + step[2]];
    places.push(at);
    const angle = ((byId[link.servo] - 2048) * 2 * Math.PI) / 4096 - link.zero;
    rot = mul(mul(rot, rpy(link.rpy[0], link.rpy[1], link.rpy[2])), about(link.axis, angle));
    turned.push(rot);
  }
  return { places, turned };
}
/** How far (mm) the centre of gravity sits off the base's axis for the servos' counts, by their IDs 1 to 5 (cog.rs
    off_axis_mm). A count no servo can be at is infinitely far. */
export function offAxisMm(byId: number[]): number {
  if (!byId.every((count) => count >= 0 && count <= 4095)) return Infinity;
  const [x, y] = centre(byId);
  return Math.hypot(x, y);
}
function centre(byId: number[]): [number, number] {
  const { places } = bodyAt(byId);
  let total = BASE_MASS, mx = 0, my = 0;
  CHAIN.forEach((link, i) => {
    total += link.mass;
    mx += link.mass * places[i][0];
    my += link.mass * places[i][1];
  });
  return [(mx / total) * 1000, (my / total) * 1000];
}
/** A pose's counts by the servos' IDs, laid over the standing pose (cog.rs worst_frame lays a clip's frame so). */
const byId = (pose: Pose): number[] => {
  const at = pose.map((deg, i) => STAND[i] + (deg * WAY[i]) / DEG);
  return [at[2], at[3], at[4], at[1], at[0]];
};

/** Where the body's centre of gravity is over the desk for a pose, in mm from the base's axis: x the way the arm heads. */
export const cogXY = (pose: Pose): [number, number] => centre(byId(pose));
/** How far the centre of gravity is off the base's axis, in mm: the number the lamp drops a move by. */
export const cogOffset = (pose: Pose): number => offAxisMm(byId(pose));
/** The frame of a move that leans furthest, and by how much (cog.rs worst_frame). */
export function worstFrame(frames: Pose[]): { index: number; mm: number } {
  let index = -1, mm = 0;
  frames.forEach((frame, i) => {
    const offset = cogOffset(frame);
    if (offset > mm) { index = i; mm = offset; }
  });
  return { index, mm };
}

/** Where each joint is for a pose, in metres from the middle of the base's foot (x the way the lamp faces, y to its
    left, z up): the base's turn, the shoulder, the elbow, the head's pitch and the head itself (the last). */
export const joints = (pose: Pose): number[][] => bodyAt(byId(pose)).places;
/** How far the head is tipped up for a pose, in degrees, in the upright plane the arm lies in: the turn of the head's
    own frame there, as the shoulder, the elbow and the head's pitch leave it. Only its changes mean anything:
    tilt(pose) - tilt(HOME) is how far the face points above where it points standing. */
export function tilt(pose: Pose): number {
  const { turned } = bodyAt(byId(pose));
  const heads = apply(turned[0], [1, 0, 0]), head = apply(turned[3], [1, 0, 0]);
  return (Math.atan2(head[2], head[0] * heads[0] + head[1] * heads[1]) * 180) / Math.PI;
}

/** How far below level the face of a lamp drawn standing looks, in degrees: measured on the lamp's model in this page's
    own scene (stage-test.html; stage.ts STANDS_UP has the head's pitch a stood lamp holds). Another lamp's differs by
    some degrees. */
export const LOOKS_DOWN = 25;

/** A pose in words, for whoever reads a move: "pitch 12, roll 0, yaw -20, shoulder 0, elbow 8". */
export const said = (pose: Pose): string => JOINTS.map((joint, i) => `${joint} ${Math.round(pose[i] * 10) / 10 || 0}`).join(', ');
