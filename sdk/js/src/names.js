// What `api`'s entries are: a topic or a service by its name, over the connection last made
// (connect()), and what the reference says of it (`.info`, from catalog.json).
import { theRobot } from "./client.js";
import { CATALOG } from "./catalog.js";

export class Topic {
  constructor(name) {
    this.name = name;
    Object.freeze(this);
  }

  /** What the reference says of this topic: summary, kind, fields, example. */
  get info() {
    return CATALOG.topics[this.name];
  }

  latest(options) {
    return theRobot().latest(this.name, options);
  }

  listen(options) {
    return theRobot().listen(this.name, options);
  }

  subscribe(fn, options) {
    return theRobot().subscribe(this.name, fn, options);
  }

  publish(msg, options) {
    return theRobot().publish(this.name, msg, options);
  }
}

export class Service {
  constructor(name) {
    this.name = name;
    Object.freeze(this);
  }

  /** What the reference says of this service: summary, request fields, example. */
  get info() {
    return CATALOG.services[this.name];
  }

  call(request, options) {
    return theRobot().call(this.name, request, options);
  }
}
