// The errors of the bus layer, as the kit's Python library has them (lamp.errors), on the SDK's LampError so `error.code` and
// `error.why` read as everywhere else in this SDK.
import { LampError } from '../errors.js';

export class RosError extends LampError {
  constructor(why, code = 'ros') { super(why, { code }); this.name = 'RosError'; }
}
export class NotConnected extends RosError {
  constructor(why) { super(why, 'closed'); this.name = 'NotConnected'; }
}
export class Timeout extends RosError {
  constructor(why) { super(why, 'timeout'); this.name = 'Timeout'; }
}
export class UnknownTopic extends RosError {
  constructor(why) { super(why, 'unknown_topic'); this.name = 'UnknownTopic'; }
}
export class UnknownService extends RosError {
  constructor(why) { super(why, 'unknown_service'); this.name = 'UnknownService'; }
}
// The bridge's serviceCallFailure: the call could not be carried out.
export class ServiceError extends RosError {
  constructor(why) { super(why, 'service_failed'); this.name = 'ServiceError'; }
}
