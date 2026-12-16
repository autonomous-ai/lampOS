export class RobotError extends Error {}
export class NotConnected extends RobotError {}
export class ServiceError extends RobotError {}
export class Timeout extends RobotError {}
export class UnknownService extends RobotError {}
export class UnknownTopic extends RobotError {}
