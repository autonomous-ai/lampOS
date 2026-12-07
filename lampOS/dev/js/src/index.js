// lampos-kit: program a lampOS lamp from JavaScript through the kit's bridge, as the Python lamp
// library does. `import * as lamp from "lampos-kit"`, then `const l = await lamp.connect()`.
export { connect, topicProblem, Lamp, Listener, Subscription, DEFAULT_PORT } from "./client.js";
export { LampError, NotConnected, ServiceError, Timeout, UnknownService, UnknownTopic } from "./errors.js";
