export class LampError extends Error {}
export class NotConnected extends LampError {}
export class ServiceError extends LampError {}
export class Timeout extends LampError {}
export class UnknownService extends LampError {}
export class UnknownTopic extends LampError {}
