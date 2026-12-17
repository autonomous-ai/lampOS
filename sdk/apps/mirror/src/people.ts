// Only the simulated stage supplies positions. Never infer an avatar from a
// physical camera, a presence reading, or the robot's face topics.
import * as T from 'three';

type Point = [number,number,number];
export type Person = {
  id: string;
  at: Point;
  pose?: string;
  speaking?: boolean;
  move?: {from: Point; to: Point; t0: number; takes: number};
};

function valid(p?: Point): p is Point {
  return Array.isArray(p) && p.length === 3 && p.every(Number.isFinite);
}

const accents = ['#3d5a80','#c0563f','#3f7d4a','#2a9d8f','#e9c46a','#2b2f3a'];

function figure(index: number) {
  const root = new T.Group();
  const cloth = new T.MeshStandardMaterial({ color: accents[index], roughness: 0.85 });
  const skin = new T.MeshStandardMaterial({ color: ['#c78f6f','#a96648','#e0ae88'][index % 3], roughness: 0.6 });
  const dark = new T.MeshStandardMaterial({ color: '#282e3e', roughness: 0.85 });
  const part = (material: T.Material, radius: number, length: number, x: number, y: number) => {
    const joint = new T.Group();
    joint.position.set(x,y,0);
    const mesh = new T.Mesh(new T.CapsuleGeometry(radius, length, 3, 10), material);
    mesh.castShadow = mesh.receiveShadow = true;
    mesh.position.y = -length / 2;
    joint.add(mesh);
    return joint;
  };
  const chest = part(cloth,0.162,0.32,0,0.42);
  chest.children[0].scale.set(1.12,1,0.77);
  const head = part(skin,0.102,0.055,0,0.28);
  const hair = part(dark,0.106,0.018,0,0.062);
  hair.children[0].scale.y = 0.67;
  head.add(hair);
  chest.add(head);
  root.add(chest);
  const limbs = [-1,1].map(side => {
    const upper = part(cloth,0.056,0.25,side*0.19,0);
    const lower = part(skin,0.045,0.23,0,-0.25);
    upper.add(lower);
    chest.add(upper);
    const thigh = part(dark,0.077,0.39,side*0.093,0);
    const shin = part(dark,0.061,0.39,0,-0.39);
    thigh.add(shin);
    root.add(thigh);
    return { side, upper, lower, thigh, shin };
  });
  function draw(person: Person, seconds: number) {
    const { at, pose, move } = person;
    const walking = move && valid(move.from) && valid(move.to) && Number.isFinite(move.t0)
      && move.takes > 0 && seconds >= move.t0 && seconds < move.t0 + move.takes;
    const seated = !walking && ['sit','sitting','seated','type'].includes(pose ?? '');
    const stride = walking ? Math.sin(seconds * 10) : 0;
    const point = (axis: number) => walking
      ? T.MathUtils.lerp(move.from[axis],move.to[axis],(seconds-move.t0)/move.takes)
      : at[axis];
    root.position.set(point(0), seated ? -0.15 : 0.115 + 0.025*Math.abs(stride), point(1));
    root.rotation.y = T.MathUtils.degToRad(point(2));
    chest.rotation.x = pose === 'type' ? -0.12 : 0;
    head.rotation.x = (person.speaking || pose === 'nod') ? 0.12*Math.sin(seconds*8) : 0;
    for (const {side,upper,lower,thigh,shin} of limbs) {
      thigh.rotation.x = seated ? -Math.PI / 2 : side * stride * 0.41;
      shin.rotation.x = seated ? Math.PI / 2 : Math.max(0,side*stride)*0.32;
      const raised = pose === 'stretch' || (pose === 'wave' && side === 1);
      upper.rotation.x = raised ? -2.55 : seated || pose === 'clap' ? -0.65 : -side * stride * 0.32;
      upper.rotation.z = side * (raised ? 0.4 + Math.sin(seconds*7)*0.2 : 0.08);
      lower.rotation.x = seated || pose === 'clap' ? -1.1 : -0.18;
      lower.rotation.z = pose === 'clap' ? -side*(0.72+0.22*Math.sin(seconds*11)) : 0;
    }
  }
  return { root, draw };
}

export class People extends T.Group {
  private figures: ReturnType<typeof figure>[] = [];
  private cast: Person[] = [];
  private time = 0;
  private rate = 0;
  private received = 0;

  update(people: Person[], time: number, rate: number) {
    this.cast = people.slice(0, 12).filter(person => valid(person?.at)).slice(0, 6);
    this.time = time;
    this.rate = rate;
    this.received = performance.now();
    while (this.figures.length < this.cast.length) {
      const next = figure(this.figures.length);
      this.add(next.root);
      this.figures.push(next);
    }
    this.draw();
  }

  draw() {
    const now = this.time + Math.min(1, (performance.now()-this.received)/1000) * this.rate;
    this.figures.forEach((model,i) => {
      const person = this.cast[i];
      model.root.visible = !!person;
      if (person) model.draw(person, now);
    });
  }
}
