// Presentation only. A description never grants a capability. The profile selects
// the model's parts and the connected bridge determines which ones exist.
export type Part = {
  label: string;
  description: string;
  topics: string[];
  services?: string[];
  actions?: string[];
  surfaces: string[];
  joint?: string;
  marker?: [number, number, number];
};

const joint = (label: string, description: string, joint: string, surface: string): Part => ({
  label, description, joint, surfaces: [surface], topics: ['body/joint_states', 'body/limits', 'body/gesture'],
  services: ['body/mood', 'body/gaze'], actions: ['body_', 'gesture_'],
});

// The shade and base are each a single shell in this model. Offer all the
// components sharing a shell, with the most specific material hit first.
export const profiles = new Map<string, Part[]>([['lamp', [
  { label: 'Camera', description: 'See a frame from the robot’s point of view.',
    surfaces: ['5_wrist_pitch:Level 13', '5_wrist_pitch'], topics: ['camera/jpeg', 'camera/image', 'eyes/camera_closed', 'room/presence'], services: ['eyes/who'] },
  { label: 'Light ring', description: 'Compare the chosen colour with the light showing now.',
    surfaces: ['5_wrist_pitch:Level 6', '5_wrist_pitch:Level 47', '5_wrist_pitch'],
    topics: ['light/drawn', 'light/state', 'light/request', 'light/command'], services: ['actions/call'], actions: ['light_'] },
  { label: 'Touch pads', description: 'Tap the head to see a touch arrive.',
    surfaces: ['5_wrist_pitch:Level 1', '5_wrist_pitch'], topics: ['controls/touch', 'controls/touch_state', 'controls/pet'] },
  { label: 'Microphones', marker: [-0.052, 0.047, 0.033], description: 'Watch the sound level change. Clap once to see a sudden sound.',
    surfaces: ['0_base', '5_wrist_pitch'], topics: ['ears/level', 'ears/sudden', 'mic1/audio', 'mic2/audio', 'voice/mute'] },
  { label: 'Speaker', marker: [0.046, 0.046, 0.035], description: 'Hear the robot speak and follow the words it finishes.',
    surfaces: ['0_base'], topics: ['voice/said', 'speaker/state', 'speaker/volume', 'speaker/audio'],
    services: ['voice/say'], actions: ['volume_', 'speaker_'] },
  { label: 'Air sensors', marker: [0, 0.021, -0.06], description: 'Read the latest conditions around the robot.',
    surfaces: ['0_base'], topics: ['air/state'] },
  joint('Base turn', 'Turn the whole arm left or right.', 'base_yaw', '1_base_yaw'),
  joint('Shoulder', 'Lift the lower arm from the base.', 'shoulder', '2_base_pitch'),
  joint('Elbow', 'Bend the arm to change its reach.', 'elbow', '3_elbow_pitch'),
  joint('Head roll', 'Tilt the head from side to side.', 'head_roll', '4_wrist_roll'),
  joint('Head pitch', 'Tip the head up and down for a nod.', 'head_pitch', '5_wrist_pitch'),
]]]);

export const programs: Record<string, string> = {
  voice: 'Listens for speech and decides when to reply.',
  body: 'Moves the joints and reports their positions.',
  eyes: 'Makes sense of the camera image.',
  light: 'Combines requests to choose the light you see.',
  air: 'Measures conditions in the room.',
  controls: 'Reads the buttons, touch pads and switches.',
  skills: 'Runs the tricks the robot has learned.',
  ears: 'Picks out sounds from microphone samples.',
  actions: 'Runs requests to change the robot or set a timer.',
  world: 'Combines observations into a picture of the room.',
  policy: 'Chooses how to respond to changes nearby.',
  camera: 'Shares the robot’s view.',
  speaker: 'Plays sound and reports playback.',
  room: 'Reports what is happening nearby.',
};

export const descriptions = new Map(Object.entries({
  'body/joint_states': 'Each joint’s position, speed and effort.',
  'body/limits': 'How far and how fast each joint can move.',
  'body/gesture': 'When a gesture starts and finishes.',
  'body/mood': 'Play a gesture such as a nod.',
  'body/gaze': 'Aim the head at a point.',
  'light/drawn': 'The colour and brightness showing now.',
  'light/state': 'The underlying light setting.',
  'light/request': 'A temporary request for the light.',
  'light/command': 'A change to the light setting.',
  'light_colour': 'Choose a colour for the light.',
  'controls/touch': 'A touch on a pad.',
  'controls/touch_state': 'Which pads are being touched.',
  'controls/pet': 'A stroke across the head.',
  'voice/say': 'Say a line out loud.',
  'voice/mute': 'Whether listening is muted.',
  'voice/heard': 'The words the robot heard.',
  'voice/said': 'Words spoken by the robot.',
  'voice/state': 'Whether the robot is listening, speaking or resting.',
  'speaker/state': 'Whether sound is playing.',
  'speaker/volume': 'The current playback volume.',
  'speaker/audio': 'Audio samples for playback.',
  'camera/jpeg': 'A compressed picture from the camera.',
  'camera/image': 'A reference to a camera frame.',
  'eyes/camera_closed': 'Whether the camera is closed.',
  'eyes/who': 'Ask who the robot recognises.',
  'room/presence': 'Whether someone is nearby and how they were detected.',
  'air/state': 'The latest air sensor readings.',
  'ears/level': 'How loud the room is right now.',
  'ears/sudden': 'A sudden sound such as a clap.',
  'mic1/audio': 'Samples from the first microphone.',
  'mic2/audio': 'Samples from the second microphone.',
  'actions/tools': 'List the actions available now.',
  'actions/call': 'Ask the robot to perform an action.',
  'skills/call': 'Run an installed skill.',
  'skills/list': 'List the skills on this robot.',
  'world/state': 'A snapshot of people and activity in the room.',
  'policy/decisions': 'How the robot decided to respond.',
}));

export const tour = [
  ['Your robot', 'Drag the room to look around. The model follows your robot as it moves.'],
  ['Its senses', 'Open Learn and pick a part on the model or in the list. See what it can sense.'],
  ['Its programs', 'Open the map. A flash means a message just arrived. Pick a program to look inside.'],
  ['Topics and services', 'Topics carry updates. Services take a request and reply. Choose a topic to see its value.'],
  ['Try it', 'Check what the example will do. Try runs it on the connected robot. Copy the same example into your project.'],
];
