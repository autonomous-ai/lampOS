// The library's errors, by the Python library's names (lamp/errors.py), so a program reads the same
// in both languages.

/** Anything the lamp or the library refused. */
export class LampError extends Error {
  constructor(message, options) {
    super(message, options);
    this.name = new.target.name;
  }
}

/** No connection, or it ended. */
export class NotConnected extends LampError {}

/** The bridge said a call failed (its serviceCallFailure), with its own words. */
export class ServiceError extends LampError {}

/** Nothing came within the time given. */
export class Timeout extends LampError {}

/** The lamp has no service by that name. */
export class UnknownService extends LampError {}

/** The lamp has no topic by that name, within the time given. */
export class UnknownTopic extends LampError {}
