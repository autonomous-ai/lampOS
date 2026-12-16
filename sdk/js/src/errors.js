// The library's errors, by the Python library's names (pai/errors.py), so a program reads the same
// in both languages.

/** Anything the robot or the library refused. */
export class RobotError extends Error {
  constructor(message, options) {
    super(message, options);
    this.name = new.target.name;
  }
}

/** No connection, or it ended. */
export class NotConnected extends RobotError {}

/** The bridge said a call failed (its serviceCallFailure), with its own words. */
export class ServiceError extends RobotError {}

/** Nothing came within the time given. */
export class Timeout extends RobotError {}

/** The robot has no service by that name. */
export class UnknownService extends RobotError {}

/** The robot has no topic by that name, within the time given. */
export class UnknownTopic extends RobotError {}
