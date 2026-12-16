export { connect, theRobot, topicProblem, Robot, Glow, Colour, Listener, Subscription, DEFAULT_PORT } from "./client.js";
export type { ConnectOptions, ListenOptions, Status } from "./client.js";
export { RobotError, NotConnected, ServiceError, Timeout, UnknownService, UnknownTopic } from "./errors.js";
export { CATALOG as catalog } from "./catalog.js";
export * as api from "./api.js";
